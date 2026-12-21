#include "resources.h"

#include "../net/sha256.h"
#include "server.h"
#include "gravar_seguro.h"

#include "lauxlib.h"
#include "lua.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <cstring>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <random>
#include <regex>
#include <sstream>

namespace fs = std::filesystem;
using lvscript::json;
using lvscript::Runtime;
using lvnet::EntityKind;

namespace lvserver {

static constexpr uint64_t kMaxFileSize = 64ull << 20; // por arquivo servido aos clientes
static constexpr size_t kMaxEntities = 60000;

// ------------------------------------------------------------------ utilidades

static std::string u8(const fs::path& p) {
    auto s = p.u8string();
    return std::string(s.begin(), s.end());
}
static std::string u8g(const fs::path& p) {
    auto s = p.generic_u8string();
    return std::string(s.begin(), s.end());
}

static bool readFile(const std::string& path, std::string& out, uint64_t max = 16u << 20) {
    std::error_code ec;
    auto sz = fs::file_size(fs::u8path(path), ec);
    if (ec || sz > max) return false;
    std::ifstream in(fs::u8path(path), std::ios::binary);
    if (!in) return false;
    out.assign((size_t)sz, '\0');
    in.read(out.data(), (std::streamsize)sz);
    return (bool)in;
}

static int64_t mtimeOf(const std::string& path) {
    std::error_code ec;
    auto t = fs::last_write_time(fs::u8path(path), ec);
    return ec ? -1 : (int64_t)t.time_since_epoch().count();
}

static std::string hashFile(const std::string& path) {
    std::ifstream in(fs::u8path(path), std::ios::binary);
    lvnet::Sha256 h;
    char buf[65536];
    while (in) {
        in.read(buf, sizeof buf);
        if (in.gcount() > 0) h.update(buf, (size_t)in.gcount());
    }
    return h.hex();
}

static std::string lower(std::string s) {
    for (auto& c : s) c = (char)tolower((unsigned char)c);
    return s;
}

// "*" = qualquer coisa sem "/", "**" = qualquer coisa, "?" = um caractere
static std::regex globToRegex(const std::string& g) {
    std::string re;
    for (size_t i = 0; i < g.size(); i++) {
        char c = g[i];
        if (c == '*') {
            if (i + 1 < g.size() && g[i + 1] == '*') {
                re += ".*";
                i++;
                if (i + 1 < g.size() && g[i + 1] == '/') i++, re += "(?:/)?";
            } else re += "[^/]*";
        } else if (c == '?') re += "[^/]";
        else if (strchr(".^$|()[]{}+\\", c)) re += std::string("\\") + c;
        else re += c;
    }
    return std::regex(re, std::regex::ECMAScript | std::regex::icase);
}

static bool safeRelPath(const std::string& p) {
    if (p.empty() || p[0] == '/' || p.find('\\') != std::string::npos || p.find(':') != std::string::npos) return false;
    std::stringstream ss(p);
    std::string part;
    while (std::getline(ss, part, '/'))
        if (part == ".." || part.empty()) return false;
    return true;
}

// '@recurso/caminho' -> (recurso, caminho); false se não tiver essa forma ou o caminho for inseguro
static bool splitAt(const std::string& s, std::string& res, std::string& path) {
    if (s.size() < 4 || s[0] != '@') return false;
    size_t sl = s.find('/');
    if (sl == std::string::npos || sl < 2) return false;
    res = s.substr(1, sl - 1);
    path = s.substr(sl + 1);
    return safeRelPath(res) && res.find('/') == std::string::npos && safeRelPath(path);
}

static std::vector<std::string> listFiles(const std::string& dir) {
    std::vector<std::string> out;
    std::error_code ec;
    fs::path root = fs::u8path(dir);
    for (auto it = fs::recursive_directory_iterator(root, fs::directory_options::skip_permission_denied, ec);
         !ec && it != fs::recursive_directory_iterator(); it.increment(ec)) {
        if (out.size() > 5000) break;
        std::string name = u8(it->path().filename());
        if (!name.empty() && name[0] == '.') {
            if (it->is_directory()) it.disable_recursion_pending();
            continue;
        }
        if (it->is_regular_file()) out.push_back(u8g(fs::relative(it->path(), root)));
    }
    std::sort(out.begin(), out.end());
    return out;
}

static std::vector<std::string> expand(const std::vector<std::string>& all, const json& patterns) {
    std::vector<std::string> out;
    if (!patterns.is_array()) return out;
    for (auto& p : patterns) {
        if (!p.is_string()) continue;
        std::string pat = p.get<std::string>();
        if (!pat.empty() && pat[0] == '@') { // '@outro/arquivo.lua': arquivo de outro recurso (ox_lib, oxmysql...)
            if (std::find(out.begin(), out.end(), pat) == out.end()) out.push_back(pat);
            continue;
        }
        if (pat.find_first_of("*?") == std::string::npos) {
            if (std::find(all.begin(), all.end(), pat) != all.end() && std::find(out.begin(), out.end(), pat) == out.end()) out.push_back(pat);
            continue;
        }
        std::regex re = globToRegex(pat);
        for (auto& f : all)
            if (std::regex_match(f, re) && std::find(out.begin(), out.end(), f) == out.end()) out.push_back(f);
    }
    return out;
}

static json directive(const json& m, std::initializer_list<const char*> keys) {
    json out = json::array();
    for (auto k : keys)
        if (m.contains(k) && m[k].is_array())
            for (auto& v : m[k]) out.push_back(v);
    return out;
}

// ------------------------------------------------------------------ gerenciador

ResourceManager::ResourceManager(Server& srv, std::string dir, LogFn log) : srv_(srv), dir_(std::move(dir)), log_(std::move(log)) {
    if (srv_.cfg_.platform) platform_ = std::make_unique<Platform>(srv_, *this);
}

ResourceManager::~ResourceManager() {
    stopAll();
    platform_.reset();
}

Resource* ResourceManager::find(const std::string& name) {
    for (auto& r : res_)
        if (r->name == name) return r.get();
    return nullptr;
}

// nome exato, ou quem declara provide 'nome' no fxmanifest (Qbox: provide 'qb-core'); prefere o que está rodando
Resource* ResourceManager::findProv(const std::string& name) {
    if (Resource* r = find(name)) return r;
    Resource* stopped = nullptr;
    for (auto& r : res_) {
        auto it = r->manifest.find("provide");
        if (it == r->manifest.end() || !it->is_array()) continue;
        for (auto& v : *it)
            if (v.is_string() && v.get<std::string>() == name) {
                if (r->started) return r.get();
                if (!stopped) stopped = r.get();
            }
    }
    return stopped;
}

void ResourceManager::scanDir(const std::string& dir, int depth, std::vector<std::pair<std::string, std::string>>& found) {
    if (depth > 6) return;
    std::error_code ec;
    std::vector<fs::path> subs;
    for (auto& e : fs::directory_iterator(fs::u8path(dir), ec))
        if (e.is_directory()) subs.push_back(e.path());
    std::sort(subs.begin(), subs.end());
    for (auto& p : subs) {
        std::string name = u8(p.filename());
        if (name.empty() || name[0] == '.') continue;
        if (name.front() == '[' && name.back() == ']') {
            scanDir(u8(p), depth + 1, found); // categoria
            continue;
        }
        if (fs::exists(p / "fxmanifest.lua") || fs::exists(p / "__resource.lua")) found.push_back({name, u8(p)});
    }
}

std::string ResourceManager::refresh() {
    std::vector<std::pair<std::string, std::string>> found;
    if (!fs::is_directory(fs::u8path(dir_))) return "pasta de recursos " + dir_ + " não existe (crie-a e use refresh)";
    scanDir(dir_, 0, found);
    int added = 0, updated = 0;
    std::set<std::string> seen;
    for (auto& [name, path] : found) {
        if (!seen.insert(name).second) {
            log_("aviso: recurso \"" + name + "\" repetido em " + path + " (ignorado)");
            continue;
        }
        Resource* r = find(name);
        if (r && r->started) {
            r->dir = path; // a nova versão vale no próximo restart
            continue;
        }
        auto fresh = std::make_unique<Resource>();
        fresh->name = name;
        fresh->dir = path;
        std::string err;
        if (!parseManifest(*fresh, &err)) {
            log_("erro no fxmanifest de " + name + ": " + err);
            continue;
        }
        if (r) {
            *r = std::move(*fresh);
            updated++;
        } else {
            res_.push_back(std::move(fresh));
            added++;
        }
    }
    return "encontrados " + std::to_string(found.size()) + " recursos (" + std::to_string(added) + " novos, " + std::to_string(updated) + " atualizados)";
}

bool ResourceManager::parseManifest(Resource& r, std::string* err) {
    std::string path = r.dir + "/fxmanifest.lua", code;
    if (!fs::exists(fs::u8path(path))) path = r.dir + "/__resource.lua";
    if (!readFile(path, code, 1u << 20)) {
        *err = "não consegui ler " + path;
        return false;
    }
    std::string problem;
    Runtime rt(r.name + "/fxmanifest", [&](const std::string& m) { problem = m; }, 16u << 20);
    rt.finishSetup();
    lua_State* L = rt.L();
    luaL_dostring(L, R"LUA(
__lv_manifest = {}
exports = nil -- no fxmanifest "exports {...}" é diretiva, não a tabela de exports
setmetatable(_G, { __index = function(_, k)
  return function(v)
    local t = __lv_manifest[k] or {}
    __lv_manifest[k] = t
    if type(v) == 'table' then for _, x in ipairs(v) do t[#t + 1] = tostring(x) end
    elseif v ~= nil then t[#t + 1] = tostring(v) end
    return function() end
  end
end })
)LUA");
    if (!rt.runChunk(code, r.name + "/fxmanifest.lua") || !problem.empty()) {
        *err = problem.empty() ? "erro de sintaxe" : problem;
        return false;
    }
    lua_getglobal(L, "__lv_manifest");
    r.manifest = rt.toJson(L, -1);
    lua_pop(L, 1);
    if (!r.manifest.is_object()) r.manifest = json::object();
    json& m = r.manifest;

    auto all = listFiles(r.dir);
    auto bad = [&](const json& list) {
        for (auto& v : list) {
            std::string a, b;
            if (!v.is_string()) return v.dump();
            if (v.get<std::string>()[0] == '@' ? !splitAt(v.get<std::string>(), a, b) : !safeRelPath(v.get<std::string>())) return v.dump();
        }
        return std::string();
    };
    json server = directive(m, {"server_script", "server_scripts"}), client = directive(m, {"client_script", "client_scripts"}),
         shared = directive(m, {"shared_script", "shared_scripts"}), files = directive(m, {"file", "files"}), maps = directive(m, {"map"});
    for (auto* l : {&server, &client, &shared, &files, &maps})
        if (auto b = bad(*l); !b.empty()) {
            *err = "caminho inválido " + b + " (use caminhos relativos ao recurso, sem ..)";
            return false;
        }
    r.serverScripts = expand(all, server);
    r.clientScripts = expand(all, client);
    r.sharedScripts = expand(all, shared);
    r.maps = expand(all, maps);
    {
        json ui = directive(m, {"ui_page"});
        if (!ui.empty() && ui[0].is_string()) {
            std::string pg = ui[0].get<std::string>();
            size_t q = pg.find_first_of("?#");
            std::string file = pg.substr(0, q);
            if (!safeRelPath(file)) {
                *err = "ui_page inválida: " + pg;
                return false;
            }
            if (std::find(all.begin(), all.end(), file) == all.end()) log_("[" + r.name + "] aviso: ui_page " + file + " não existe");
            r.uiPage = pg;
        }
    }
    {
        json ls = directive(m, {"loadscreen"});
        r.loadscreen.clear();
        if (!ls.empty() && ls[0].is_string()) {
            std::string file = ls[0].get<std::string>().substr(0, ls[0].get<std::string>().find_first_of("?#"));
            if (!safeRelPath(file)) {
                *err = "loadscreen inválido: " + file;
                return false;
            }
            if (std::find(all.begin(), all.end(), file) == all.end()) log_("[" + r.name + "] aviso: loadscreen " + file + " não existe");
            r.loadscreen = file;
        }
        json lm = directive(m, {"loadscreen_manual_shutdown"});
        r.loadscreenManual = !lm.empty() && lm[0].is_string() && (lm[0] == "yes" || lm[0] == "true" || lm[0] == "1");
    }
    for (auto& d : directive(m, {"dependency", "dependencies"}))
        if (d.is_string()) r.dependencies.push_back(d.get<std::string>());
    for (auto* l : {&server, &client, &shared, &maps})
        for (auto& p : *l) {
            std::string s = p.get<std::string>();
            if (s[0] != '@' && s.find_first_of("*?") == std::string::npos && std::find(all.begin(), all.end(), s) == all.end())
                log_("[" + r.name + "] aviso: o fxmanifest cita " + s + ", que não existe");
        }

    // o que vai para os clientes: scripts de cliente/compartilhados, files e tudo em stream/
    std::vector<std::string> dl;
    auto add = [&](const std::string& f) {
        if (std::find(dl.begin(), dl.end(), f) == dl.end()) dl.push_back(f);
    };
    for (auto& f : r.sharedScripts) add(f);
    for (auto& f : r.clientScripts) add(f);
    if (!r.uiPage.empty()) add(r.uiPage.substr(0, r.uiPage.find_first_of("?#"))); // a página entra sozinha; CSS/JS/imagens vão em files
    if (!r.loadscreen.empty()) add(r.loadscreen);
    for (auto& f : expand(all, files)) add(f);
    for (auto& f : all)
        if (f.rfind("stream/", 0) == 0) add(f);
    std::set<std::string> serverOnly(r.serverScripts.begin(), r.serverScripts.end());
    for (auto& f : r.sharedScripts) serverOnly.erase(f);
    for (auto& f : r.clientScripts) serverOnly.erase(f);
    for (auto& f : dl) {
        if (serverOnly.count(f)) {
            log_("[" + r.name + "] " + f + " é server_script: não vai para os clientes");
            continue;
        }
        ResourceFile rf;
        rf.path = f;
        rf.abs = u8(fs::u8path(r.dir) / fs::u8path(f));
        if (f[0] == '@') { // arquivo de outro recurso: vai junto com este, no mesmo caminho '@outro/arquivo'
            std::string on, op;
            Resource* o = splitAt(f, on, op) ? findProv(on) : nullptr;
            if (!o) continue; // ainda não lido (primeira varredura) ou não existe: o start avisa
            rf.abs = u8(fs::u8path(o->dir) / fs::u8path(op));
        }
        std::error_code ec;
        if (!fs::exists(fs::u8path(rf.abs), ec)) { // no Windows do FiveM 'Utils.lua' acha 'utils.lua': aqui também
            fs::path cur = fs::u8path(f[0] == '@' ? rf.abs.substr(0, 0) : r.dir);
            std::string rel = f;
            if (f[0] == '@') {
                std::string on, op;
                Resource* o = splitAt(f, on, op) ? findProv(on) : nullptr;
                cur = fs::u8path(o ? o->dir : r.dir);
                rel = op;
            }
            bool ok = true;
            for (auto& part : fs::u8path(rel)) {
                fs::path next = cur / part;
                if (!fs::exists(next, ec)) {
                    ok = false;
                    for (auto it = fs::directory_iterator(cur, ec); !ec && it != fs::directory_iterator(); it.increment(ec))
                        if (lower(u8(it->path().filename())) == lower(u8(part))) {
                            next = it->path();
                            ok = true;
                            break;
                        }
                    if (!ok) break;
                }
                cur = next;
            }
            if (ok) rf.abs = u8(cur);
            ec.clear();
        }
        rf.size = fs::file_size(fs::u8path(rf.abs), ec);
        if (ec || rf.size > kMaxFileSize) {
            log_("[" + r.name + "] " + f + " é grande demais para enviar (limite 64 MB)");
            continue;
        }
        rf.mtime = mtimeOf(rf.abs);
        rf.sha256 = hashFile(rf.abs);
        r.files.push_back(std::move(rf));
    }
    return true;
}

std::string ResourceManager::state(const std::string& name) {
    Resource* r = findProv(name);
    return !r ? "missing" : r->started ? "started" : "stopped";
}

std::string ResourceManager::list() {
    std::string s;
    for (auto& r : res_) {
        std::string ver = r->manifest.contains("version") && r->manifest["version"].is_array() && !r->manifest["version"].empty()
                              ? " " + r->manifest["version"][0].get<std::string>() : "";
        s += std::string(r->started ? "  [rodando] " : "  [parado]  ") + r->name + ver + "  (" + std::to_string(r->serverScripts.size()) +
             " server, " + std::to_string(r->clientScripts.size()) + " client, " + std::to_string(r->sharedScripts.size()) + " shared, " +
             std::to_string(r->maps.size()) + " mapas, " + std::to_string(r->files.size()) + " arquivos p/ cliente)\n";
    }
    return s.empty() ? "  nenhum recurso em " + dir_ + "\n" : s;
}

bool ResourceManager::start(const std::string& name, std::string* err) {
    std::set<std::string> visiting;
    return startInner(name, err, visiting);
}

bool ResourceManager::startInner(const std::string& name, std::string* err, std::set<std::string>& visiting) {
    Resource* r = find(name);
    if (!r) {
        refresh();
        r = find(name);
    }
    if (!r) {
        *err = "recurso \"" + name + "\" não encontrado em " + dir_;
        return false;
    }
    if (r->started) return true;
    if (!visiting.insert(name).second) {
        *err = "dependência circular envolvendo " + name;
        return false;
    }
    for (auto& d : r->dependencies) {
        if (!d.empty() && d[0] == '/') { // '/server:10731', '/onesync', '/native:0x...', '/gameBuild:...': coisas do FiveM
            log_("[" + name + "] dependência " + d + " é do FiveM: considerada atendida");
            continue;
        }
        if (Resource* pv = findProv(d); pv && pv->name != d) {
            if (!startInner(pv->name, err, visiting)) {
                *err = name + " depende de " + d + " (" + pv->name + "): " + *err;
                return false;
            }
            continue;
        }
        if (!startInner(d, err, visiting)) {
            *err = name + " depende de " + d + ": " + *err;
            return false;
        }
    }
    // relê o manifesto (o arquivo pode ter mudado desde o refresh)
    {
        Resource fresh;
        fresh.name = r->name;
        fresh.dir = r->dir;
        std::string perr;
        if (!parseManifest(fresh, &perr)) {
            *err = "fxmanifest de " + name + ": " + perr;
            return false;
        }
        *r = std::move(fresh);
    }
    r->rt = std::make_unique<Runtime>(name, log_);
    Runtime& rt = *r->rt;
    rt.host = this;
    rt.nowMs = now_;
    rt.onTriggerLocal = [this](const std::string& ev, const json& args) { trigger(ev, args, 0); };
    rt.findRuntime = [this](const std::string& res) -> Runtime* {
        Resource* t = find(res);
        if (t && t->rt) t->rt->nowMs = now_;
        return t && t->started && t->rt ? t->rt.get() : nullptr;
    };
    rt.onCallExport = [this](const std::string& res, const std::string& fn, const json& args, json& out, std::string& e) {
        Resource* t = findProv(res);
        if (!t || !t->started || !t->rt) {
            e = "o recurso " + res + " não está rodando";
            return false;
        }
        t->rt->nowMs = now_;
        return t->rt->callExport(fn, args, out, e);
    };
    registerNatives(rt);
    registerBotNatives(rt); // SixmBot* (bots.cpp)
    if (platform_) platform_->registerNatives(rt);
    rt.finishSetup();
    if (platform_) rt.runChunk(Platform::prelude(), "multisix/platform.lua");
    r->started = true;
    startOrder_.push_back(name);
    importSql(*r);
    for (auto* list : {&r->sharedScripts, &r->serverScripts})
        for (auto& f : *list) {
            if (list == &r->serverScripts && std::find(r->sharedScripts.begin(), r->sharedScripts.end(), f) != r->sharedScripts.end()) continue;
            std::string code, dir = r->dir, rel = f, on;
            if (f[0] == '@') {
                Resource* o = splitAt(f, on, rel) ? findProv(on) : nullptr;
                if (!o) {
                    log_("[" + name + "] " + f + ": o recurso " + on + " não existe na pasta de recursos");
                    continue;
                }
                dir = o->dir;
            }
            if (!readFile(dir + "/" + rel, code)) {
                log_("[" + name + "] não consegui ler " + f);
                continue;
            }
            rt.runChunk(code, f[0] == '@' ? f : "@" + name + "/" + f); // nome como no FiveM: "@recurso/arquivo.lua"
        }
    // exports declarados no fxmanifest (server_export 'Nome'): função global de mesmo nome
    for (auto& e : directive(r->manifest, {"server_export", "server_exports"}))
        if (e.is_string() && !rt.exportGlobal(e.get<std::string>()))
            log_("[" + name + "] aviso: server_export '" + e.get<std::string>() + "' não é uma função global");
    for (auto& m : r->maps) loadMap(*r, m);
    log_("recurso iniciado: " + name);
    trigger("onResourceStart", json::array({name}), 0);
    if (r->started) trigger("onServerResourceStart", json::array({name}), 0);
    rebuildIndex();
    return true;
}

bool ResourceManager::stop(const std::string& name, std::string* err) {
    Resource* r = find(name);
    if (!r || !r->started) {
        *err = "recurso \"" + name + "\" não está rodando";
        return false;
    }
    trigger("onResourceStop", json::array({name}), 0);
    trigger("onServerResourceStop", json::array({name}), 0);
    for (auto it = commands_.begin(); it != commands_.end();)
        it = it->second.resource == name ? commands_.erase(it) : std::next(it);
    std::vector<uint16_t> owned;
    for (auto& [id, e] : srv_.world_)
        if (e.owner == name) owned.push_back(id);
    for (auto id : owned) srv_.deleteEntity(id);
    srv_.botsOwnerStopped(name); // bots criados por este recurso somem junto
    r->rt.reset();
    if (platform_) platform_->onResourceStop(name);
    r->started = false;
    r->spawns.clear();
    startOrder_.erase(std::remove(startOrder_.begin(), startOrder_.end(), name), startOrder_.end());
    log_("recurso parado: " + name + (owned.empty() ? "" : " (" + std::to_string(owned.size()) + " entidades removidas)"));
    rebuildIndex();
    return true;
}

bool ResourceManager::restart(const std::string& name, std::string* err) {
    Resource* r = find(name);
    if (r && r->started && !stop(name, err)) return false;
    return start(name, err);
}

bool ResourceManager::ensure(const std::string& name, std::string* err) { return restart(name, err); }

void ResourceManager::stopAll() {
    auto order = startOrder_;
    std::reverse(order.begin(), order.end());
    std::string err;
    for (auto& n : order) stop(n, &err);
}

void ResourceManager::tick(int64_t nowMs) {
    now_ = nowMs;
    for (auto& n : std::vector<std::string>(startOrder_))
        if (Resource* r = find(n); r && r->rt) r->rt->tick(nowMs);
    if (platform_) platform_->tick(nowMs);
    while (!pending_.empty()) {
        auto p = std::move(pending_);
        pending_.clear();
        for (auto& fn : p) fn();
    }
}

bool ResourceManager::trigger(const std::string& name, const json& args, int source) {
    bool cancelled = false;
    for (auto& n : std::vector<std::string>(startOrder_)) {
        Resource* r = find(n);
        if (!r || !r->rt || !r->rt->hasHandler(name)) continue;
        r->rt->nowMs = now_;
        cancelled |= r->rt->dispatch(name, args, source);
    }
    return cancelled;
}

bool ResourceManager::triggerNet(const std::string& name, const json& args, int source) {
    bool ok = false;
    for (auto& n : std::vector<std::string>(startOrder_)) {
        Resource* r = find(n);
        if (!r || !r->rt || !r->rt->isNetEvent(name)) continue;
        ok = true;
        r->rt->nowMs = now_;
        r->rt->dispatch(name, args, source);
    }
    return ok;
}

void ResourceManager::addCommand(const std::string& name, Runtime* rt, int ref, bool restricted) {
    std::string key = lower(name);
    if (auto it = commands_.find(key); it != commands_.end() && it->second.resource != rt->resource())
        log_("aviso: o comando /" + key + " de " + it->second.resource + " foi substituído por " + rt->resource());
    commands_[key] = {rt->resource(), rt, ref, restricted};
}

std::vector<std::string> ResourceManager::commandNames() {
    std::vector<std::string> out;
    for (auto& [k, c] : commands_) out.push_back(k);
    return out;
}

bool ResourceManager::isAdmin(int source, const std::string& perm) {
    if (source == 0) return true;
    if (source < 0 || source > 0xFFFF) return false;
    return srv_.can((uint16_t)source, perm); // grupos/permissões do server.json (admin.groups / admin.principals)
}

bool ResourceManager::runCommand(int source, const std::string& line, bool* found, std::string* denied) {
    std::string raw = line;
    if (!raw.empty() && raw[0] == '/') raw.erase(0, 1);
    std::vector<std::string> parts;
    std::stringstream ss(raw);
    for (std::string p; ss >> p;) parts.push_back(p);
    *found = false;
    if (parts.empty()) return false;
    auto it = commands_.find(lower(parts[0]));
    if (it == commands_.end()) return false;
    *found = true;
    if (it->second.restricted && !isAdmin(source, "command." + lower(parts[0]))) {
        if (denied) *denied = "Você não tem permissão para usar /" + parts[0];
        return false;
    }
    json args = json::array();
    for (size_t i = 1; i < parts.size(); i++) args.push_back(parts[i]);
    Command cmd = it->second;
    cmd.rt->nowMs = now_;
    cmd.rt->callRef(cmd.ref, json::array({source, args, raw}), source, "comando /" + parts[0]);
    return true;
}

bool ResourceManager::randomSpawn(SpawnPoint& out) {
    std::vector<const SpawnPoint*> all;
    for (auto& r : res_)
        if (r->started)
            for (auto& s : r->spawns) all.push_back(&s);
    if (all.empty()) return false;
    static std::mt19937 rng{std::random_device{}()};
    out = *all[std::uniform_int_distribution<size_t>(0, all.size() - 1)(rng)];
    return true;
}

// ------------------------------------------------------------------ mapas (JSON)

void ResourceManager::loadMap(Resource& r, const std::string& rel) {
    std::string code;
    if (!readFile(r.dir + "/" + rel, code)) {
        log_("[" + r.name + "] não consegui ler o mapa " + rel);
        return;
    }
    json m = json::parse(code, nullptr, false, true); // aceita comentários
    if (m.is_discarded() || !m.is_object()) {
        log_("[" + r.name + "] o mapa " + rel + " não é um JSON válido");
        return;
    }
    auto num = [](const json& o, const char* k, float def = 0) { return o.contains(k) && o[k].is_number() ? o[k].get<float>() : def; };
    int created = 0;
    auto spawnList = [&](const char* key, EntityKind kind) {
        if (!m.contains(key) || !m[key].is_array()) return;
        for (auto& o : m[key]) {
            if (!o.is_object() || !o.contains("model")) continue;
            WorldEntity e;
            e.kind = kind;
            e.model = o["model"].is_string() ? o["model"].get<std::string>() : o["model"].dump();
            e.owner = r.name;
            e.x = num(o, "x");
            e.y = num(o, "y");
            e.z = num(o, "z");
            e.yaw = num(o, "heading", num(o, "yaw"));
            e.pitch = num(o, "pitch");
            e.roll = num(o, "roll");
            if (srv_.createEntity(e)) created++;
        }
    };
    spawnList("objects", EntityKind::Object);
    spawnList("vehicles", EntityKind::Vehicle);
    spawnList("peds", EntityKind::Ped);
    if (m.contains("spawnpoints") && m["spawnpoints"].is_array())
        for (auto& o : m["spawnpoints"])
            if (o.is_object()) r.spawns.push_back({num(o, "x"), num(o, "y"), num(o, "z"), num(o, "heading")});
    log_("[" + r.name + "] mapa " + rel + ": " + std::to_string(created) + " entidades, " + std::to_string(r.spawns.size()) + " spawnpoints");
}

// ------------------------------------------------------------------ índice para os clientes

void ResourceManager::rebuildIndex() {
    json arr = json::array();
    json loadscreen = nullptr; // o primeiro recurso iniciado com loadscreen (como no FiveM: só um vale)
    std::map<std::string, std::string> files;
    std::vector<IndexEntry> entries;
    for (auto& n : startOrder_) {
        Resource* r = find(n);
        if (!r) continue;
        json fl = json::array();
        for (auto& f : r->files) {
            entries.push_back({arr.size(), fl.size(), f.abs, f.size, f.mtime});
            fl.push_back({{"path", f.path}, {"size", f.size}, {"sha256", f.sha256}});
            files[r->name + "/" + f.path] = f.abs;
        }
        auto first = [&](const char* k) {
            return r->manifest.contains(k) && r->manifest[k].is_array() && !r->manifest[k].empty() ? r->manifest[k][0] : json("");
        };
        arr.push_back({{"name", r->name},
                       {"version", first("version")},
                       {"description", first("description")},
                       {"sharedScripts", r->sharedScripts},
                       {"clientScripts", r->clientScripts},
                       {"uiPage", r->uiPage},
                       {"clientExports", directive(r->manifest, {"export", "exports", "client_export", "client_exports"})},
                       {"provide", directive(r->manifest, {"provide"})},
                       {"files", fl}});
        if (!r->loadscreen.empty() && loadscreen.is_null())
            loadscreen = {{"resource", r->name}, {"file", r->loadscreen}, {"manualShutdown", r->loadscreenManual}};
    }
    {
        std::lock_guard lk(idxMu_);
        indexDoc_ = json({{"revision", revision_ + 1}, {"resources", arr}, {"loadscreen", loadscreen}});
        indexEntries_ = std::move(entries);
        indexFiles_ = std::move(files);
        revalidateIndexLocked(); // um arquivo pode ter mudado entre o start do recurso e agora
        indexJson_ = indexDoc_.dump();
    }
    revision_++;
    srv_.sendEventTo(0xFFFF, "__lv:resources", json::array({revision_.load()}).dump());
}

// v189d: arquivo de cliente que mudou no disco com o servidor ligado (editou um script, '@outro/arquivo' de um recurso que
// foi trocado, refresh + ensure...): recalcula o sha256 antes de mandar o índice. O /files lê do disco na hora, então o
// índice precisa bater com o disco; com o hash velho o cliente recusava o download e entrava sem HUD nem scripts.
void ResourceManager::revalidateIndexLocked() {
    for (auto& e : indexEntries_) {
        std::error_code ec;
        uint64_t size = fs::file_size(fs::u8path(e.abs), ec);
        if (ec) continue; // sumiu: o /files responde 404 e o cliente avisa
        int64_t mt = mtimeOf(e.abs);
        if (size == e.size && mt == e.mtime) continue;
        auto& res = indexDoc_["resources"][e.res];
        auto& f = res["files"][e.file];
        std::string sha = hashFile(e.abs);
        if (sha != f["sha256"].get<std::string>())
            log_("[" + res["name"].get<std::string>() + "] " + f["path"].get<std::string>() + " mudou no disco: hash do download atualizado");
        f["sha256"] = sha;
        f["size"] = size;
        e.size = size;
        e.mtime = mt;
    }
}

std::string ResourceManager::resourcesJson() {
    std::lock_guard lk(idxMu_);
    if (!indexEntries_.empty()) {
        revalidateIndexLocked();
        indexJson_ = indexDoc_.dump();
    }
    return indexJson_;
}

bool ResourceManager::fileFor(const std::string& resource, const std::string& path, std::string& abs) {
    std::lock_guard lk(idxMu_);
    auto it = indexFiles_.find(resource + "/" + path);
    if (it == indexFiles_.end()) return false;
    abs = it->second;
    return true;
}

// ------------------------------------------------------------------ natives do servidor

static ResourceManager& RM(lua_State* L) { return *(ResourceManager*)Runtime::from(L)->host; }

static int idArg(lua_State* L, int i) {
    if (lua_type(L, i) == LUA_TSTRING) return atoi(lua_tostring(L, i));
    return (int)luaL_optinteger(L, i, 0);
}

// x, y, z separados ou um vector3; devolve o próximo índice livre
static int coordsArg(lua_State* L, int i, float& x, float& y, float& z) {
    if (lua_istable(L, i)) {
        lua_getfield(L, i, "x");
        lua_getfield(L, i, "y");
        lua_getfield(L, i, "z");
        x = (float)luaL_optnumber(L, -3, 0);
        y = (float)luaL_optnumber(L, -2, 0);
        z = (float)luaL_optnumber(L, -1, 0);
        lua_pop(L, 3);
        return i + 1;
    }
    x = (float)luaL_checknumber(L, i);
    y = (float)luaL_checknumber(L, i + 1);
    z = (float)luaL_checknumber(L, i + 2);
    return i + 3;
}

static std::string modelArg(lua_State* L, int i) {
    if (lua_type(L, i) == LUA_TNUMBER) {
        lua_pushvalue(L, i);
        std::string s = lua_tostring(L, -1);
        lua_pop(L, 1);
        return s;
    }
    std::string m = luaL_checkstring(L, i);
    if (m.size() > 64) m.resize(64);
    return m;
}

Database* ResourceManager::database(std::string* err) {
    if (db_ && db_->isOpen()) return db_.get();
    db_ = std::make_unique<Database>();
    fs::path dir = fs::u8path(dir_).parent_path();
    std::string path = u8(dir.empty() ? fs::path("database.sqlite") : dir / "database.sqlite");
    if (!db_->open(path, err)) {
        db_.reset();
        return nullptr;
    }
    log_("banco de dados embutido aberto: " + path);
    return db_.get();
}

// Arquivos .sql na raiz do recurso (qbcore.sql, es_extended.sql...): importados sozinhos, uma vez só.
// No FiveM o dono importa à mão no MariaDB; aqui o banco é embutido, então o servidor faz isso.
void ResourceManager::importSql(Resource& r) {
    std::vector<std::string> files;
    std::error_code ec;
    for (auto it = fs::directory_iterator(fs::u8path(r.dir), ec); !ec && it != fs::directory_iterator(); it.increment(ec)) {
        std::string n = u8(it->path().filename());
        if (it->is_regular_file() && n.size() > 4 && lower(n.substr(n.size() - 4)) == ".sql") files.push_back(n);
    }
    if (files.empty()) return;
    std::sort(files.begin(), files.end());
    std::string err;
    Database* db = database(&err);
    if (!db) {
        log_("[" + r.name + "] banco embutido não abriu (" + err + "): os .sql não foram importados");
        return;
    }
    json out;
    db->exec("CREATE TABLE IF NOT EXISTS sixm_sql_imported (resource TEXT NOT NULL, file TEXT NOT NULL, sha TEXT, PRIMARY KEY (resource, file))", json::array(), out, err);
    for (auto& f : files) {
        if (db->exec("SELECT 1 FROM sixm_sql_imported WHERE resource = ? AND file = ?", json::array({r.name, f}), out, err) && out.is_array() && !out.empty()) continue;
        std::string text;
        if (!readFile(r.dir + "/" + f, text, 32u << 20)) continue;
        if (db->exec(text, json::array(), out, err)) log_("[" + r.name + "] " + f + " importado no banco embutido");
        else {
            log_("[" + r.name + "] " + f + ": erro ao importar (" + err + "); corrija e rode de novo com  sixm_sql " + r.name + "/" + f);
            std::string e2;
            db->exec("ROLLBACK", json::array(), out, e2); // um START TRANSACTION do arquivo que falhou no meio não fica aberto
        }
        db->exec("INSERT OR REPLACE INTO sixm_sql_imported (resource, file, sha) VALUES (?, ?, ?)", json::array({r.name, f, hashFile(r.dir + "/" + f)}), out, err);
    }
}

void ResourceManager::registerNatives(Runtime& rt) {
    // __sixm_db(sql, parâmetros) -> true, resultado, colunas | false, erro   (usado pelo oxmysql do multiSIX)
    rt.reg("__sixm_db", [](lua_State* L) -> int {
        std::string sql = luaL_checkstring(L, 1), err;
        Runtime* r = Runtime::from(L);
        json params = lua_isnoneornil(L, 2) ? json::array() : r->toJson(L, 2);
        Database* db = RM(L).database(&err);
        json out;
        std::vector<std::string> cols;
        if (!db || !db->exec(sql, params, out, err, &cols)) {
            lua_pushboolean(L, 0);
            lua_pushstring(L, err.c_str());
            return 2;
        }
        lua_pushboolean(L, 1);
        r->pushJson(L, out);
        lua_createtable(L, (int)cols.size(), 0);
        for (size_t i = 0; i < cols.size(); i++) {
            lua_pushstring(L, cols[i].c_str());
            lua_rawseti(L, -2, (lua_Integer)i + 1);
        }
        return 3;
    });
    // ---- jogadores
    rt.reg("GetPlayers", [](lua_State* L) -> int {
        lua_newtable(L);
        int i = 1;
        for (auto& [id, c] : RM(L).srv_.clients_) {
            if (c.bot) continue; // bots do servidor não são jogadores para os scripts (SixmBotList)
            lua_pushstring(L, std::to_string(id).c_str());
            lua_rawseti(L, -2, i++);
        }
        return 1;
    });
    rt.reg("GetNumPlayerIndices", [](lua_State* L) -> int {
        lua_pushinteger(L, (lua_Integer)RM(L).srv_.humanCount());
        return 1;
    });
    rt.reg("GetPlayerName", [](lua_State* L) -> int {
        auto& cl = RM(L).srv_.clients_;
        auto it = cl.find((uint16_t)idArg(L, 1));
        if (it == cl.end()) lua_pushnil(L);
        else lua_pushstring(L, it->second.name.c_str());
        return 1;
    });
    rt.reg("GetPlayerPing", [](lua_State* L) -> int {
        auto& cl = RM(L).srv_.clients_;
        auto it = cl.find((uint16_t)idArg(L, 1));
        lua_pushinteger(L, it == cl.end() ? 0 : it->second.rtt);
        return 1;
    });
    rt.reg("GetPlayerEndpoint", [](lua_State* L) -> int {
        auto& cl = RM(L).srv_.clients_;
        auto it = cl.find((uint16_t)idArg(L, 1));
        if (it == cl.end()) lua_pushnil(L);
        else lua_pushstring(L, it->second.addr.str().c_str());
        return 1;
    });
    rt.reg("IsPlayerAceAllowed", [](lua_State* L) -> int { // permissão (ACE) dos grupos do server.json
        lua_pushboolean(L, RM(L).isAdmin(idArg(L, 1), luaL_optstring(L, 2, "command")));
        return 1;
    });
    auto muteFn = [](lua_State* L) -> int { // SetPlayerVoiceMuted(id, true): ninguém ouve esse jogador
        RM(L).srv_.setVoiceMuted((uint16_t)idArg(L, 1), lua_toboolean(L, 2));
        return 0;
    };
    rt.reg("SetPlayerVoiceMuted", muteFn);
    // v193: rádio (compat pma-voice): SixmSetRadio(id, canal[, falando]) / SixmGetRadio(id) -> canal
    rt.reg("SixmSetRadio", [](lua_State* L) -> int {
        int talking = lua_isnoneornil(L, 3) ? -1 : (lua_toboolean(L, 3) ? 1 : 0);
        lua_pushboolean(L, RM(L).srv_.setRadio((uint16_t)idArg(L, 1), (int)luaL_optinteger(L, 2, 0), talking));
        return 1;
    });
    rt.reg("SixmGetRadio", [](lua_State* L) -> int {
        lua_pushinteger(L, RM(L).srv_.radioChannel((uint16_t)idArg(L, 1)));
        return 1;
    });
    rt.reg("MumbleSetPlayerMuted", muteFn);
    rt.reg("IsPlayerTalking", [](lua_State* L) -> int {
        lua_pushboolean(L, RM(L).srv_.isTalking((uint16_t)idArg(L, 1)));
        return 1;
    });
    // identificadores como no FiveM: "license:<sha256>" (se o jogador entrou pelo launcher), "name:<nome>", "ip:<ip>"
    rt.reg("GetPlayerIdentifiers", [](lua_State* L) -> int {
        auto ids = RM(L).srv_.identifiersOf((uint16_t)idArg(L, 1));
        lua_createtable(L, (int)ids.size(), 0);
        for (size_t i = 0; i < ids.size(); i++) lua_pushstring(L, ids[i].c_str()), lua_rawseti(L, -2, (int)i + 1);
        return 1;
    });
    rt.reg("GetNumPlayerIdentifiers", [](lua_State* L) -> int {
        lua_pushinteger(L, (lua_Integer)RM(L).srv_.identifiersOf((uint16_t)idArg(L, 1)).size());
        return 1;
    });
    rt.reg("GetPlayerIdentifier", [](lua_State* L) -> int { // índice começa em 0, como no FiveM
        auto ids = RM(L).srv_.identifiersOf((uint16_t)idArg(L, 1));
        lua_Integer i = luaL_checkinteger(L, 2);
        if (i < 0 || i >= (lua_Integer)ids.size()) lua_pushnil(L);
        else lua_pushstring(L, ids[(size_t)i].c_str());
        return 1;
    });
    rt.reg("GetPlayerIdentifierByType", [](lua_State* L) -> int { // GetPlayerIdentifierByType(src, 'license')
        std::string t = std::string(luaL_checkstring(L, 2)) + ":";
        for (auto& id : RM(L).srv_.identifiersOf((uint16_t)idArg(L, 1)))
            if (id.rfind(t, 0) == 0) return lua_pushstring(L, id.c_str()), 1;
        lua_pushnil(L);
        return 1;
    });
    rt.reg("GetPlayerPed", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        lua_pushinteger(L, RM(L).srv_.clients_.count((uint16_t)id) ? id : 0);
        return 1;
    });
    // ---- sync v2: dimensões (routing buckets), state bags e assentos (sem "sync": 2, tudo fica no bucket 0)
    rt.reg("SetPlayerRoutingBucket", [](lua_State* L) -> int {
        RM(L).srv_.setPlayerBucket((uint16_t)idArg(L, 1), (uint32_t)luaL_checkinteger(L, 2));
        return 0;
    });
    rt.reg("GetPlayerRoutingBucket", [](lua_State* L) -> int {
        lua_pushinteger(L, RM(L).srv_.authorityState().bucketOf((uint16_t)idArg(L, 1)));
        return 1;
    });
    rt.reg("SetEntityRoutingBucket", [](lua_State* L) -> int {
        RM(L).srv_.setEntityBucket((uint16_t)idArg(L, 1), (uint32_t)luaL_checkinteger(L, 2));
        return 0;
    });
    rt.reg("GetEntityRoutingBucket", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        auto& a = RM(L).srv_.authorityState();
        lua_pushinteger(L, id >= kFirstWorldEntity ? a.bucketOfEntity((uint16_t)id) : a.bucketOf((uint16_t)id));
        return 1;
    });
    // SetStateBagValue("global" | "player:3" | "entity:1025", chave, valor) — valor nil apaga. Replicado aos clientes v2.
    rt.reg("SetStateBagValue", [](lua_State* L) -> int {
        std::string bag = luaL_checkstring(L, 1), key = luaL_checkstring(L, 2);
        std::string js = lua_isnoneornil(L, 3) ? std::string() : Runtime::from(L)->toJson(L, 3).dump();
        lua_pushboolean(L, RM(L).srv_.setStateBag(bag, key, js));
        return 1;
    });
    rt.reg("GetStateBagValue", [](lua_State* L) -> int {
        auto* e = RM(L).srv_.authorityState().getBag(luaL_checkstring(L, 1), luaL_checkstring(L, 2));
        if (!e) return lua_pushnil(L), 1;
        Runtime::from(L)->pushJson(L, json::parse(e->json, nullptr, false));
        return 1;
    });
    // GetVehiclePedIsIn(jogador) -> veículo (0 = a pé). GetPedInVehicleSeat(veículo, assento) com -1 = motorista (como no FiveM).
    rt.reg("GetVehiclePedIsIn", [](lua_State* L) -> int {
        auto* p = RM(L).srv_.authorityState().get((uint16_t)idArg(L, 1));
        lua_pushinteger(L, p && p->c.vehicle != lvnet::sync2::kNoVehicle ? p->c.vehicle : 0);
        return 1;
    });
    rt.reg("GetPedInVehicleSeat", [](lua_State* L) -> int {
        int veh = idArg(L, 1), seat = (int)luaL_checkinteger(L, 2) + 1;
        for (auto& [s, p] : RM(L).srv_.authorityState().occupants((uint16_t)veh))
            if (s == seat) return lua_pushinteger(L, p), 1;
        lua_pushinteger(L, 0);
        return 1;
    });
    rt.reg("DropPlayer", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        std::string why = luaL_optstring(L, 2, "Removido pelo servidor");
        auto& rm = RM(L);
        rm.defer([&rm, id, why] { rm.srv_.removeClient((uint16_t)id, why, true); }); // fora do Lua: dispara playerDropped
        return 0;
    });

