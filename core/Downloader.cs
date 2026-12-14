using System.Diagnostics;
using System.Net;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text.Json;

namespace Leonida.Core;

public enum InstallStatus { NotInstalled, Update, Repair, Ready }
public enum Phase { Verifying, Downloading, Done }

public readonly record struct Progress(
    Phase Phase, string File, int FileIndex, int FileCount, long Done, long Total, double Speed);

public sealed class InstallResult
{
    public int Downloaded { get; init; }
    public long Bytes { get; init; }
}

public sealed class Downloader : IDisposable
{
    public const string StateFile = ".leonida-state.json";
    readonly HttpClient _http;

    public Downloader(HttpMessageHandler? handler = null)
    {
        _http = handler != null ? new HttpClient(handler) : new HttpClient();
        _http.Timeout = Timeout.InfiniteTimeSpan;
        _http.DefaultRequestHeaders.UserAgent.ParseAdd("LeonidaVI-Launcher/0.1");
    }

    public void Dispose() => _http.Dispose();

    // ---------- manifest ----------

    public async Task<string> GetTextAsync(string url, CancellationToken ct = default, int timeoutSeconds = 20)
    {
        UrlGuard.Check(url);
        using var cts = CancellationTokenSource.CreateLinkedTokenSource(ct);
        cts.CancelAfter(TimeSpan.FromSeconds(timeoutSeconds));
        try
        {
            using var res = await _http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, cts.Token);
            if (!res.IsSuccessStatusCode)
                throw new LauncherException($"Falha ao buscar {Path.GetFileName(new Uri(url).AbsolutePath)} (HTTP {(int)res.StatusCode})");
            if (res.Content.Headers.ContentLength > 20 * 1024 * 1024)
                throw new LauncherException("Arquivo de configuração grande demais");
            return await res.Content.ReadAsStringAsync(cts.Token);
        }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested)
        {
            throw new LauncherException("Tempo esgotado ao buscar dados do servidor de arquivos");
        }
        catch (HttpRequestException e)
        {
            throw new LauncherException($"Sem conexão com o servidor de arquivos: {e.Message}");
        }
    }

    public async Task<Manifest> FetchManifestAsync(string url, CancellationToken ct = default) =>
        Manifest.Parse(await GetTextAsync(url, ct));

    public async Task<GameCheckManifest> FetchGameCheckAsync(string url, CancellationToken ct = default) =>
        GameCheckManifest.Parse(await GetTextAsync(url, ct));

    // Busca o info.json de um servidor (nome, jogadores, tags...). Falhas são ignoradas por quem chama.
    public async Task<bool> RefreshServerInfoAsync(ServerInfo s, CancellationToken ct = default)
    {
        if (string.IsNullOrWhiteSpace(s.InfoUrl)) return false;
        s.ApplyLive(await GetTextAsync(s.InfoUrl, ct, 4));
        return true;
    }

    public async Task<List<ServerInfo>> FetchServersAsync(string url, CancellationToken ct = default)
    {
        var list = ServerInfo.ParseList(await GetTextAsync(url, ct));
        return list;
    }

    // ---------- estado local ----------

    public static InstalledState? ReadState(string installDir)
    {
        try
        {
            return JsonSerializer.Deserialize<InstalledState>(
                File.ReadAllText(Path.Combine(installDir, StateFile)),
                new JsonSerializerOptions { PropertyNameCaseInsensitive = true });
        }
        catch { return null; }
    }

    static void WriteState(string installDir, InstalledState s)
    {
        Directory.CreateDirectory(installDir);
        File.WriteAllText(Path.Combine(installDir, StateFile),
            JsonSerializer.Serialize(s, new JsonSerializerOptions { WriteIndented = true }));
    }

    static long SizeOf(string file)
    {
        try { var fi = new FileInfo(file); return fi.Exists ? fi.Length : -1; }
        catch { return -1; }
    }

    // Checagem rápida (só tamanhos).
    public static InstallStatus CheckStatus(Manifest m, string installDir)
    {
        var st = ReadState(installDir);
        if (st == null) return InstallStatus.NotInstalled;
        if (st.Version != m.Version) return InstallStatus.Update;
        foreach (var f in m.Files)
            if (SizeOf(PathSafe.Join(installDir, f.Path)) != f.Size) return InstallStatus.Repair;
        return InstallStatus.Ready;
    }

    // ---------- hash ----------

    public static async Task<string> Sha256Async(string file, CancellationToken ct)
    {
        await using var fs = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read, 1 << 20, true);
        var hash = await SHA256.HashDataAsync(fs, ct);
        return Convert.ToHexString(hash).ToLowerInvariant();
    }

    // ---------- instalação / atualização / reparo ----------

    public async Task<InstallResult> InstallAsync(
        Manifest m, string installDir, IProgress<Progress>? progress = null, CancellationToken ct = default)
    {
        m.Validate();
        Directory.CreateDirectory(installDir);

        // 1) verificação: descobre o que falta ou está corrompido
        var todo = new List<ManifestFile>();
        for (int i = 0; i < m.Files.Count; i++)
        {
            ct.ThrowIfCancellationRequested();
            var f = m.Files[i];
            var dest = PathSafe.Join(installDir, f.Path);
            progress?.Report(new Progress(Phase.Verifying, f.Path, i + 1, m.Files.Count, 0, 0, 0));
            bool ok = SizeOf(dest) == f.Size &&
                      string.Equals(await Sha256Async(dest, ct), f.Sha256, StringComparison.OrdinalIgnoreCase);
            if (!ok) todo.Add(f);
        }

        // 2) download
        long total = todo.Sum(f => f.Size);
        long done = 0;
        var clock = Stopwatch.StartNew();
        long lastEmit = -1000;

        for (int i = 0; i < todo.Count; i++)
        {
            var f = todo[i];
            var dest = PathSafe.Join(installDir, f.Path);
            var url = m.FileUrl(f.Path);
            int attempt = 0;
            while (true)
            {
                attempt++;
                long counted = 0;
                try
                {
                    await DownloadFileAsync(url, dest, f.Size, f.Sha256, (n, isResume) =>
                    {
                        done += n; counted += n;
                        var now = clock.ElapsedMilliseconds;
                        if (isResume || now - lastEmit >= 100)
                        {
                            lastEmit = now;
                            progress?.Report(new Progress(Phase.Downloading, f.Path, i + 1, todo.Count,
                                done, total, done / Math.Max(clock.Elapsed.TotalSeconds, 0.001)));
                        }
                    }, ct);
                    break;
                }
                catch (OperationCanceledException) { throw; }
                catch (Exception) when (attempt < 3)
                {
                    done -= counted; // o resume recontará
                    await Task.Delay(1000 * attempt, ct);
                }
            }
            progress?.Report(new Progress(Phase.Downloading, f.Path, i + 1, todo.Count, done, total,
                done / Math.Max(clock.Elapsed.TotalSeconds, 0.001)));
        }

        WriteState(installDir, new InstalledState { Version = m.Version, InstalledAt = DateTime.UtcNow });
        progress?.Report(new Progress(Phase.Done, "", todo.Count, todo.Count, total, total, 0));
        return new InstallResult { Downloaded = todo.Count, Bytes = total };
    }

    async Task DownloadFileAsync(string url, string dest, long size, string sha256,
        Action<long, bool> onBytes, CancellationToken ct)
    {
        UrlGuard.Check(url);
        var part = dest + ".part";
        Directory.CreateDirectory(Path.GetDirectoryName(dest)!);

        long have = Math.Max(SizeOf(part), 0);
        if (have > size) { File.Delete(part); have = 0; }

        if (have < size || size == 0)
        {
            using var req = new HttpRequestMessage(HttpMethod.Get, url);
            if (have > 0) req.Headers.Range = new RangeHeaderValue(have, null);
            using var res = await _http.SendAsync(req, HttpCompletionOption.ResponseHeadersRead, ct);

            if (res.StatusCode == HttpStatusCode.RequestedRangeNotSatisfiable)
            {
                File.Delete(part);
                throw new LauncherException("Servidor recusou o resume; tentando de novo do zero");
            }
            if (res.StatusCode != HttpStatusCode.OK && res.StatusCode != HttpStatusCode.PartialContent)
                throw new LauncherException($"HTTP {(int)res.StatusCode} ao baixar {Path.GetFileName(dest)}");

            var mode = FileMode.Append;
            if (res.StatusCode == HttpStatusCode.OK) { have = 0; mode = FileMode.Create; } // ignorou o Range
            if (have > 0) onBytes(have, true);

            await using var src = await res.Content.ReadAsStreamAsync(ct);
            await using var dst = new FileStream(part, mode, FileAccess.Write, FileShare.None, 1 << 20, true);
            var buf = new byte[1 << 17];
            int n;
            while ((n = await src.ReadAsync(buf, ct)) > 0)
            {
                await dst.WriteAsync(buf.AsMemory(0, n), ct);
                onBytes(n, false);
            }
        }

        long final = SizeOf(part);
        if (final != size)
            throw new LauncherException($"Tamanho incorreto em {Path.GetFileName(dest)} ({final} != {size})");
        var got = await Sha256Async(part, ct);
        if (!string.Equals(got, sha256, StringComparison.OrdinalIgnoreCase))
        {
            File.Delete(part);
            throw new LauncherException(
                $"Hash incorreto em {Path.GetFileName(dest)} (arquivo corrompido ou adulterado)");
        }
        File.Move(part, dest, overwrite: true);
    }
}

public sealed class InstalledState
{
    public string Version { get; set; } = "";
    public DateTime InstalledAt { get; set; }
}
