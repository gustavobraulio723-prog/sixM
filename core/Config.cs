using System.Text.Json;

namespace Leonida.Core;

// launcher.config.json fica ao lado do .exe e pode ser editado sem recompilar.
public sealed class LauncherConfig
{
    public string Name { get; set; } = "Leonida VI Online";
    public string ManifestUrl { get; set; } = "https://SEU-DOMINIO.com/leonida/manifest.json";
    // Lista fixa de servidores; se "serverListUrl" estiver preenchida, a lista é buscada de lá (HTTPS).
    public string ServerListUrl { get; set; } = "";
    public List<ServerInfo> Servers { get; set; } = new() { new ServerInfo { Name = "Leonida Online #1", Host = "127.0.0.1", Port = 30120 } };
    public GameConfig Game { get; set; } = new();
    public List<string> LaunchArgs { get; set; } = new()
        { "-online", "-connect", "{host}:{port}", "-name", "{player}", "-gamepath", "{gamepath}" };

    static readonly JsonSerializerOptions Opts = new()
    {
        PropertyNameCaseInsensitive = true,
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = true,
    };

    public bool Save(string path)
    {
        try { File.WriteAllText(path, JsonSerializer.Serialize(this, Opts)); return true; }
        catch { return false; } // pasta somente leitura (ex.: Program Files)
    }

    public static LauncherConfig Load(string path)
    {
        try
        {
            if (File.Exists(path))
                return JsonSerializer.Deserialize<LauncherConfig>(File.ReadAllText(path), Opts) ?? new();
        }
        catch { /* config inválida: cai nos padrões */ }
        var def = new LauncherConfig();
        try { File.WriteAllText(path, JsonSerializer.Serialize(def, Opts)); } catch { /* pasta somente leitura */ }
        return def;
    }
}

public sealed class UserSettings
{
    public string InstallDir { get; set; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Games", "Leonida VI Online");
    public string Player { get; set; } = "";
    public string GamePath { get; set; } = "";   // pasta do GTA VI escolhida/detectada
    public string LastServer { get; set; } = ""; // "host:porta"
    public List<string> Favorites { get; set; } = new(); // chaves "host:porta"
    public bool CloseOnPlay { get; set; }

    static string FilePath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "LeonidaVIOnline", "settings.json");

    public static UserSettings Load()
    {
        try
        {
            return JsonSerializer.Deserialize<UserSettings>(File.ReadAllText(FilePath),
                new JsonSerializerOptions { PropertyNameCaseInsensitive = true }) ?? new();
        }
        catch { return new(); }
    }

    public void Save()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(FilePath)!);
            File.WriteAllText(FilePath, JsonSerializer.Serialize(this, new JsonSerializerOptions { WriteIndented = true }));
        }
        catch { /* sem permissão: ignora */ }
    }
}
