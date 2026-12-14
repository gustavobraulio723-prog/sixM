using System.Net;
using System.Security.Cryptography;
using System.Text;
using Leonida.Core;

// Testes do núcleo (sem dependências): dotnet run --project tests
int failed = 0, passed = 0;
async Task Test(string name, Func<Task> body)
{
    try { await body(); passed++; Console.WriteLine($"ok   - {name}"); }
    catch (Exception e) { failed++; Console.WriteLine($"FAIL - {name}: {e.Message}"); }
}
void Assert(bool c, string msg = "asserção falhou") { if (!c) throw new Exception(msg); }
async Task Throws(Func<Task> f, string contains)
{
    try { await f(); }
    catch (Exception e) when (e.Message.Contains(contains) || e is OperationCanceledException && contains == "cancel") { return; }
    throw new Exception($"esperava erro contendo '{contains}'");
}

string Sha(byte[] b) => Convert.ToHexString(SHA256.HashData(b)).ToLowerInvariant();
string Tmp() => Directory.CreateTempSubdirectory("leonida-").FullName;
byte[] Rand(int n) { var b = new byte[n]; RandomNumberGenerator.Fill(b); return b; }

// servidor HTTP local com suporte a Range
(HttpListener, int, List<(string, string?)>) Serve(Dictionary<string, byte[]> files, bool ignoreRange = false)
{
    var hits = new List<(string, string?)>();
    HttpListener l; int port;
    var rnd = new Random();
    while (true)
    {
        port = rnd.Next(20000, 60000);
        l = new HttpListener();
        l.Prefixes.Add($"http://127.0.0.1:{port}/");
        try { l.Start(); break; } catch { }
    }
    _ = Task.Run(async () =>
    {
        while (l.IsListening)
        {
            HttpListenerContext c;
            try { c = await l.GetContextAsync(); } catch { return; }
            _ = Task.Run(async () =>
            {
                try
                {
                    var name = Uri.UnescapeDataString(c.Request.Url!.AbsolutePath.TrimStart('/'));
                    var range = c.Request.Headers["Range"];
                    lock (hits) hits.Add((name, range));
                    if (!files.TryGetValue(name, out var body)) { c.Response.StatusCode = 404; c.Response.Close(); return; }
                    int start = 0;
                    if (range != null && !ignoreRange) { start = int.Parse(range.Replace("bytes=", "").TrimEnd('-')); c.Response.StatusCode = 206; }
                    c.Response.ContentLength64 = body.Length - start;
                    await c.Response.OutputStream.WriteAsync(body.AsMemory(start));
                    c.Response.Close();
                }
                catch { try { c.Response.Abort(); } catch { } }
            });
        }
    });
    return (l, port, hits);
}

Manifest Make(int port, Dictionary<string, byte[]> files, string version = "1.0.0") => new()
{
    Version = version, Executable = "game.exe", BaseUrl = $"http://127.0.0.1:{port}/",
    Files = files.Select(kv => new ManifestFile { Path = kv.Key, Size = kv.Value.Length, Sha256 = Sha(kv.Value) }).ToList(),
};

var content = new Dictionary<string, byte[]>
{
    ["game.exe"] = Rand(300_000),
    ["data/pack.bin"] = Rand(500_000),
    ["data/sub dir/a.txt"] = Encoding.UTF8.GetBytes("olá mundo"),
};

await Test("instala, verifica status e pula arquivos íntegros", async () =>
{
    var (srv, port, hits) = Serve(content);
    using var dl = new Downloader();
    var dir = Tmp(); var m = Make(port, content);
    Assert(Downloader.CheckStatus(m, dir) == InstallStatus.NotInstalled);
    var phases = new HashSet<Phase>();
    var r = await dl.InstallAsync(m, dir, new Progress<Progress>(p => phases.Add(p.Phase)));
    await Task.Delay(100);
    Assert(r.Downloaded == 3);
    Assert(File.ReadAllText(Path.Combine(dir, "data", "sub dir", "a.txt")) == "olá mundo");
    Assert(Downloader.CheckStatus(m, dir) == InstallStatus.Ready);
    int before = hits.Count;
    Assert((await dl.InstallAsync(m, dir)).Downloaded == 0 && hits.Count == before, "não deveria baixar de novo");
    Assert(Downloader.CheckStatus(Make(port, content, "2.0.0"), dir) == InstallStatus.Update);
    File.WriteAllText(Path.Combine(dir, "game.exe"), "x");
    Assert(Downloader.CheckStatus(m, dir) == InstallStatus.Repair);
    Assert((await dl.InstallAsync(m, dir)).Downloaded == 1, "reparo deveria baixar 1");
    srv.Stop();
});

