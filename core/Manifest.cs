using System.Text.Json;
using System.Text.RegularExpressions;

namespace Leonida.Core;

public sealed class ManifestFile
{
    public string Path { get; set; } = "";
    public long Size { get; set; }
    public string Sha256 { get; set; } = "";
}

public sealed class Manifest
{
    public string Version { get; set; } = "";
    public string Executable { get; set; } = "";
    public string BaseUrl { get; set; } = "";
    public List<ManifestFile> Files { get; set; } = new();

    public long TotalBytes => Files.Sum(f => f.Size);

    static readonly JsonSerializerOptions Json = new() { PropertyNameCaseInsensitive = true };
    static readonly Regex Hex64 = new("^[a-fA-F0-9]{64}$", RegexOptions.Compiled);

    public static Manifest Parse(string json)
    {
        Manifest? m;
        try { m = JsonSerializer.Deserialize<Manifest>(json, Json); }
        catch (JsonException) { throw new LauncherException("Manifest não é um JSON válido"); }
        if (m == null) throw new LauncherException("Manifest inválido");
        m.Validate();
        return m;
    }

    public void Validate()
    {
        if (string.IsNullOrWhiteSpace(Version)) throw new LauncherException("Manifest sem \"version\"");
        if (string.IsNullOrWhiteSpace(Executable)) throw new LauncherException("Manifest sem \"executable\"");
        UrlGuard.Check(BaseUrl);
        if (Files.Count == 0) throw new LauncherException("Manifest sem \"files\"");
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var f in Files)
        {
            if (string.IsNullOrWhiteSpace(f.Path)) throw new LauncherException("Arquivo sem \"path\" no manifest");
            if (f.Size < 0) throw new LauncherException($"Tamanho inválido: {f.Path}");
            if (!Hex64.IsMatch(f.Sha256)) throw new LauncherException($"sha256 inválido: {f.Path}");
            PathSafe.Join("/__root__", f.Path); // só valida a forma (sem .., sem caminho absoluto)
            if (!seen.Add(f.Path)) throw new LauncherException($"Arquivo duplicado no manifest: {f.Path}");
        }
        if (!seen.Contains(Executable))
            throw new LauncherException("O \"executable\" precisa estar na lista de \"files\"");
    }

    public string FileUrl(string rel)
    {
        var b = BaseUrl.EndsWith('/') ? BaseUrl : BaseUrl + "/";
        var escaped = string.Join("/", rel.Split('/').Select(Uri.EscapeDataString));
        return new Uri(new Uri(b), escaped).ToString();
    }
}

public sealed class LauncherException : Exception
{
    public LauncherException(string message) : base(message) { }
}

public static class UrlGuard
{
    // Somente HTTPS (HTTP apenas em localhost, para testes).
    public static Uri Check(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var u))
            throw new LauncherException("URL inválida");
        if (u.Scheme == Uri.UriSchemeHttps) return u;
        if (u.Scheme == Uri.UriSchemeHttp && (u.IsLoopback || u.Host == "localhost")) return u;
        throw new LauncherException("Somente HTTPS é permitido (HTTP apenas em localhost para testes)");
    }
}

public static class PathSafe
{
    public static string Join(string root, string rel)
    {
        if (string.IsNullOrEmpty(rel) || rel.Contains('\0'))
            throw new LauncherException("Caminho inválido no manifest");
        if (System.IO.Path.IsPathRooted(rel) || rel.StartsWith('/') || rel.StartsWith('\\'))
            throw new LauncherException($"Caminho absoluto no manifest: {rel}");
        var baseFull = System.IO.Path.GetFullPath(root);
        var full = System.IO.Path.GetFullPath(System.IO.Path.Combine(baseFull, rel));
        var sep = System.IO.Path.DirectorySeparatorChar;
        var prefix = baseFull.EndsWith(sep) ? baseFull : baseFull + sep;
        if (full != baseFull && !full.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
            throw new LauncherException($"Caminho fora da pasta de instalação: {rel}");
        return full;
    }
}