    // ---- eventos e chat
    rt.reg("TriggerClientEvent", [](lua_State* L) -> int {
        std::string name = luaL_checkstring(L, 1);
        int target = idArg(L, 2);
        std::string args = Runtime::from(L)->argsToJson(L, 3).dump();
        uint16_t to = target < 0 ? 0xFFFF : (uint16_t)target;
        // um pacote UDP do jogo tem até 2048 bytes na chegada (lv.rs): evento maior vai em pedaços e o cliente junta
        if (args.size() <= 1500) {
            RM(L).srv_.sendEventTo(to, name, args);
            return 0;
        }
        if (args.size() > (1100u << 10)) return luaL_error(L, "TriggerClientEvent: argumentos grandes demais (%d bytes, máx. 1100 KB)", (int)args.size());
        static int64_t nextBig = 1;
        int64_t bid = nextBig++;
        // pedaços de até 1200 bytes sem cortar um caractere UTF-8 no meio (o JSON do pedaço precisa ser texto válido)
        std::vector<std::string> parts;
        for (size_t at = 0; at < args.size();) {
            size_t end = std::min(args.size(), at + 1200);
            while (end < args.size() && end > at + 1 && ((unsigned char)args[end] & 0xC0) == 0x80) end--;
            parts.push_back(args.substr(at, end - at));
            at = end;
        }
        int total = (int)parts.size();
        if (total > 1024) return luaL_error(L, "TriggerClientEvent: argumentos grandes demais (%d bytes)", (int)args.size());
        for (int i = 0; i < total; i++)
            RM(L).srv_.sendEventTo(to, "__sixm:big", json::array({bid, i, total, name, parts[(size_t)i]}).dump());
        return 0;
    });
    rt.reg("RegisterCommand", [](lua_State* L) -> int {
        std::string name = luaL_checkstring(L, 1);
        luaL_checktype(L, 2, LUA_TFUNCTION);
        bool restricted = lua_toboolean(L, 3);
        if (name.empty() || name.size() > 32 || name.find_first_of(" /") != std::string::npos) return luaL_error(L, "nome de comando inválido: %s", name.c_str());
        lua_pushvalue(L, 2);
        int ref = luaL_ref(L, LUA_REGISTRYINDEX);
        RM(L).addCommand(name, Runtime::from(L), ref, restricted);
        return 0;
    });
    rt.reg("ExecuteCommand", [](lua_State* L) -> int {
        std::string line = luaL_checkstring(L, 1);
        auto& rm = RM(L);
        rm.defer([&rm, line] {
            std::string out = rm.srv_.console(line);
            // as bases registram centenas de permissões ao ligar (add_ace qbcore.admin command.x allow): só o que falhar aparece
            bool ace = line.rfind("add_ace", 0) == 0 || line.rfind("add_principal", 0) == 0 || line.rfind("remove_ace", 0) == 0 || line.rfind("remove_principal", 0) == 0;
            if (!(ace && out.size() >= 4 && out.compare(out.size() - 4, 4, ": ok") == 0)) rm.log_(out);
        });
        return 0;
    });

