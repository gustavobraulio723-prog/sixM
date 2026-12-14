// Testes do núcleo. Uso: tests.exe <baseUrl-do-servidor-de-teste> <pasta-servida> <fakegame.exe>
// O servidor de teste (tests/server.py) serve a pasta; o prefixo /norange/ ignora o cabeçalho Range.
#include "../src/core/launcher.h"
#include "../src/core/net.h"

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <cstring>
#include <windows.h>

#include <cstdio>
#include <random>
#include <thread>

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
        ServerInfo s;
        s.applyLive(R"({"name":"Leonida RP","players":12,"maxPlayers":64,"tags":["rp","pt-br"],"version":"1.2"})");
        CHECK(s.display() == "Leonida RP" && s.players == 12 && s.maxPlayers == 64 && s.tags.size() == 2 && s.version == "1.2");
        s.applyLive("lixo");
        CHECK(s.players == 12);
        put(www / L"info.json", R"({"players":3,"maxPlayers":10})");
        s.applyLive(httpGetText(base + "info.json"));
        CHECK(s.players == 3 && s.maxPlayers == 10);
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
        CHECK(err.empty() && fileSize(f) > 0 && c.servers.size() == 1 && c.launchArgs.size() == 7);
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

    printf("\n%d passaram, %d falharam\n", passed, failed);
    return failed ? 1 : 0;
}
