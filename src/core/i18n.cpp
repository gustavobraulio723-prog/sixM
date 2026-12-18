#include "i18n.h"

#include <atomic>
#include <cctype>
#include <cstring>
#include <mutex>
#include <unordered_map>

namespace lv {
namespace {

struct Entry { const char* pt; const char* en; const char* fr; };
const Entry kTable[] = {
#include "i18n_table.inc"
};

std::atomic<int> g_lang{0}; // inglês até alguém dizer outra coisa

const std::unordered_map<std::string, const Entry*>& index() {
    static const auto* m = [] {
        auto* x = new std::unordered_map<std::string, const Entry*>();
        for (const auto& e : kTable) x->emplace(e.pt, &e);
        return x;
    }();
    return *m;
}

const char* pick(const Entry* e, Lang l) {
    const char* s = l == Lang::Pt ? e->pt : l == Lang::Fr ? e->fr : e->en;
    if (!s || !*s) s = e->en && *e->en ? e->en : e->pt; // francês faltando: inglês
    return s;
}

} // namespace

Lang lang() { return (Lang)g_lang.load(); }
void setLang(Lang l) { g_lang = (int)l; }

Lang parseLang(const std::string& code) {
    std::string c;
    for (char ch : code) {
        if (ch == '-' || ch == '_') break;
        c += (char)std::tolower((unsigned char)ch);
    }
    if (c == "pt" || c == "ptbr" || c == "br") return Lang::Pt;
    if (c == "fr") return Lang::Fr;
    return Lang::En;
}

const char* langCode(Lang l) { return l == Lang::Pt ? "pt" : l == Lang::Fr ? "fr" : "en"; }

const char* tr(const char* pt) {
    if (!pt || !*pt) return pt ? pt : "";
    Lang l = lang();
    const auto& ix = index();
    if (auto it = ix.find(pt); it != ix.end()) return pick(it->second, l);
    const char* hh = std::strstr(pt, "##");
    if (!hh || hh == pt) return pt;
    // "Texto##id": traduz o texto, mantém o id (cache por idioma; os nós do unordered_map não mudam de lugar)
    static std::mutex m;
    static std::unordered_map<std::string, std::string> cache[3];
    std::lock_guard lk(m);
    auto& c = cache[(int)l];
    if (auto it = c.find(pt); it != c.end()) return it->second.c_str();
    std::string head(pt, hh - pt);
    std::string out = pt;
    if (auto it = ix.find(head); it != ix.end()) out = std::string(pick(it->second, l)) + hh;
    return c.emplace(pt, std::move(out)).first->second.c_str();
}

std::string tr(const std::string& pt) { return tr(pt.c_str()); }

std::string trf(const char* pt, std::initializer_list<std::string> args) {
    std::string t = tr(pt), out;
    out.reserve(t.size() + 32);
    for (size_t i = 0; i < t.size(); i++) {
        if (t[i] == '{' && i + 2 < t.size() && t[i + 1] >= '1' && t[i + 1] <= '9' && t[i + 2] == '}') {
            size_t n = (size_t)(t[i + 1] - '1');
            if (n < args.size()) out += *(args.begin() + n);
            i += 2;
        } else out += t[i];
    }
    return out;
}

bool trHas(const char* pt) { return pt && index().count(pt); }
size_t trCount() { return sizeof kTable / sizeof kTable[0]; }
bool trEntry(size_t i, const char** pt, const char** en, const char** fr) {
    if (i >= trCount()) return false;
    *pt = kTable[i].pt, *en = kTable[i].en, *fr = kTable[i].fr;
    return true;
}

} // namespace lv