    // ---- combate (o servidor é o dono da vida e do colete; ver server/combat.h)
    rt.reg("GetEntityHealth", [](lua_State* L) -> int {
        auto* v = RM(L).srv_.combat_.get((uint16_t)idArg(L, 1));
        lua_pushinteger(L, v ? v->health : 0);
        return 1;
    });
    rt.reg("GetEntityMaxHealth", [](lua_State* L) -> int {
        lua_pushinteger(L, RM(L).srv_.combat_.settings().maxHealth);
        return 1;
    });
    rt.reg("GetPedArmour", [](lua_State* L) -> int {
        auto* v = RM(L).srv_.combat_.get((uint16_t)idArg(L, 1));
        lua_pushinteger(L, v ? v->armor : 0);
        return 1;
    });
    rt.reg("IsEntityDead", [](lua_State* L) -> int {
        auto* v = RM(L).srv_.combat_.get((uint16_t)idArg(L, 1));
        lua_pushboolean(L, v && v->dead);
        return 1;
    });
    rt.reg("GetSelectedPedWeapon", [](lua_State* L) -> int { // 4294967295 = o cliente não sabe ler a arma
        auto* v = RM(L).srv_.combat_.get((uint16_t)idArg(L, 1));
        lua_pushinteger(L, v ? (lua_Integer)v->weapon : 0);
        return 1;
    });
    rt.reg("SetEntityHealth", [](lua_State* L) -> int { // 0 ou menos mata (dispara lv:playerDied depois do handler)
        int id = idArg(L, 1), hp = (int)luaL_checkinteger(L, 2);
        auto& rm = RM(L);
        if (hp > 0) rm.srv_.combat_.setHealth((uint16_t)id, hp);
        else rm.defer([&rm, id] { rm.srv_.killPlayer((uint16_t)id); });
        return 0;
    });
    rt.reg("SetPedArmour", [](lua_State* L) -> int {
        RM(L).srv_.combat_.setArmor((uint16_t)idArg(L, 1), (int)luaL_checkinteger(L, 2));
        return 0;
    });
    rt.reg("ApplyDamageToPed", [](lua_State* L) -> int { // ApplyDamageToPed(ped, dano[, atacante]) — colete absorve primeiro
        int id = idArg(L, 1);
        float dmg = (float)luaL_checknumber(L, 2);
        int from = lua_isnoneornil(L, 3) ? 0xFFFF : idArg(L, 3);
        auto& rm = RM(L);
        rm.defer([&rm, id, dmg, from] { rm.srv_.damagePlayer((uint16_t)id, (uint16_t)from, dmg); });
        return 0;
    });

