using System.Runtime.Versioning;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.Win32;

namespace Leonida.Core;

// ---------- configuração e lista base de arquivos do jogo original ----------

public sealed class RegistryRef
{
    public string Hive { get; set; } = "HKLM"; // HKLM ou HKCU
    public string Key { get; set; } = "";
    public string Value { get; set; } = "";
}

public sealed class GameConfig
{
    public string Name { get; set; } = "Grand Theft Auto VI";
    // Pasta onde o jogo está instalado. Preenchida na primeira configuração; pode ser editada à mão.
    public string Path { get; set; } = "";
    // URL do gamecheck.json: lista de arquivos (tamanho e, opcionalmente, sha256) de uma instalação íntegra.
    public string CheckUrl { get; set; } = "";
    // Nome da pasta do jogo dentro de steamapps/common (vazio = não procurar na Steam).
    public string SteamFolderName { get; set; } = "";
    // Nome do jogo como aparece no Epic Games Launcher (vazio = não procurar na Epic).
    public string EpicDisplayName { get; set; } = "";
    public List<string> SearchPaths { get; set; } = new();
    public List<RegistryRef> RegistryKeys { get; set; } = new();
}

public sealed class GameCheckFile
{
    public string Path { get; set; } = "";
    public long Size { get; set; }
    public string? Sha256 { get; set; } // opcional: sem hash = só confere existência e tamanho
}

public sealed class GameCheckManifest
{
    public string GameVersion { get; set; } = "";
    public string Executable { get; set; } = "";
    public List<GameCheckFile> Files { get; set; } = new();

    static readonly JsonSerializerOptions Json = new() { PropertyNameCaseInsensitive = true };
    static readonly Regex Hex64 = new("^[a-fA-F0-9]{64}$", RegexOptions.Compiled);

    public static GameCheckManifest Parse(string json)
    {
        GameCheckManifest? m;
        try { m = JsonSerializer.Deserialize<GameCheckManifest>(json, Json); }
        catch (JsonException) { throw new LauncherException("gamecheck.json não é um JSON válido"); }
        if (m == null) throw new LauncherException("gamecheck.json inválido");
        m.Validate();
        return m;
    }

    public void Validate()
    {
        if (string.IsNullOrWhiteSpace(Executable)) throw new LauncherException("gamecheck sem \"executable\"");
        if (Files.Count == 0) throw new LauncherException("gamecheck sem \"files\"");
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var f in Files)
        {
            PathSafe.Join("/__root__", f.Path);
            if (f.Size < 0) throw new LauncherException($"Tamanho inválido no gamecheck: {f.Path}");
            if (f.Sha256 != null && !Hex64.IsMatch(f.Sha256)) throw new LauncherException($"sha256 inválido no gamecheck: {f.Path}");
            if (!seen.Add(f.Path)) throw new LauncherException($"Arquivo duplicado no gamecheck: {f.Path}");
        }
        if (!seen.Contains(Executable)) throw new LauncherException("O \"executable\" precisa estar em \"files\"");
    }
}

// ---------- verificação ----------

public readonly record struct VerifyProgress(string File, int Index, int Count, long Done, long Total);

public sealed class VerifyResult
{
    public List<string> Missing { get; } = new();
    public List<string> SizeMismatch { get; } = new();
    public List<string> HashMismatch { get; } = new();
    public int Checked { get; set; }
    public bool Ok => Missing.Count == 0 && SizeMismatch.Count == 0 && HashMismatch.Count == 0;
    public int ProblemCount => Missing.Count + SizeMismatch.Count + HashMismatch.Count;

    public IEnumerable<string> Problems =>
        Missing.Select(f => $"ausente: {f}")
            .Concat(SizeMismatch.Select(f => $"tamanho diferente: {f}"))
            .Concat(HashMismatch.Select(f => $"alterado: {f}"));
}

public static class GameVerifier
{
    // deep=false: existência + tamanho (rápido). deep=true: também confere o sha256 dos arquivos que o têm.
    public static async Task<VerifyResult> VerifyAsync(string gameDir, GameCheckManifest m, bool deep,
        IProgress<VerifyProgress>? progress = null, CancellationToken ct = default)
    {
        var res = new VerifyResult();
        long total = deep ? m.Files.Where(f => f.Sha256 != null).Sum(f => f.Size) : 0;
        long done = 0;
        for (int i = 0; i < m.Files.Count; i++)
        {
            ct.ThrowIfCancellationRequested();
            var f = m.Files[i];
            var full = PathSafe.Join(gameDir, f.Path);
            progress?.Report(new VerifyProgress(f.Path, i + 1, m.Files.Count, done, total));
            res.Checked++;
            var fi = new FileInfo(full);
            if (!fi.Exists) { res.Missing.Add(f.Path); continue; }
            if (fi.Length != f.Size) { res.SizeMismatch.Add(f.Path); continue; }
            if (deep && f.Sha256 != null)
            {
                var got = await HashFileAsync(full, n =>
                {
                    done += n;
                    progress?.Report(new VerifyProgress(f.Path, i + 1, m.Files.Count, done, total));
                }, ct);
                if (!string.Equals(got, f.Sha256, StringComparison.OrdinalIgnoreCase)) res.HashMismatch.Add(f.Path);
            }
        }
        return res;
    }

