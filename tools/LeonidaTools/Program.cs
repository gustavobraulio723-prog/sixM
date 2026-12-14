using System.Security.Cryptography;
using System.Text.Json;

// Ferramentas do operador:
//   leonida-tools manifest  <pasta-do-cliente> <baseUrl> <versao> <executavel>  > manifest.json
//   leonida-tools gamecheck <pasta-do-jogo-original> <versaoDoJogo> <executavel> [--hash exe,dll] [--max-hash-mb 512] > gamecheck.json
// O gamecheck deve ser gerado a partir de uma instalação ORIGINAL e íntegra do jogo (a sua própria cópia).

var opts = new JsonSerializerOptions { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
    DefaultIgnoreCondition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull };

if (args.Length < 1) return Usage();
switch (args[0])
{
    case "manifest" when args.Length >= 5: return Manifest(args[1], args[2], args[3], args[4]);
    case "gamecheck" when args.Length >= 4: return GameCheck(args);
    default: return Usage();
}

int Usage()
{
    Console.Error.WriteLine("Uso:\n  leonida-tools manifest  <pasta-cliente> <baseUrl> <versao> <executavel> > manifest.json\n" +
        "  leonida-tools gamecheck <pasta-jogo> <versaoDoJogo> <executavel> [--hash exe,dll] [--max-hash-mb 512] > gamecheck.json");
    return 1;
}

IEnumerable<string> Walk(string root)
{
    foreach (var f in Directory.EnumerateFiles(root, "*", SearchOption.AllDirectories))
        yield return Path.GetRelativePath(root, f).Replace('\\', '/');
}

string Hash(string file)
{
    using var fs = File.OpenRead(file);
    return Convert.ToHexString(SHA256.HashData(fs)).ToLowerInvariant();
}

int Manifest(string dir, string baseUrl, string version, string exe)
{
    var root = Path.GetFullPath(dir);
    var files = Walk(root).OrderBy(p => p, StringComparer.Ordinal).Select(p =>
    {
        var full = Path.Combine(root, p);
        return new { path = p, size = new FileInfo(full).Length, sha256 = Hash(full) };
    }).ToList();
    if (!files.Any(f => f.path == exe)) { Console.Error.WriteLine($"Executável \"{exe}\" não encontrado em {root}"); return 1; }
    Console.Out.WriteLine(JsonSerializer.Serialize(new { version, executable = exe, baseUrl, files }, opts));
    return 0;
}

int GameCheck(string[] a)
{
    var root = Path.GetFullPath(a[1]);
    var version = a[2];
    var exe = a[3];
    var exts = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { ".exe", ".dll" };
    long maxHash = 512L * 1024 * 1024;
    for (int i = 4; i < a.Length - 1; i++)
    {
        if (a[i] == "--hash") exts = a[i + 1].Split(',', StringSplitOptions.RemoveEmptyEntries)
            .Select(e => e.StartsWith('.') ? e : "." + e).ToHashSet(StringComparer.OrdinalIgnoreCase);
        if (a[i] == "--max-hash-mb") maxHash = long.Parse(a[i + 1]) * 1024 * 1024;
    }
    var files = Walk(root).OrderBy(p => p, StringComparer.Ordinal).Select(p =>
    {
        var full = Path.Combine(root, p);
        var size = new FileInfo(full).Length;
        bool hash = exts.Contains(Path.GetExtension(p)) && size <= maxHash;
        return new { path = p, size, sha256 = hash ? Hash(full) : null };
    }).ToList();
    if (!files.Any(f => f.path == exe)) { Console.Error.WriteLine($"Executável \"{exe}\" não encontrado em {root}"); return 1; }
    Console.Error.WriteLine($"{files.Count} arquivos, {files.Count(f => f.sha256 != null)} com hash.");
    Console.Out.WriteLine(JsonSerializer.Serialize(new { gameVersion = version, executable = exe, files }, opts));
    return 0;
}