    // ---- entidades (jogadores têm o mesmo id como "ped")
    rt.reg("DoesEntityExist", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        auto& s = RM(L).srv_;
        lua_pushboolean(L, id >= kFirstWorldEntity ? s.world_.count((uint16_t)id) > 0 : s.clients_.count((uint16_t)id) > 0);
        return 1;
    });
    rt.reg("GetEntityCoords", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        auto& s = RM(L).srv_;
        float x = 0, y = 0, z = 0;
        if (id >= kFirstWorldEntity) {
            if (auto it = s.world_.find((uint16_t)id); it != s.world_.end()) x = it->second.x, y = it->second.y, z = it->second.z;
        } else if (auto it = s.clients_.find((uint16_t)id); it != s.clients_.end())
            x = it->second.state.x, y = it->second.state.y, z = it->second.state.z;
        Runtime::from(L)->pushVector3(L, x, y, z);
        return 1;
    });
    rt.reg("GetEntityHeading", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        auto& s = RM(L).srv_;
        float h = 0;
        if (id >= kFirstWorldEntity) {
            if (auto it = s.world_.find((uint16_t)id); it != s.world_.end()) h = it->second.yaw;
        } else if (auto it = s.clients_.find((uint16_t)id); it != s.clients_.end()) h = it->second.state.heading;
        lua_pushnumber(L, h);
        return 1;
    });
    rt.reg("GetEntityForwardVector", [](lua_State* L) -> int { // direção para onde a entidade olha (heading 0 = norte, +y)
        int id = idArg(L, 1);
        auto& s = RM(L).srv_;
        float h = 0;
        if (id >= kFirstWorldEntity) {
            if (auto it = s.world_.find((uint16_t)id); it != s.world_.end()) h = it->second.yaw;
        } else if (auto it = s.clients_.find((uint16_t)id); it != s.clients_.end()) h = it->second.state.heading;
        float r = h * 3.14159265f / 180.f;
        Runtime::from(L)->pushVector3(L, std::sin(r), std::cos(r), 0);
        return 1;
    });
    rt.reg("SetEntityCoords", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        float x, y, z;
        coordsArg(L, 2, x, y, z);
        auto& s = RM(L).srv_;
        if (id >= kFirstWorldEntity) {
            if (auto it = s.world_.find((uint16_t)id); it != s.world_.end()) it->second.x = x, it->second.y = y, it->second.z = z;
        } else if (auto it = s.clients_.find((uint16_t)id); it != s.clients_.end())
            s.teleportPlayer((uint16_t)id, x, y, z, it->second.state.heading);
        return 0;
    });
    rt.reg("SetEntityHeading", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        float h = (float)luaL_checknumber(L, 2);
        auto& s = RM(L).srv_;
        if (id >= kFirstWorldEntity) {
            if (auto it = s.world_.find((uint16_t)id); it != s.world_.end()) it->second.yaw = h;
        } else if (auto it = s.clients_.find((uint16_t)id); it != s.clients_.end())
            s.teleportPlayer((uint16_t)id, it->second.state.x, it->second.state.y, it->second.state.z, h);
        return 0;
    });
    rt.reg("SetEntityRotation", [](lua_State* L) -> int {
        auto& s = RM(L).srv_;
        if (auto it = s.world_.find((uint16_t)idArg(L, 1)); it != s.world_.end()) {
            it->second.pitch = (float)luaL_checknumber(L, 2);
            it->second.roll = (float)luaL_checknumber(L, 3);
            it->second.yaw = (float)luaL_checknumber(L, 4);
        }
        return 0;
    });
    rt.reg("GetEntityRotation", [](lua_State* L) -> int {
        auto& s = RM(L).srv_;
        auto it = s.world_.find((uint16_t)idArg(L, 1));
        if (it == s.world_.end()) Runtime::from(L)->pushVector3(L, 0, 0, 0);
        else Runtime::from(L)->pushVector3(L, it->second.pitch, it->second.roll, it->second.yaw);
        return 1;
    });
    rt.reg("GetEntityModel", [](lua_State* L) -> int {
        auto& s = RM(L).srv_;
        auto it = s.world_.find((uint16_t)idArg(L, 1));
        if (it == s.world_.end()) lua_pushnil(L);
        else lua_pushstring(L, it->second.model.c_str());
        return 1;
    });
    rt.reg("GetEntityType", [](lua_State* L) -> int { // 0 nada, 1 ped, 2 veículo, 3 objeto (igual ao FiveM)
        int id = idArg(L, 1);
        auto& s = RM(L).srv_;
        int t = 0;
        if (id < kFirstWorldEntity) t = s.clients_.count((uint16_t)id) ? 1 : 0;
        else if (auto it = s.world_.find((uint16_t)id); it != s.world_.end())
            t = it->second.kind == EntityKind::Ped ? 1 : it->second.kind == EntityKind::Vehicle ? 2 : 3;
        lua_pushinteger(L, t);
        return 1;
    });
    rt.reg("CreateVehicle", [](lua_State* L) -> int { // CreateVehicle(modelo, x, y, z, heading, ...)
        WorldEntity e;
        e.kind = EntityKind::Vehicle;
        e.model = modelArg(L, 1);
        int next = coordsArg(L, 2, e.x, e.y, e.z);
        e.yaw = (float)luaL_optnumber(L, next, 0);
        e.owner = Runtime::from(L)->resource();
        uint16_t id = RM(L).srv_.createEntity(e);
        if (!id) return luaL_error(L, "limite de entidades do servidor atingido");
        lua_pushinteger(L, id);
        return 1;
    });
    auto objectFn = [](lua_State* L) -> int { // CreateObject(modelo, x, y, z, ...)
        WorldEntity e;
        e.kind = EntityKind::Object;
        e.model = modelArg(L, 1);
        coordsArg(L, 2, e.x, e.y, e.z);
        e.owner = Runtime::from(L)->resource();
        uint16_t id = RM(L).srv_.createEntity(e);
        if (!id) return luaL_error(L, "limite de entidades do servidor atingido");
        lua_pushinteger(L, id);
        return 1;
    };
    rt.reg("CreateObject", objectFn);
    rt.reg("CreateObjectNoOffset", objectFn);
    rt.reg("CreatePed", [](lua_State* L) -> int { // CreatePed(tipo, modelo, x, y, z, heading, ...)
        WorldEntity e;
        e.kind = EntityKind::Ped;
        e.model = modelArg(L, 2);
        int next = coordsArg(L, 3, e.x, e.y, e.z);
        e.yaw = (float)luaL_optnumber(L, next, 0);
        e.owner = Runtime::from(L)->resource();
        uint16_t id = RM(L).srv_.createEntity(e);
        if (!id) return luaL_error(L, "limite de entidades do servidor atingido");
        lua_pushinteger(L, id);
        return 1;
    });
    rt.reg("DeleteEntity", [](lua_State* L) -> int {
        int id = idArg(L, 1);
        if (id >= kFirstWorldEntity) RM(L).srv_.deleteEntity((uint16_t)id);
        return 0;
    });
    rt.reg("GetAllVehicles", [](lua_State* L) -> int {
        lua_newtable(L);
        int i = 1;
        for (auto& [id, e] : RM(L).srv_.world_)
            if (e.kind == EntityKind::Vehicle) lua_pushinteger(L, id), lua_rawseti(L, -2, i++);
        return 1;
    });
    rt.reg("GetAllObjects", [](lua_State* L) -> int {
        lua_newtable(L);
        int i = 1;
        for (auto& [id, e] : RM(L).srv_.world_)
            if (e.kind == EntityKind::Object) lua_pushinteger(L, id), lua_rawseti(L, -2, i++);
        return 1;
    });
    rt.reg("GetAllPeds", [](lua_State* L) -> int {
        lua_newtable(L);
        int i = 1;
        for (auto& [id, e] : RM(L).srv_.world_)
            if (e.kind == EntityKind::Ped) lua_pushinteger(L, id), lua_rawseti(L, -2, i++);
        return 1;
    });
    rt.reg("FreezeEntityPosition", [](lua_State* L) -> int { return 0; }); // entidades do servidor já são paradas
    // ped de jogador: no multiSIX o ped do jogador é o próprio id dele
    rt.reg("IsPedAPlayer", [](lua_State* L) -> int {
        int id = (int)luaL_optinteger(L, 1, 0);
        lua_pushboolean(L, id > 0 && id < kFirstWorldEntity && RM(L).srv_.clients_.count((uint16_t)id) > 0);
        return 1;
    });
    rt.reg("GetVehicleType", [](lua_State* L) -> int { // FiveM: 'automobile', 'bike', 'boat'... (sem o modelo no servidor: automobile)
        auto& s = RM(L).srv_;
        auto it = s.world_.find((uint16_t)luaL_optinteger(L, 1, 0));
        if (it == s.world_.end() || it->second.kind != EntityKind::Vehicle) lua_pushnil(L);
        else lua_pushstring(L, "automobile");
        return 1;
    });
    rt.reg("GetVehicleDoorLockStatus", [](lua_State* L) -> int { // trancado fica no state bag "doorLock" (SetVehicleDoorsLocked)
        auto* e = RM(L).srv_.authorityState().getBag("entity:" + std::to_string(luaL_optinteger(L, 1, 0)), "doorLock");
        json j = e ? json::parse(e->json, nullptr, false) : json();
        lua_pushinteger(L, j.is_number_integer() ? j.get<int>() : 0);
        return 1;
    });
    rt.reg("SetVehicleDoorsLocked", [](lua_State* L) -> int {
        RM(L).srv_.setStateBag("entity:" + std::to_string(luaL_optinteger(L, 1, 0)), "doorLock", json(luaL_optinteger(L, 2, 0)).dump());
        return 0;
    });
    // Funções do servidor do FiveM que lá rodam no cliente dono do ped (RPC). Aqui não fazem nada (nenhum cliente escuta;
    // arma fica com o cliente/modo), mas existem: antes a chamada derrubava o script com "attempt to call a nil value"
    // (core /rv, weapon /clearweapons). TaskWarpPedIntoVehicle/SetPedIntoVehicle ficam no citizen_prelude.inc ('__sixm:sentar').
    for (const char* n : {"ClearPedTasksImmediately", "ClearPedTasks", "RemoveAllPedWeapons", "GiveWeaponToPed", "RemoveWeaponFromPed",
                          "SetCurrentPedWeapon", "SetPedAmmo", "AddAmmoToPed", "SetEntityVelocity"})
        rt.reg(n, [](lua_State*) -> int { return 0; });

    // ---- convars e recursos
    rt.reg("GetConvar", [](lua_State* L) -> int {
        auto& cv = RM(L).srv_.cfg_.convars;
        auto it = cv.find(luaL_checkstring(L, 1));
        if (it != cv.end()) lua_pushstring(L, it->second.c_str());
        else lua_pushstring(L, luaL_optstring(L, 2, ""));
        return 1;
    });
    rt.reg("GetConvarInt", [](lua_State* L) -> int {
        auto& cv = RM(L).srv_.cfg_.convars;
        auto it = cv.find(luaL_checkstring(L, 1));
        lua_pushinteger(L, it != cv.end() ? atoll(it->second.c_str()) : luaL_optinteger(L, 2, 0));
        return 1;
    });
    rt.reg("GetResourceState", [](lua_State* L) -> int {
        lua_pushstring(L, RM(L).state(luaL_checkstring(L, 1)).c_str());
        return 1;
    });
    rt.reg("GetNumResources", [](lua_State* L) -> int {
        lua_pushinteger(L, (lua_Integer)RM(L).res_.size());
        return 1;
    });
    rt.reg("GetResourceByFindIndex", [](lua_State* L) -> int {
        auto& r = RM(L).res_;
        lua_Integer i = luaL_checkinteger(L, 1);
        if (i < 0 || i >= (lua_Integer)r.size()) lua_pushnil(L);
        else lua_pushstring(L, r[(size_t)i]->name.c_str());
        return 1;
    });
    rt.reg("GetResourceMetadata", [](lua_State* L) -> int { // GetResourceMetadata(recurso, chave, índice)
        Resource* r = RM(L).find(luaL_checkstring(L, 1));
        std::string key = luaL_checkstring(L, 2);
        lua_Integer idx = luaL_optinteger(L, 3, 0);
        if (r && r->manifest.contains(key) && r->manifest[key].is_array() && idx >= 0 && idx < (lua_Integer)r->manifest[key].size())
            lua_pushstring(L, r->manifest[key][(size_t)idx].get<std::string>().c_str());
        else lua_pushnil(L);
        return 1;
    });
    // ids de rede: no multiSIX o id da entidade já é o mesmo em todos (jogadores e entidades do servidor)
    for (const char* n : {"NetworkGetNetworkIdFromEntity", "NetworkGetEntityFromNetworkId"})
        rt.reg(n, [](lua_State* L) -> int { lua_pushinteger(L, luaL_optinteger(L, 1, 0)); return 1; });
    rt.reg("NetworkGetEntityOwner", [](lua_State* L) -> int { // jogador: ele mesmo; entidade do servidor: -1 (ninguém)
        int id = (int)luaL_optinteger(L, 1, 0);
        lua_pushinteger(L, RM(L).srv_.clients_.count((uint16_t)id) ? id : -1);
        return 1;
    });
    rt.reg("NetworkGetFirstEntityOwner", [](lua_State* L) -> int { lua_pushinteger(L, -1); return 1; });
    rt.reg("DoesPlayerExist", [](lua_State* L) -> int {
        lua_pushboolean(L, RM(L).srv_.clients_.count((uint16_t)luaL_optinteger(L, 1, 0)) > 0);
        return 1;
    });
    // placa: guardada no state bag da entidade (Entity(veh).state.plate), igual para todos
    rt.reg("SetVehicleNumberPlateText", [](lua_State* L) -> int {
        int id = (int)luaL_checkinteger(L, 1);
        std::string plate = luaL_checkstring(L, 2);
        if (plate.size() > 8) plate.resize(8);
        RM(L).srv_.setStateBag("entity:" + std::to_string(id), "plate", json(plate).dump());
        return 0;
    });
    rt.reg("GetVehicleNumberPlateText", [](lua_State* L) -> int {
        auto* e = RM(L).srv_.authorityState().getBag("entity:" + std::to_string(luaL_checkinteger(L, 1)), "plate");
        json j = e ? json::parse(e->json, nullptr, false) : json();
        if (j.is_string()) lua_pushstring(L, j.get<std::string>().c_str());
        else lua_pushstring(L, "");
        return 1;
    });
    // funções do servidor do FiveM que aqui não têm o que fazer (o multiSIX cuida do mapa/tipo de jogo e do dono das entidades)
    for (const char* n : {"SetMapName", "SetGameType", "SetEntityOrphanMode", "SetRoutingBucketPopulationEnabled", "SetRoutingBucketEntityLockdownMode",
                          "SetPlayerCullingRadius", "SetEntityDistanceCullingRadius", "SetEntityIgnoreRequestControlFilter", "FlagServerAsPrivate"})
        rt.reg(n, [](lua_State*) -> int { return 0; });
    // __sixm_listdir(caminho) -> nomes | nil : só dentro da pasta de recursos (o ox_lib lista pastas com io.popen("dir ..."))
    rt.reg("__sixm_listdir", [](lua_State* L) -> int {
        std::error_code ec;
        fs::path root = fs::weakly_canonical(fs::u8path(RM(L).dir_), ec);
        fs::path p = fs::weakly_canonical(fs::u8path(luaL_checkstring(L, 1)), ec);
        std::string rs = u8g(root), ps = u8g(p);
        if (ec || ps.compare(0, rs.size(), rs) != 0 || !fs::is_directory(p, ec)) return lua_pushnil(L), 1;
        lua_newtable(L);
        std::vector<std::string> names;
        for (auto it = fs::directory_iterator(p, ec); !ec && it != fs::directory_iterator(); it.increment(ec)) names.push_back(u8(it->path().filename()));
        std::sort(names.begin(), names.end());
        for (size_t i = 0; i < names.size(); i++) {
            lua_pushstring(L, names[i].c_str());
            lua_rawseti(L, -2, (lua_Integer)i + 1);
        }
        return 1;
    });
    rt.reg("GetNumResourceMetadata", [](lua_State* L) -> int {
        Resource* r = RM(L).find(luaL_checkstring(L, 1));
        std::string key = luaL_checkstring(L, 2);
        lua_pushinteger(L, r && r->manifest.contains(key) && r->manifest[key].is_array() ? (lua_Integer)r->manifest[key].size() : 0);
        return 1;
    });
    rt.reg("GetResourcePath", [](lua_State* L) -> int {
        Resource* r = RM(L).find(luaL_checkstring(L, 1));
        if (r) lua_pushstring(L, u8(fs::absolute(fs::u8path(r->dir))).c_str());
        else lua_pushnil(L);
        return 1;
    });
    rt.reg("LoadResourceFile", [](lua_State* L) -> int { // lê um arquivo de um recurso (só dentro da pasta dele)
        Resource* r = RM(L).findProv(luaL_checkstring(L, 1));
        std::string path = luaL_checkstring(L, 2), data;
        if (r && safeRelPath(path) && readFile(r->dir + "/" + path, data)) lua_pushlstring(L, data.data(), data.size());
        else lua_pushnil(L);
        return 1;
    });
    rt.reg("SaveResourceFile", [](lua_State* L) -> int { // SaveResourceFile(recurso, caminho, texto[, tamanho]): grava só dentro da pasta do recurso
        Resource* r = RM(L).find(luaL_checkstring(L, 1));
        std::string path = luaL_checkstring(L, 2);
        size_t len = 0;
        const char* data = luaL_checklstring(L, 3, &len);
        lua_Integer want = luaL_optinteger(L, 4, -1);
        if (want >= 0 && (size_t)want < len) len = (size_t)want;
        bool ok = false;
        if (r && safeRelPath(path) && len <= (16u << 20)) {
            // v122c: força o conteúdo para o disco antes da troca e guarda o último bom em <arquivo>.bak
            // (gravar_seguro.h: um PC travado deixou dados/personagens.json só com zeros)
            ok = gravarSeguro(std::filesystem::path(r->dir) / path, data, len);
        }
        lua_pushboolean(L, ok);
        return 1;
    });
    rt.reg("StartResource", [](lua_State* L) -> int {
        std::string n = luaL_checkstring(L, 1);
        auto& rm = RM(L);
        rm.defer([&rm, n] { std::string e; if (!rm.start(n, &e)) rm.log_(e); });
        lua_pushboolean(L, rm.find(n) != nullptr);
        return 1;
    });
    rt.reg("StopResource", [](lua_State* L) -> int {
        std::string n = luaL_checkstring(L, 1);
        auto& rm = RM(L);
        rm.defer([&rm, n] { std::string e; if (!rm.stop(n, &e)) rm.log_(e); });
        lua_pushboolean(L, rm.find(n) != nullptr);
        return 1;
    });
}

} // namespace lvserver