await Test("retoma download parcial com Range", async () =>
{
    var (srv, port, hits) = Serve(content);
    using var dl = new Downloader();
    var dir = Tmp(); var m = Make(port, content);
    Directory.CreateDirectory(Path.Combine(dir, "data"));
    File.WriteAllBytes(Path.Combine(dir, "data", "pack.bin.part"), content["data/pack.bin"][..200000]);
    await dl.InstallAsync(m, dir);
    Assert(hits.Any(h => h.Item1 == "data/pack.bin" && h.Item2 == "bytes=200000-"), "sem Range");
    Assert(File.ReadAllBytes(Path.Combine(dir, "data", "pack.bin")).SequenceEqual(content["data/pack.bin"]));
    srv.Stop();
});

await Test("recomeça se o servidor ignora Range", async () =>
{
    var (srv, port, _) = Serve(content, ignoreRange: true);
    using var dl = new Downloader();
    var dir = Tmp(); var m = Make(port, content);
    Directory.CreateDirectory(Path.Combine(dir, "data"));
    File.WriteAllBytes(Path.Combine(dir, "data", "pack.bin.part"), content["data/pack.bin"][..1000]);
    await dl.InstallAsync(m, dir);
    Assert(File.ReadAllBytes(Path.Combine(dir, "data", "pack.bin")).SequenceEqual(content["data/pack.bin"]));
    srv.Stop();
});

await Test("rejeita arquivo adulterado (hash)", async () =>
{
    var bad = new Dictionary<string, byte[]>(content) { ["game.exe"] = Rand(300_000) };
    var (srv, port, _) = Serve(bad);
    using var dl = new Downloader();
    var dir = Tmp(); var m = Make(port, content);
    await Throws(() => dl.InstallAsync(m, dir), "Hash incorreto");
    Assert(!File.Exists(Path.Combine(dir, "game.exe")));
    srv.Stop();
});

await Test("bloqueia path traversal, caminho absoluto e HTTP remoto", async () =>
{
    ManifestFile F(string p) => new() { Path = p, Size = 1, Sha256 = new string('a', 64) };
    Manifest M(string baseUrl, params string[] paths) => new()
    { Version = "1", Executable = "game.exe", BaseUrl = baseUrl, Files = paths.Select(F).ToList() };
    await Throws(() => { M("https://x.com/", "game.exe", "../evil.dll").Validate(); return Task.CompletedTask; }, "fora");
    await Throws(() => { M("https://x.com/", "game.exe", "/etc/passwd").Validate(); return Task.CompletedTask; }, "absoluto");
    await Throws(() => { M("https://x.com/", "a.exe").Validate(); return Task.CompletedTask; }, "executable");
    await Throws(() => { M("http://evil.com/", "game.exe").Validate(); return Task.CompletedTask; }, "HTTPS");
    M("https://x.com/", "game.exe").Validate();
});

await Test("cancelamento mantém o .part para retomar", async () =>
{
    var big = new Dictionary<string, byte[]> { ["game.exe"] = Rand(8 * 1024 * 1024) };
    var (srv, port, _) = Serve(big);
    using var dl = new Downloader();
    var dir = Tmp(); var m = Make(port, big);
    using var cts = new CancellationTokenSource();
    var prog = new Progress<Progress>(p => { if (p.Phase == Phase.Downloading && p.Done > 0) cts.Cancel(); });
    await Throws(() => dl.InstallAsync(m, dir, prog, cts.Token), "cancel");
    Assert(Downloader.CheckStatus(m, dir) == InstallStatus.NotInstalled);
    await dl.InstallAsync(m, dir);
    Assert(Downloader.CheckStatus(m, dir) == InstallStatus.Ready);
    srv.Stop();
});

