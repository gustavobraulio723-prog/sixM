// Testes do núcleo. Uso: tests.exe <baseUrl-do-servidor-de-teste> <pasta-servida> <fakegame.exe>
// O servidor de teste (tests/server.py) serve a pasta; o prefixo /norange/ ignora o cabeçalho Range.
#include "../src/core/launcher.h"
#include "../src/core/net.h"
#include "../src/core/i18n.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <algorithm>
#include <cstring>
#include <windows.h>

#include <cstdio>
#include <random>
#include <thread>

#include "setup/setup_plan.h"
using namespace lv;

static int passed = 0, failed = 0;
#define CHECK(c) do { if (!(c)) throw std::runtime_error("falhou: " #c " (linha " + std::to_string(__LINE__) + ")"); } while (0)

template <class F>
static void test(const char* name, F f) {
    try { f(); passed++; printf("ok   - %s\n", name); }
    catch (const std::exception& e) { failed++; printf("FAIL - %s: %s\n", name, e.what()); }
    fflush(stdout);
}

template <class F>
static bool throwsWith(F f, const char* part) {
    try { f(); } catch (const std::exception& e) { return strstr(e.what(), part) != nullptr; }
    return false;
}

static std::string rnd(size_t n) {
    static std::mt19937 g(42);
    std::string s(n, '\0');
    for (auto& c : s) c = (char)(g() & 0xff);
    return s;
}

static fs::path tmpDir() {
    wchar_t b[MAX_PATH];
    GetTempPathW(MAX_PATH, b);
    static int k = 0;
    static const unsigned run = (unsigned)GetTickCount() ^ (GetCurrentProcessId() << 16);
    fs::path p = fs::path(b) / (L"lvtest-" + std::to_wstring(run) + L"-" + std::to_wstring(k++));
    fs::remove_all(p);
    fs::create_directories(p);
    return p;
}

static void put(const fs::path& p, const std::string& data) {
    fs::create_directories(p.parent_path());
    File f(p, File::Write);
    f.write(data.data(), data.size());
}
static std::string get(const fs::path& p) { return readFileText(p, 1u << 30); }

struct Pkg {
    std::string name;
    std::vector<std::pair<std::string, std::string>> files;
};

static Manifest makeManifest(const std::string& baseUrl, const Pkg& pkg, const std::string& version = "1.0.0") {
    Manifest m;
    m.version = version;
    m.executable = "game.exe";
    m.baseUrl = baseUrl + pkg.name + "/";
    for (auto& [p, d] : pkg.files) m.files.push_back({p, d.size(), sha256Bytes(d.data(), d.size())});
    return m;
}

