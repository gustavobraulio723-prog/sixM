using System.Diagnostics;
using System.Net.Sockets;
using System.Text.RegularExpressions;

namespace Leonida.Core;

public sealed class ServerInfo
{
    public string Name { get; set; } = "";
    public string Host { get; set; } = "127.0.0.1";
    public int Port { get; set; } = 30120;
    public string Key => $"{Host}:{Port}";
    public string Display => string.IsNullOrWhiteSpace(Name) ? Key : Name;

    public static List<ServerInfo> ParseList(string json)
    {
        List<ServerInfo>? list;
        try
        {
            list = System.Text.Json.JsonSerializer.Deserialize<List<ServerInfo>>(json,
                new System.Text.Json.JsonSerializerOptions { PropertyNameCaseInsensitive = true });
        }
        catch (System.Text.Json.JsonException) { throw new LauncherException("Lista de servidores não é um JSON válido"); }
        if (list == null || list.Count == 0) throw new LauncherException("Lista de servidores vazia");
        foreach (var s in list)
            if (string.IsNullOrWhiteSpace(s.Host) || s.Port is < 1 or > 65535)
                throw new LauncherException($"Servidor inválido na lista: {s.Display}");
        return list;
    }
}

public readonly record struct PingResult(bool Online, long? Ms);

public static class GameLauncher
{
    static readonly Regex Bad = new(@"[^\p{L}\p{N}_\- ]", RegexOptions.Compiled);

    public static string? SanitizePlayer(string? name)
    {
        var clean = Bad.Replace(name ?? "", "").Trim();
        if (clean.Length > 20) clean = clean[..20].Trim();
        return clean.Length >= 3 ? clean : null;
    }

    public static string[] BuildArgs(IEnumerable<string> template, string host, int port, string player, string gamePath = "") =>
        template.Select(a => a.Replace("{host}", host).Replace("{port}", port.ToString())
                              .Replace("{player}", player).Replace("{gamepath}", gamePath))
                .ToArray();

    // Abre o .exe do jogo já apontando para o servidor online.
    public static Process Launch(string installDir, Manifest manifest, ServerInfo server,
        IEnumerable<string> launchArgs, string? player, string gamePath = "")
    {
        var name = SanitizePlayer(player)
            ?? throw new LauncherException("Nome de jogador inválido (3 a 20 letras, números, espaço, - ou _)");
        var exe = PathSafe.Join(installDir, manifest.Executable);
        if (!File.Exists(exe)) throw new LauncherException("Executável do jogo não encontrado. Use \"Reparar\".");

        var psi = new ProcessStartInfo(exe)
        {
            WorkingDirectory = installDir,
            UseShellExecute = false, // sem shell: argumentos não são interpretados
        };
        foreach (var a in BuildArgs(launchArgs, server.Host, server.Port, name, gamePath)) psi.ArgumentList.Add(a);
        try
        {
            return Process.Start(psi) ?? throw new LauncherException("O jogo não iniciou");
        }
        catch (Exception e) when (e is not LauncherException)
        {
            throw new LauncherException($"Não foi possível abrir o jogo: {e.Message}");
        }
    }

    // Testa se o servidor responde (TCP) e mede o ping.
    public static async Task<PingResult> PingAsync(string host, int port, int timeoutMs = 3000)
    {
        var sw = Stopwatch.StartNew();
        try
        {
            using var cts = new CancellationTokenSource(timeoutMs);
            using var tcp = new TcpClient();
            await tcp.ConnectAsync(host, port, cts.Token);
            return new PingResult(true, sw.ElapsedMilliseconds);
        }
        catch { return new PingResult(false, null); }
    }
}