    static async Task<string> HashFileAsync(string file, Action<long> onBytes, CancellationToken ct)
    {
        using var h = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        await using var fs = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, 1 << 20, true);
        var buf = new byte[1 << 20];
        int n;
        long sinceReport = 0;
        while ((n = await fs.ReadAsync(buf, ct)) > 0)
        {
            h.AppendData(buf, 0, n);
            sinceReport += n;
            if (sinceReport >= 16 << 20) { onBytes(sinceReport); sinceReport = 0; }
        }
        if (sinceReport > 0) onBytes(sinceReport);
        return Convert.ToHexString(h.GetHashAndReset()).ToLowerInvariant();
    }
}

// ---------- localização do jogo instalado ----------

public static class GameLocator
{
    public static bool IsGameDir(string? dir, string executable)
    {
        try
        {
            return !string.IsNullOrWhiteSpace(dir) && Directory.Exists(dir) &&
                   File.Exists(PathSafe.Join(dir, executable));
        }
        catch (LauncherException) { return false; }
    }

    // Ordem: pasta escolhida pelo usuário → Steam → Epic → registro → pastas da config.
    public static string? Find(GameConfig cfg, string executable, string? savedPath)
    {
        foreach (var c in Candidates(cfg, savedPath))
        {
            try { if (IsGameDir(c, executable)) return Path.GetFullPath(c); } catch { /* candidato inválido */ }
        }
        return null;
    }

    public static IEnumerable<string> Candidates(GameConfig cfg, string? savedPath)
    {
        if (!string.IsNullOrWhiteSpace(savedPath)) yield return savedPath!;
        foreach (var p in cfg.SearchPaths) if (!string.IsNullOrWhiteSpace(p)) yield return Environment.ExpandEnvironmentVariables(p);
        if (!OperatingSystem.IsWindows()) yield break;
        foreach (var p in FromSteam(cfg)) yield return p;
        foreach (var p in FromEpic(cfg)) yield return p;
        foreach (var p in FromRegistry(cfg)) yield return p;
    }

    [SupportedOSPlatform("windows")]
    static string? RegString(string hive, string key, string value)
    {
        try
        {
            var root = hive.Equals("HKCU", StringComparison.OrdinalIgnoreCase) ? Registry.CurrentUser : Registry.LocalMachine;
            using var k = root.OpenSubKey(key);
            return k?.GetValue(value) as string;
        }
        catch { return null; }
    }

    [SupportedOSPlatform("windows")]
    static List<string> FromRegistry(GameConfig cfg)
    {
        var list = new List<string>();
        foreach (var r in cfg.RegistryKeys)
        {
            var v = RegString(r.Hive, r.Key, r.Value);
            if (!string.IsNullOrWhiteSpace(v)) list.Add(v!);
        }
        return list;
    }

    [SupportedOSPlatform("windows")]
    static List<string> FromSteam(GameConfig cfg)
    {
        var list = new List<string>();
        if (string.IsNullOrWhiteSpace(cfg.SteamFolderName)) return list;
        var steam = RegString("HKCU", @"Software\Valve\Steam", "SteamPath");
        if (string.IsNullOrWhiteSpace(steam)) return list;
        var libs = new List<string> { steam! };
        try
        {
            var vdf = Path.Combine(steam!, "steamapps", "libraryfolders.vdf");
            if (File.Exists(vdf))
                foreach (Match m in Regex.Matches(File.ReadAllText(vdf), "\"path\"\\s+\"(.+?)\""))
                    libs.Add(m.Groups[1].Value.Replace("\\\\", "\\"));
        }
        catch { /* sem libraryfolders */ }
        foreach (var l in libs) list.Add(Path.Combine(l, "steamapps", "common", cfg.SteamFolderName));
        return list;
    }

    static List<string> FromEpic(GameConfig cfg)
    {
        var list = new List<string>();
        if (string.IsNullOrWhiteSpace(cfg.EpicDisplayName)) return list;
        try
        {
            var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData),
                "Epic", "EpicGamesLauncher", "Data", "Manifests");
            if (!Directory.Exists(dir)) return list;
            foreach (var f in Directory.EnumerateFiles(dir, "*.item"))
            {
                using var doc = JsonDocument.Parse(File.ReadAllText(f));
                var root = doc.RootElement;
                if (root.TryGetProperty("DisplayName", out var dn) &&
                    string.Equals(dn.GetString(), cfg.EpicDisplayName, StringComparison.OrdinalIgnoreCase) &&
                    root.TryGetProperty("InstallLocation", out var il) && il.GetString() is { } loc)
                    list.Add(loc);
            }
        }
        catch { /* sem Epic */ }
        return list;
    }
}