int main(int argc, char** argv) {
    SetConsoleOutputCP(CP_UTF8);
    setLang(Lang::Pt); // os testes conferem pedaços das mensagens em português (o padrão do launcher é inglês)
    if (argc < 4) { printf("uso: tests.exe <baseUrl> <pasta-servida> <fakegame.exe>\n"); return 2; }
    std::string base = argv[1];
    if (base.back() != '/') base += '/';
    fs::path www = u8path(argv[2]);
    fs::path fake = u8path(argv[3]);

    Pkg pkg{"pkg", {{"game.exe", rnd(300000)}, {"data/pack.bin", rnd(500000)}, {"data/sub dir/a.txt", "olá mundo"}}};
    for (auto& [p, d] : pkg.files) put(safeJoin(www / L"pkg", p), d);

    test("instala, verifica status e pula arquivos íntegros", [&] {
        auto dir = tmpDir();
        auto m = makeManifest(base, pkg);
        CHECK(checkStatus(m, dir) == InstallStatus::NotInstalled);
        int phases = 0;
        std::atomic<bool> cancel{false};
        auto r = install(m, dir, [&](const Progress& p) { phases |= 1 << p.phase; }, cancel);
        CHECK(r.downloaded == 3);
        CHECK(phases == 7);
        CHECK(get(dir / L"data" / L"sub dir" / L"a.txt") == "olá mundo");
        CHECK(checkStatus(m, dir) == InstallStatus::Ready);
        CHECK(install(m, dir, {}, cancel).downloaded == 0);
        CHECK(checkStatus(makeManifest(base, pkg, "2.0.0"), dir) == InstallStatus::Update);
        put(dir / L"game.exe", "x");
        CHECK(checkStatus(m, dir) == InstallStatus::Repair);
        CHECK(install(m, dir, {}, cancel).downloaded == 1);
    });

    test("retoma download parcial (Range)", [&] {
        auto dir = tmpDir();
        auto m = makeManifest(base, pkg);
        put(dir / L"data" / L"pack.bin.part", pkg.files[1].second.substr(0, 200000));
        uint64_t resumed = 0;
        std::atomic<bool> cancel{false};
        install(m, dir, [&](const Progress& p) { if (p.phase == Progress::Downloading && !resumed) resumed = p.done; }, cancel);
        CHECK(resumed >= 200000);
        CHECK(get(dir / L"data" / L"pack.bin") == pkg.files[1].second);
    });

    test("recomeça se o servidor ignora Range", [&] {
        auto dir = tmpDir();
        auto m = makeManifest(base + "norange/", pkg);
        put(dir / L"data" / L"pack.bin.part", pkg.files[1].second.substr(0, 1000));
        std::atomic<bool> cancel{false};
        install(m, dir, {}, cancel);
        CHECK(get(dir / L"data" / L"pack.bin") == pkg.files[1].second);
    });

    test("rejeita arquivo adulterado (hash)", [&] {
        Pkg bad{"bad", {{"game.exe", rnd(300000)}}};
        put(www / L"bad" / L"game.exe", rnd(300000));
        auto dir = tmpDir();
        std::atomic<bool> cancel{false};
        CHECK(throwsWith([&] { install(makeManifest(base, bad), dir, {}, cancel); }, "Hash incorreto"));
        CHECK(fileSize(dir / L"game.exe") < 0);
    });

    test("cancelamento mantém o .part para retomar", [&] {
        Pkg big{"big", {{"game.exe", rnd(12u << 20)}}};
        put(www / L"big" / L"game.exe", big.files[0].second);
        auto dir = tmpDir();
        auto m = makeManifest(base, big);
        std::atomic<bool> cancel{false};
        bool got = false;
        try {
            install(m, dir, [&](const Progress& p) { if (p.phase == Progress::Downloading && p.done > 0) cancel = true; }, cancel);
        } catch (const Cancelled&) { got = true; }
        CHECK(got);
        CHECK(checkStatus(m, dir) == InstallStatus::NotInstalled);
        cancel = false;
        install(m, dir, {}, cancel);
        CHECK(checkStatus(m, dir) == InstallStatus::Ready);
    });

    test("manifest: bloqueia traversal, caminho absoluto, HTTP remoto e hash inválido", [&] {
        auto mk = [](const std::string& base, const std::string& path, const std::string& exe = "game.exe") {
            return "{\"version\":\"1\",\"executable\":\"" + exe + "\",\"baseUrl\":\"" + base +
                   "\",\"files\":[{\"path\":\"game.exe\",\"size\":1,\"sha256\":\"" + std::string(64, 'a') +
                   "\"},{\"path\":\"" + path + "\",\"size\":1,\"sha256\":\"" + std::string(64, 'b') + "\"}]}";
        };
        CHECK(throwsWith([&] { parseManifest(mk("https://x.com/", "../evil.dll")); }, "fora"));
        CHECK(throwsWith([&] { parseManifest(mk("https://x.com/", "C:/Windows/x.dll")); }, "absoluto"));
        CHECK(throwsWith([&] { parseManifest(mk("https://x.com/", "/etc/passwd")); }, "absoluto"));
        CHECK(throwsWith([&] { parseManifest(mk("http://evil.com/", "a.dll")); }, "HTTPS"));
        CHECK(throwsWith([&] { parseManifest(mk("https://x.com/", "a.dll", "outro.exe")); }, "executable"));
        CHECK(throwsWith([&] { parseManifest("{nope"); }, "JSON"));
        CHECK(parseManifest(mk("https://x.com/", "pasta/a b.dll")).files.size() == 2);
        CHECK(makeManifest("https://x.com/", Pkg{"p", {{"a b/ç.txt", "x"}}}).fileUrl("a b/ç.txt") == "https://x.com/p/a%20b/%C3%A7.txt");
    });

    test("manifest: auto-atualização do launcher (versão, url relativa, hash)", [&] {
        std::string base = "{\"version\":\"1\",\"executable\":\"g.exe\",\"baseUrl\":\"https://x.com/c/\","
                           "\"files\":[{\"path\":\"g.exe\",\"size\":1,\"sha256\":\"" + std::string(64, 'a') + "\"}]";
        CHECK(!parseManifest(base + "}").launcher);
        auto m = parseManifest(base + ",\"launcher\":{\"version\":\"1.2.0\",\"url\":\"6M.exe\",\"size\":5,\"sha256\":\"" +
                               std::string(64, 'C') + "\"}}");
        CHECK(m.launcher && m.launcher->url == "https://x.com/c/6M.exe" && m.launcher->sha256 == std::string(64, 'c'));
        CHECK(throwsWith([&] { parseManifest(base + ",\"launcher\":{\"version\":\"2\",\"url\":\"http://e.com/a.exe\",\"size\":5,\"sha256\":\"" +
                                             std::string(64, 'c') + "\"}}"); }, "HTTPS"));
        CHECK(throwsWith([&] { parseManifest(base + ",\"launcher\":{\"version\":\"2\",\"url\":\"a.exe\",\"size\":5}}"); }, "sha256"));
        CHECK(compareVersions("1.0.10", "1.0.9") > 0 && compareVersions("1.0", "1.0.0") == 0 && compareVersions("0.9", "1") < 0);
        std::atomic<bool> noCancel{false};
        CHECK(!selfUpdate(m, "1.2.0", noCancel)); // mesma versão: não faz nada
    });

    // ------------------------------------------------ jogo original
    Pkg gameFiles{"", {{"game.exe", rnd(100000)}, {"x64/data.rpf", rnd(250000)}, {"x64/audio/a.rpf", rnd(50000)}}};
    auto makeGame = [&] {
        auto d = tmpDir();
        for (auto& [p, data] : gameFiles.files) put(safeJoin(d, p), data);
        return d;
    };
    GameCheck gc;
    gc.executable = "game.exe";
    for (auto& [p, d] : gameFiles.files)
        gc.files.push_back({p, d.size(), p.size() > 4 && p.substr(p.size() - 4) == ".exe" ? sha256Bytes(d.data(), d.size()) : ""});

    test("verifica o GTA VI: íntegro, ausente, tamanho e hash alterados", [&] {
        auto d = makeGame();
        CHECK(verifyGame(d, gc, true).ok());
        fs::remove(d / L"x64" / L"audio" / L"a.rpf");
        auto r1 = verifyGame(d, gc, false);
        CHECK(r1.missing.size() == 1 && !r1.ok());
        put(d / L"x64" / L"audio" / L"a.rpf", "curto");
        CHECK(verifyGame(d, gc, false).sizeMismatch.size() == 1);
        put(d / L"x64" / L"audio" / L"a.rpf", gameFiles.files[2].second);
        put(d / L"game.exe", rnd(100000)); // mesmo tamanho, conteúdo diferente
        CHECK(verifyGame(d, gc, false).ok());
        auto r2 = verifyGame(d, gc, true);
        CHECK(r2.hashMismatch.size() == 1 && r2.hashMismatch[0] == "game.exe");
    });

    test("localiza o jogo: preferida, searchPaths, recusa pasta errada", [&] {
        auto d = makeGame();
        auto empty = tmpDir();
        GameConfig cfg;
        cfg.searchPaths = {pathStr(empty), pathStr(d)};
        CHECK(findGame(cfg, "game.exe", {}) == d);
        CHECK(findGame(GameConfig{}, "game.exe", {pathStr(d)}) == d);
        CHECK(!findGame(GameConfig{}, "game.exe", {pathStr(empty)}));
        CHECK(!isGameDir(d, "../x.exe"));
        GameConfig withPath;
        withPath.path = pathStr(d);
        CHECK(findGame(withPath, "game.exe", {""}) == d);
    });

    test("gamecheck inválido, lista de servidores e info.json", [&] {
        CHECK(throwsWith([] { parseGameCheck(R"({"executable":"g.exe","files":[{"path":"../x","size":1}]})"); }, "fora"));
        CHECK(throwsWith([] { parseGameCheck(R"({"executable":"g.exe","files":[{"path":"a","size":1}]})"); }, "executable"));
        auto l = parseServerList(R"([{"name":"A","host":"h","port":1234,"tags":["rp"]}])");
        CHECK(l.size() == 1 && l[0].display() == "A" && l[0].key() == "h:1234" && l[0].tags[0] == "rp");
        CHECK(throwsWith([] { parseServerList(R"([{"host":"","port":1}])"); }, "inválido"));
        CHECK(throwsWith([] { parseServerList(R"([{"host":"h","port":1,"infoUrl":"http://evil.com/x"}])"); }, "HTTPS"));
        CHECK(throwsWith([] { parseServerList("[]"); }, "vazia"));
        CHECK(parseServerList("[]", true).empty()); // lista pública sem ninguém online
        CHECK(throwsWith([] { parseServerList("{}", true); }, "JSON"));
        // lista fixa + lista pública do master: fixa primeiro, sem repetir host:porta, com teto
        auto fixed = parseServerList(R"([{"name":"Fixo","host":"Play.Meu.com","port":30120},{"name":"Local","host":"127.0.0.1","port":30121}])");
        auto pub = parseServerList(R"([{"name":"Repetido","host":"play.meu.com","port":30120,"players":9,"maxPlayers":64,"ping":12,"lastSeen":3},
                                       {"name":"Publico A","host":"10.0.0.5","port":30120,"tags":["rp"]},
                                       {"name":"Publico B","host":"10.0.0.5","port":30121},
                                       {"name":"Publico C","host":"10.0.0.6","port":30120}])");
        auto all = mergeServerLists(fixed, pub);
        CHECK(all.size() == 5 && all[0].name == "Fixo" && all[1].name == "Local" && all[2].name == "Publico A" && all[4].name == "Publico C");
        CHECK(mergeServerLists(fixed, pub, 2).size() == 4);
        CHECK(mergeServerLists(fixed, {}).size() == 2 && mergeServerLists({}, pub).size() == 4);
        ServerInfo s;
        s.applyLive(R"({"name":"Leonida RP","players":12,"maxPlayers":64,"tags":["rp","pt-br"],"version":"1.2"})");
        CHECK(s.display() == "Leonida RP" && s.players == 12 && s.maxPlayers == 64 && s.tags.size() == 2 && s.version == "1.2");
        s.applyLive("lixo");
        CHECK(s.players == 12);
        put(www / L"info.json", R"({"players":3,"maxPlayers":10})");
        s.applyLive(httpGetText(base + "info.json"));
        CHECK(s.players == 3 && s.maxPlayers == 10);
    });

    test("argumentos opcionais: licença, senha e personagem", [] {
        std::vector<std::string> t = {"-online", "-connect", "{host}:{port}", "-name", "{player}", "-license", "{license}",
                                      "-password", "{password}", "-character", "{character}", "-charname", "{charactername}"};
        LaunchExtras ex;
        ex.license = "lv1-abc";
        ex.character = "c7";
        ex.characterName = "Ana Silva";
        auto a = buildArgs(t, "1.2.3.4", 30120, "Brau", "C:\\GTA", ex);
        CHECK((a == std::vector<std::string>{"-online", "-connect", "1.2.3.4:30120", "-name", "Brau", "-license", "lv1-abc",
                                             "-character", "c7", "-charname", "Ana Silva"})); // sem senha: "-password" some junto
        LaunchExtras ex2;
        ex2.launcherDir = "C:\\Users\\Ian\\AppData\\Local\\Programs\\6M";
        auto v = buildArgs({"-vodka", "{launcherdir}\\jogo"}, "h", 1, "x", "g", ex2);
        CHECK((v == std::vector<std::string>{"-vodka", "C:\\Users\\Ian\\AppData\\Local\\Programs\\6M\\jogo"}));
        auto b = buildArgs({"-connect", "{host}:{port}"}, "h", 1, "x", "g"); // template antigo continua igual
        CHECK((b == std::vector<std::string>{"-connect", "h:1"}));
        ServerInfo s;
        s.applyLive(R"({"password":true,"requireLicense":true})");
        CHECK(s.needsPassword && s.requireLicense);
        s.applyLive(R"({"password":false})");
        CHECK(!s.needsPassword);
    });

    test("tela de carregamento do servidor", [] {
        ServerInfo s;
        s.applyLive(R"({"loadingScreen":{"image":"https://cdn.x/bg.jpg","title":"Vice RP","text":"Oi","color":"#33ccff",
                        "music":"http://evil.com/a.mp3","rules":["Sem RDM","","Respeite"]}})");
        CHECK(s.loading.image == "https://cdn.x/bg.jpg" && s.loading.title == "Vice RP" && s.loading.text == "Oi");
        CHECK(s.loading.color == 0xFF33CCFFu && s.loading.music.empty() && s.loading.rules.size() == 2);
        s.applyLive(R"({"loadingScreen":"https://x.com/load.json"})");
        CHECK(s.loading.empty() && s.loadingUrl == "https://x.com/load.json");
        s.applyLive(R"({"loadingScreen":"http://x.com/load.json"})");
        CHECK(s.loadingUrl.empty());
        auto ls = parseLoadingScreen(R"({"color":"red","title":")" + std::string(300, 'a') + R"("})");
        CHECK(ls.color == 0 && ls.title.size() < 90);
        std::string png = std::string("\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR", 16) + std::string("\0\0\x07\x80\0\0\x04\x38", 8);
        int w = 0, h = 0;
        CHECK(sniffImage(png, &w, &h) && w == 1920 && h == 1080);
        std::string big = png; big[18] = 0x20; // 8192+ de largura
        CHECK(!sniffImage(big));
        std::string jpg = std::string("\xFF\xD8\xFF\xE0\0\x04" "ab\xFF\xC0\0\x11\x08\x02\xD0\x05\0\x03xxxxxxxx", 26);
        CHECK(sniffImage(jpg, &w, &h) && w == 1280 && h == 720);
        CHECK(!sniffImage("GIF89a.........................") && !sniffImage("<html>"));
        CHECK(sniffAudio(std::string("ID3\x04\0\0\0\0\0\0\0\0", 12)) && !sniffAudio("<html><body>x"));
    });

    test("host:porta da conexão direta", [] {
        std::string h; int p = 0;
        CHECK(parseHostPort("127.0.0.1:30120", h, p) && h == "127.0.0.1" && p == 30120);
        CHECK(parseHostPort(" play.exemplo.com ", h, p) && h == "play.exemplo.com" && p == 30120);
        CHECK(parseHostPort("[::1]:40000", h, p) && h == "::1" && p == 40000);
        CHECK(!parseHostPort("h:99999", h, p));
        CHECK(!parseHostPort("h:abc", h, p));
        CHECK(!parseHostPort("", h, p));
    });

    test("configuração: cria padrão, lê e grava só game.path", [] {
        auto f = tmpDir() / L"launcher.config.json";
        std::string err;
        auto c = LauncherConfig::load(f, &err);
        CHECK(err.empty() && fileSize(f) > 0 && c.servers.size() == 1 && c.launchArgs.size() == 13);
        auto txt = get(f);
        txt.insert(1, "\n  \"extra\": 123,");
        put(f, txt);
        CHECK(saveConfigGamePath(f, "D:\\Jogos\\GTA VI"));
        CHECK(LauncherConfig::load(f).game.path == "D:\\Jogos\\GTA VI");
        CHECK(get(f).find("\"extra\": 123") != std::string::npos);
        put(f, "{quebrado");
        LauncherConfig::load(f, &err);
        CHECK(!err.empty());
        CHECK(!saveConfigGamePath(f, "x")); // não sobrescreve arquivo quebrado
    });

    test("ping TCP e nome de jogador", [&] {
        std::string host; int port = 0;
        CHECK(parseHostPort(base.substr(7, base.find('/', 7) - 7), host, port));
        auto up = tcpPing(host, port);
        CHECK(up.online && up.ms >= 1);
        CHECK(!tcpPing("127.0.0.1", 1, 500).online);
        CHECK(sanitizePlayer("ab").empty());
        CHECK(sanitizePlayer("Jo$ão;rm") == "Joãorm");
        CHECK(sanitizePlayer("  Brau  ") == "Brau");
    });

    test("abre o cliente com os argumentos do modo online (aspas e espaços)", [&] {
        auto dir = tmpDir();
        fs::copy_file(fake, dir / L"game.exe");
        Manifest m;
        m.executable = "game.exe";
        ServerInfo s;
        s.host = "10.0.0.5";
        s.port = 30120;
        std::vector<std::string> tmpl{"-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}"};
        launchGame(dir, m, s, tmpl, "Brau Teste", u8path("C:\\Jogos\\GTA VI\\"));
        fs::path out = dir / L"args.txt";
        for (int i = 0; i < 50 && fileSize(out) <= 0; i++) std::this_thread::sleep_for(std::chrono::milliseconds(100));
        std::string got = get(out);
        CHECK(got == "-online|-connect|10.0.0.5:30120|-name|Brau Teste|-gamepath|C:\\Jogos\\GTA VI\\");
        CHECK(narrow(quoteArg(L"a\"b")) == "\"a\\\"b\"");
    });

    test("acha o VODKA do 6M ou diz para rodar o instalador", [&] {
        auto root = tmpDir();
        auto local = root / L"local", launcher = root / L"l";
        createDirs(launcher);
        CHECK(findVodkaDir(launcher, local).empty());
        CHECK(std::string(kVodkaMissingMsg).find("6M-Setup.exe") != std::string::npos);
        createDirs(local / L"VODKA");
        writeFileText(local / L"VODKA" / L"vodka.exe", "x");
        CHECK(findVodkaDir(launcher, local).empty()); // falta o vodka-launcher.exe
        writeFileText(local / L"VODKA" / L"vodka-launcher.exe", "x");
        CHECK(findVodkaDir(launcher, local) == local / L"VODKA");
        createDirs(launcher / L"jogo");
        writeFileText(launcher / L"jogo" / L"vodka.exe", "x");
        writeFileText(launcher / L"jogo" / L"vodka-launcher.exe", "x");
        CHECK(findVodkaDir(launcher, local) == launcher / L"jogo");
    });

    test("instalador: lista de arquivos e nunca sobrescreve sixm.ini", [&] {
        std::string ok = R"({"version":"1","baseUrl":"https://x.test/s/","launcher":"6M-launcher/6M.exe","files":[
            {"path":"vodka.exe","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"},
            {"path":"mods/sixm.ini","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","keep":true}]})";
        auto m = setup::parseManifest(ok);
        CHECK(m.files.size() == 2 && m.totalBytes() == 6 && m.gameExecutable == "game_scarlett_master.exe");
        auto sha = [] { return std::string("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"); };
        auto bad = [] { return std::string("00"); };
        CHECK(setup::decide(m.files[0], -1, sha) == setup::Action::Download);
        CHECK(setup::decide(m.files[0], 3, sha) == setup::Action::SkipSame);
        CHECK(setup::decide(m.files[0], 3, bad) == setup::Action::Download);
        CHECK(setup::decide(m.files[1], 99, bad) == setup::Action::KeepPlayer);
        std::string bo;
        CHECK(setup::fixBindings("# DpadUp = Up\r\nHorn = N\r\nDpadUp = Up\r\nX = 1\r\n", bo));
        CHECK(bo == "# DpadUp = Up\r\nHorn = N\r\nDpadUp = none\r\nX = 1\r\n");
        { std::string b2; CHECK(!setup::fixBindings(bo, b2)); }
        CHECK(!setup::fixBindings("A = Shift\n", bo));
        CHECK(setup::fixBindings("DpadRight = E, Right\r\n", bo) && bo == "DpadRight = E\r\n");
        { std::string b3; CHECK(!setup::fixBindings("DpadRight = E\r\n", b3)); }
        CHECK(setup::decide(m.files[1], -1, bad) == setup::Action::Download);
        auto with = [&](const char* from, const char* to) { std::string t = ok; t.replace(t.find(from), strlen(from), to); return t; };
        CHECK(throwsWith([&] { setup::parseManifest(with("vodka.exe", "../vodka.exe")); }, "fora"));
        CHECK(throwsWith([&] { setup::parseManifest(with("vodka.exe", "mods/accounts.json")); }, "contas"));
        CHECK(throwsWith([&] { setup::parseManifest(with("https://x.test", "http://x.test")); }, "HTTPS"));
    });

    test("idiomas: en padrão, pt e fr, parâmetros e tabela completa", [] {
        CHECK(parseLang("") == Lang::En && parseLang("xx") == Lang::En && parseLang("EN") == Lang::En);
        CHECK(parseLang("pt") == Lang::Pt && parseLang("pt-BR") == Lang::Pt && parseLang("pt_br") == Lang::Pt);
        CHECK(parseLang("fr") == Lang::Fr && parseLang("fr-FR") == Lang::Fr);
        setLang(Lang::En);
        CHECK(std::string(tr("Jogar agora")) == "Play now");
        CHECK(std::string(tr("texto sem tradução")) == "texto sem tradução");
        CHECK(std::string(tr("Conectar##btn")) == "Connect##btn");
        CHECK(trf("Bem-vindo de volta, {1}.", {"Ian"}) == "Welcome back, Ian.");
        setLang(Lang::Fr);
        CHECK(std::string(tr("Jogar agora")) == "Jouer maintenant");
        CHECK(trf("{1} de {2} arquivos", {"3", "9"}) == "3 fichiers sur 9");
        setLang(Lang::Pt);
        CHECK(std::string(tr("Jogar agora")) == "Jogar agora");
        CHECK(std::string(langCode(Lang::Fr)) == "fr");
        // toda linha tem inglês e francês, com os mesmos {n} e %x do português
        auto marks = [](const char* s) {
            std::string m;
            for (const char* p = s; *p; p++) {
                if (p[0] == '{' && p[1] >= '1' && p[1] <= '9' && p[2] == '}') m += p[1];
                if (p[0] == '%') { m += '%'; m += p[1]; if (p[1]) p++; }
            }
            std::sort(m.begin(), m.end());
            return m;
        };
        CHECK(trCount() > 200);
        for (size_t i = 0; i < trCount(); i++) {
            const char *pt, *en, *fr;
            CHECK(trEntry(i, &pt, &en, &fr));
            if (!*en || !*fr || marks(pt) != marks(en) || marks(pt) != marks(fr)) throw std::runtime_error(std::string("linha ruim: ") + pt);
        }
    });

    printf("\n%d passaram, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