await Test("ping, nome de jogador e argumentos online", async () =>
{
    var (srv, port, _) = Serve(new());
    Assert((await GameLauncher.PingAsync("127.0.0.1", port)).Online, "deveria estar online");
    srv.Stop();
    await Task.Delay(200);
    Assert(!(await GameLauncher.PingAsync("127.0.0.1", port, 500)).Online, "deveria estar offline");
    var a = GameLauncher.BuildArgs(new[] { "-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}" }, "h", 1, "Ana", "/jogo");
    Assert(string.Join(' ', a) == "-online -connect h:1 -name Ana -gamepath /jogo");
    Assert(GameLauncher.SanitizePlayer("ab") == null);
    Assert(GameLauncher.SanitizePlayer("Jo$ão;rm") == "Joãorm");
});

await Test("Launch abre o exe com os argumentos do modo online", async () =>
{
    if (OperatingSystem.IsWindows()) return;
    var dir = Tmp(); var outFile = Path.Combine(dir, "args.txt");
    var exe = Path.Combine(dir, "game.exe");
    File.WriteAllText(exe, $"#!/bin/sh\necho \"$@\" > \"{outFile}\"\n");
    File.SetUnixFileMode(exe, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
    var m = new Manifest { Executable = "game.exe" };
    GameLauncher.Launch(dir, m, new ServerInfo { Host = "10.0.0.5", Port = 30120 },
        new[] { "-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}" }, "Brau", "/jogo/gta");
    for (int i = 0; i < 30 && !File.Exists(outFile); i++) await Task.Delay(100);
    Assert(File.ReadAllText(outFile).Trim() == "-online -connect 10.0.0.5:30120 -name Brau -gamepath /jogo/gta", File.ReadAllText(outFile));
});

// ---------- jogo original (GTA VI) ----------
GameCheckManifest MakeGc(string dir, Dictionary<string, byte[]> files, bool hashExe = true) => new()
{
    GameVersion = "1.0", Executable = "game.exe",
    Files = files.Select(kv => new GameCheckFile
    { Path = kv.Key, Size = kv.Value.Length, Sha256 = hashExe && kv.Key.EndsWith(".exe") ? Sha(kv.Value) : null }).ToList(),
};
string MakeGameDir(Dictionary<string, byte[]> files)
{
    var d = Tmp();
    foreach (var kv in files)
    {
        var f = Path.Combine(d, kv.Key.Replace('/', Path.DirectorySeparatorChar));
        Directory.CreateDirectory(Path.GetDirectoryName(f)!);
        File.WriteAllBytes(f, kv.Value);
    }
    return d;
}
var gameFiles = new Dictionary<string, byte[]>
{ ["game.exe"] = Rand(100_000), ["x64/data.rpf"] = Rand(250_000), ["x64/audio/a.rpf"] = Rand(50_000) };

await Test("verifica o jogo original: íntegro, ausente, tamanho e hash alterados", async () =>
{
    var dir = MakeGameDir(gameFiles);
    var gc = MakeGc(dir, gameFiles);
    gc.Validate();
    Assert((await GameVerifier.VerifyAsync(dir, gc, deep: true)).Ok, "deveria estar íntegro");
    File.Delete(Path.Combine(dir, "x64", "audio", "a.rpf"));
    var r1 = await GameVerifier.VerifyAsync(dir, gc, deep: false);
    Assert(r1.Missing.Count == 1 && !r1.Ok, "deveria acusar arquivo ausente");
    File.WriteAllBytes(Path.Combine(dir, "x64", "audio", "a.rpf"), Rand(10));
    Assert((await GameVerifier.VerifyAsync(dir, gc, deep: false)).SizeMismatch.Count == 1, "tamanho");
    File.WriteAllBytes(Path.Combine(dir, "x64", "audio", "a.rpf"), gameFiles["x64/audio/a.rpf"]);
    var tampered = Rand(100_000); // mesmo tamanho, conteúdo diferente
    File.WriteAllBytes(Path.Combine(dir, "game.exe"), tampered);
    Assert((await GameVerifier.VerifyAsync(dir, gc, deep: false)).Ok, "quick não confere hash");
    var r2 = await GameVerifier.VerifyAsync(dir, gc, deep: true);
    Assert(r2.HashMismatch.Count == 1 && r2.HashMismatch[0] == "game.exe", "deep deveria pegar o exe alterado");
});

await Test("localiza o jogo: pasta salva, searchPaths e rejeita pasta errada", async () =>
{
    var dir = MakeGameDir(gameFiles);
    var empty = Tmp();
    var cfg = new GameConfig { SearchPaths = { empty, dir } };
    Assert(GameLocator.Find(cfg, "game.exe", null) == Path.GetFullPath(dir), "searchPaths");
    Assert(GameLocator.Find(new GameConfig(), "game.exe", dir) == Path.GetFullPath(dir), "pasta salva");
    Assert(GameLocator.Find(new GameConfig(), "game.exe", empty) == null, "pasta sem exe");
    Assert(!GameLocator.IsGameDir(dir, "../x.exe"), "traversal no executável");
    await Task.CompletedTask;
});

await Test("gamecheck inválido e lista de servidores", async () =>
{
    await Throws(() => { GameCheckManifest.Parse("{\"executable\":\"g.exe\",\"files\":[{\"path\":\"../x\",\"size\":1}]}"); return Task.CompletedTask; }, "fora");
    await Throws(() => { GameCheckManifest.Parse("{\"executable\":\"g.exe\",\"files\":[{\"path\":\"a\",\"size\":1}]}"); return Task.CompletedTask; }, "executable");
    var l = ServerInfo.ParseList("[{\"name\":\"A\",\"host\":\"h\",\"port\":1234}]");
    Assert(l.Count == 1 && l[0].Display == "A" && l[0].Key == "h:1234");
    await Throws(() => { ServerInfo.ParseList("[{\"host\":\"\",\"port\":1}]"); return Task.CompletedTask; }, "inválido");
});

await Test("config: salva e recarrega game.path", async () =>
{
    var f = Path.Combine(Tmp(), "launcher.config.json");
    var c = LauncherConfig.Load(f); // cria o padrão
    Assert(File.Exists(f) && c.Game.Path == "", "config padrão");
    c.Game.Path = "D:\\Jogos\\GTA VI";
    Assert(c.Save(f), "salvar");
    Assert(LauncherConfig.Load(f).Game.Path == "D:\\Jogos\\GTA VI", "recarregar");
    await Task.CompletedTask;
});

await Test("info.json do servidor atualiza jogadores, tags e nome", async () =>
{
    var s = new ServerInfo { Host = "h", Port = 1 };
    s.ApplyLive("{\"name\":\"Leonida RP\",\"description\":\"Servidor BR\",\"players\":12,\"maxPlayers\":64,\"tags\":[\"rp\",\"pt-br\"],\"version\":\"1.2\"}");
    Assert(s.Display == "Leonida RP" && s.Players == 12 && s.MaxPlayers == 64 && s.Tags.Count == 2 && s.Version == "1.2");
    s.ApplyLive("lixo"); // inválido: ignora
    Assert(s.Players == 12);
    var (srv, port, _) = Serve(new() { ["info.json"] = Encoding.UTF8.GetBytes("{\"players\":3,\"maxPlayers\":10}") });
    using var dl = new Downloader();
    var t = new ServerInfo { Host = "127.0.0.1", Port = port, InfoUrl = $"http://127.0.0.1:{port}/info.json" };
    Assert(await dl.RefreshServerInfoAsync(t) && t.Players == 3 && t.MaxPlayers == 10);
    srv.Stop();
    await Throws(() => { ServerInfo.ParseList("[{\"host\":\"h\",\"port\":1,\"infoUrl\":\"http://evil.com/x\"}]"); return Task.CompletedTask; }, "HTTPS");
});

Console.WriteLine($"\n{passed} passaram, {failed} falharam");
return failed == 0 ? 0 : 1;
