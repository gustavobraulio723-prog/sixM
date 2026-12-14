using System.Diagnostics;
using System.Drawing.Drawing2D;
using Leonida.Core;

namespace Leonida.Launcher;

sealed class ServerRow
{
    public ServerInfo Info { get; init; } = new();
    public bool? Online { get; set; }
    public long? Ms { get; set; }
}

sealed class MainForm : Form
{
    enum UiState { Loading, Error, GameMissing, GameInvalid, NotInstalled, Update, Repair, Ready, Busy }

    readonly LauncherConfig _cfg;
    readonly UserSettings _settings = UserSettings.Load();
    readonly Downloader _dl = new();
    Manifest? _manifest;
    GameCheckManifest? _gc;
    UiState _state = UiState.Loading;
    CancellationTokenSource? _cts;
    List<ServerInfo> _servers = new();

    // controles
    readonly Chip _gameChip = new() { Text = "GTA VI: verificando…" };
    readonly Chip _versionChip = new() { Text = "v—", ShowDot = false };
    readonly Label _status = new();
    readonly Label _gameLine = new();
    readonly GradientBar _bar = new();
    readonly Label _detail = new();
    readonly Label _speed = new();
    readonly GradientButton _main = new() { Primary = true };
    readonly GradientButton _cancel = new() { Primary = false, Text = "Cancelar" };
    readonly Label _error = new();
    readonly ListBox _list = new();
    readonly TextBox _player = new();
    readonly TextBox _gameDir = new();
    readonly TextBox _dir = new();
    readonly GradientButton _locate = new() { Primary = false, Text = "Localizar" };
    readonly GradientButton _verify = new() { Primary = false, Text = "Verificar" };
    readonly GradientButton _choose = new() { Primary = false, Text = "Alterar" };
    readonly GradientButton _open = new() { Primary = false, Text = "Abrir" };
    readonly LinkLabel _repair = new();
    readonly System.Windows.Forms.Timer _pingTimer = new() { Interval = 15000 };

    public MainForm()
    {
        _cfg = LauncherConfig.Load(Path.Combine(AppContext.BaseDirectory, "launcher.config.json"));

        Text = _cfg.Name;
        ClientSize = new Size(980, 640);
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Theme.Bg;
        DoubleBuffered = true;
        Font = new Font("Segoe UI", 10f);
        try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { /* sem ícone */ }

        BuildUi();
        Wire();

        Shown += async (_, _) =>
        {
            await LoadServersAsync();
            _pingTimer.Start();
            await RefreshAsync();
        };
        FormClosing += (_, _) =>
        {
            _cts?.Cancel();
            SaveSettings();
        };
    }

    // ---------- interface ----------

    void BuildUi()
    {
        void PlaceChips()
        {
            _versionChip.Left = 980 - 40 - _versionChip.Width;
            _gameChip.Left = _versionChip.Left - 10 - _gameChip.Width;
        }
        _versionChip.Top = _gameChip.Top = 30;
        _gameChip.Resize += (_, _) => PlaceChips();
        _versionChip.Resize += (_, _) => PlaceChips();
        _gameChip.Dot = Color.Gray;

        StyleLabel(_status, new Point(40, 100), new Size(540, 64), 18f, FontStyle.Bold, Theme.Text);
        _status.Text = "Verificando…";
        StyleLabel(_gameLine, new Point(40, 168), new Size(540, 24), 9.5f, FontStyle.Regular, Theme.Muted);
        _gameLine.AutoEllipsis = true;

        _bar.Location = new Point(40, 215);
        _bar.Size = new Size(540, 12);
        _bar.Visible = false;
        StyleLabel(_detail, new Point(40, 233), new Size(360, 22), 9f, FontStyle.Regular, Theme.Muted);
        _detail.AutoEllipsis = true;
        StyleLabel(_speed, new Point(400, 233), new Size(180, 22), 9f, FontStyle.Regular, Theme.Muted);
        _speed.TextAlign = ContentAlignment.TopRight;
        _detail.Visible = _speed.Visible = false;

        _main.Location = new Point(40, 275);
        _main.Size = new Size(320, 60);
        _main.Text = "Aguarde…";
        _main.Enabled = false;
        _cancel.Location = new Point(376, 283);
        _cancel.Size = new Size(120, 44);
        _cancel.Visible = false;

        StyleLabel(_error, new Point(40, 350), new Size(540, 92), 9.5f, FontStyle.Regular, Theme.Bad);
        _error.Visible = false;

        // lista de servidores
        var serverPanel = new RoundPanel { Location = new Point(610, 100), Size = new Size(330, 330) };
        var lServers = MiniLabel("Servidores online", new Point(18, 12));
        _list.Location = new Point(10, 40);
        _list.Size = new Size(310, 280);
        _list.BorderStyle = BorderStyle.None;
        _list.BackColor = Color.FromArgb(37, 25, 56);
        _list.DrawMode = DrawMode.OwnerDrawFixed;
        _list.ItemHeight = 52;
        _list.IntegralHeight = false;
        serverPanel.Controls.AddRange(new Control[] { lServers, _list });

        // configurações
        var panel = new RoundPanel { Location = new Point(40, 452), Size = new Size(900, 148) };
        var lPlayer = MiniLabel("Nome de jogador", new Point(20, 14));
        StyleInput(_player, new Point(20, 38), new Size(210, 30));
        _player.MaxLength = 20;
        _player.Text = _settings.Player;
        _player.PlaceholderText = "Seu nome no online";

        var lGame = MiniLabel("Pasta do GTA VI (jogo original)", new Point(250, 14));
        StyleInput(_gameDir, new Point(250, 38), new Size(440, 30));
        _gameDir.ReadOnly = true;
        _gameDir.Text = _settings.GamePath;
        _gameDir.PlaceholderText = "Não encontrado";
        _locate.Location = new Point(700, 36); _locate.Size = new Size(88, 34);
        _verify.Location = new Point(794, 36); _verify.Size = new Size(88, 34);

        var lDir = MiniLabel("Pasta do Leonida Online (cliente)", new Point(250, 78));
        StyleInput(_dir, new Point(250, 102), new Size(440, 30));
        _dir.ReadOnly = true;
        _dir.Text = _settings.InstallDir;
        _choose.Location = new Point(700, 100); _choose.Size = new Size(88, 34);
        _open.Location = new Point(794, 100); _open.Size = new Size(88, 34);

        _repair.Text = "Reparar arquivos do cliente";
        _repair.AutoSize = true;
        _repair.Location = new Point(20, 108);
        _repair.LinkColor = Theme.Muted;
        _repair.ActiveLinkColor = Theme.Text;
        _repair.VisitedLinkColor = Theme.Muted;
        _repair.BackColor = Color.Transparent;
        _repair.Visible = false;

        panel.Controls.AddRange(new Control[]
            { lPlayer, _player, lGame, _gameDir, _locate, _verify, lDir, _dir, _choose, _open, _repair });

        var footer = new Label
        {
            Text = "Projeto independente. Não afiliado a nenhuma empresa de jogos. Requer o jogo original instalado.",
            ForeColor = Color.FromArgb(150, Theme.Muted), BackColor = Color.Transparent,
            AutoSize = false, TextAlign = ContentAlignment.MiddleCenter,
            Location = new Point(0, 608), Size = new Size(980, 24), Font = new Font("Segoe UI", 8.5f),
        };

        Controls.AddRange(new Control[]
        {
            _versionChip, _gameChip, _status, _gameLine, _bar, _detail, _speed, _main, _cancel, _error,
            serverPanel, panel, footer,
        });
        _versionChip.Text = "v—";
        _gameChip.Text = "GTA VI: verificando…";
        PlaceChips();
    }

    static void StyleLabel(Label l, Point loc, Size size, float pt, FontStyle st, Color c)
    {
        l.Location = loc; l.Size = size; l.AutoSize = false;
        l.Font = new Font("Segoe UI", pt, st); l.ForeColor = c; l.BackColor = Color.Transparent;
    }

    static Label MiniLabel(string text, Point loc) => new()
    {
        Text = text, Location = loc, AutoSize = true, ForeColor = Theme.Muted,
        BackColor = Color.Transparent, Font = new Font("Segoe UI", 9f),
    };

    static void StyleInput(TextBox t, Point loc, Size size)
    {
        t.Location = loc; t.Size = size; t.BorderStyle = BorderStyle.FixedSingle;
        t.BackColor = Color.FromArgb(24, 13, 40); t.ForeColor = Theme.Text; t.Font = new Font("Segoe UI", 10f);
    }

    protected override void OnPaintBackground(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using (var br = new LinearGradientBrush(ClientRectangle, Color.FromArgb(18, 7, 31), Color.FromArgb(60, 22, 76), 90f))
            g.FillRectangle(br, ClientRectangle);

        var sun = new Rectangle(ClientSize.Width / 2 - 300, ClientSize.Height - 240, 600, 600);
        using (var br = new LinearGradientBrush(sun, Color.FromArgb(70, Theme.Orange), Color.FromArgb(70, Theme.Pink), 90f))
            g.FillEllipse(br, sun);

        using var f = new Font("Segoe UI", 26f, FontStyle.Bold);
        const TextFormatFlags fl = TextFormatFlags.NoPadding | TextFormatFlags.SingleLine;
        int x = 36, y = 22;
        foreach (var (word, color) in new[] { ("LEONIDA ", Theme.Text), ("VI", Theme.Pink), (" ONLINE", Theme.Text) })
        {
            var sz = TextRenderer.MeasureText(g, word, f, new Size(int.MaxValue, int.MaxValue), fl);
            TextRenderer.DrawText(g, word, f, new Point(x, y), color, fl);
            x += sz.Width;
        }
    }

    // ---------- eventos ----------

    void Wire()
    {
        _main.Click += async (_, _) =>
        {
            switch (_state)
            {
                case UiState.Ready: await PlayAsync(); break;
                case UiState.Error:
                case UiState.GameInvalid: await RefreshAsync(); break;
                case UiState.GameMissing: await LocateGameAsync(); break;
                case UiState.NotInstalled:
                case UiState.Update:
                case UiState.Repair: await RunInstallAsync(); break;
            }
        };
        _cancel.Click += (_, _) => _cts?.Cancel();
        _repair.LinkClicked += async (_, _) => { if (_state is UiState.Ready or UiState.Repair) await RunInstallAsync(); };
        _locate.Click += async (_, _) => await LocateGameAsync();
        _verify.Click += async (_, _) => { if (_state != UiState.Busy) await RefreshAsync(); };
        _open.Click += (_, _) =>
        {
            try
            {
                Directory.CreateDirectory(_settings.InstallDir);
                Process.Start(new ProcessStartInfo(_settings.InstallDir) { UseShellExecute = true });
            }
            catch (Exception e) { ShowError(e.Message); }
        };
        _choose.Click += async (_, _) =>
        {
            if (_state == UiState.Busy) return;
            using var dlg = new FolderBrowserDialog
            {
                Description = "Escolha a pasta do cliente Leonida Online",
                UseDescriptionForTitle = true,
                SelectedPath = _settings.InstallDir,
                ShowNewFolderButton = true,
            };
            if (dlg.ShowDialog(this) != DialogResult.OK) return;
            _settings.InstallDir = dlg.SelectedPath;
            _dir.Text = dlg.SelectedPath;
            SaveSettings();
            await RefreshAsync();
        };
        _player.Leave += (_, _) => SaveSettings();
        _pingTimer.Tick += async (_, _) => await PollServersAsync();

        _list.DrawItem += DrawServer;
        _list.SelectedIndexChanged += (_, _) =>
        {
            if (_list.SelectedItem is ServerRow r) { _settings.LastServer = r.Info.Key; SaveSettings(); }
        };
    }

    void SaveSettings()
    {
        _settings.Player = _player.Text.Trim();
        _settings.Save();
    }

    void ShowError(string? msg)
    {
        _error.Text = msg ?? "";
        _error.Visible = !string.IsNullOrEmpty(msg);
    }

    static string Bytes(double n) =>
        n >= 1073741824 ? $"{n / 1073741824:0.00} GB" :
        n >= 1048576 ? $"{n / 1048576:0.0} MB" :
        n >= 1024 ? $"{n / 1024:0} KB" : $"{n:0} B";

    void SetGameChip(bool? ok, string text)
    {
        _gameChip.Dot = ok == null ? Color.Gray : ok.Value ? Theme.Teal : Theme.Bad;
        _gameChip.Text = text;
    }

    void SetState(UiState s)
    {
        _state = s;
        var (status, btn, enabled) = s switch
        {
            UiState.Loading => ("Verificando…", "Aguarde…", false),
            UiState.Error => ("Não foi possível verificar o jogo.", "Tentar novamente", true),
            UiState.GameMissing => ($"{_cfg.Game.Name} não foi encontrado neste PC.", "Localizar jogo", true),
            UiState.GameInvalid => ($"Arquivos do {_cfg.Game.Name} ausentes ou alterados.", "Verificar novamente", true),
            UiState.NotInstalled => ("Jogo original OK. Falta instalar o cliente online.", "Instalar", true),
            UiState.Update => ("Atualização do cliente disponível.", "Atualizar", true),
            UiState.Repair => ("Arquivos do cliente faltando ou alterados.", "Reparar", true),
            UiState.Ready => ("Tudo pronto. Escolha um servidor e entre.", "Jogar online", true),
            _ => ("Aguarde…", "Trabalhando…", false),
        };
        bool busy = s == UiState.Busy;
        _status.Text = status;
        _main.Text = btn;
        _main.Enabled = enabled;
        _cancel.Visible = busy;
        _bar.Visible = _detail.Visible = _speed.Visible = busy;
        _repair.Visible = s is UiState.Ready or UiState.Repair;
        _choose.Enabled = _locate.Enabled = _verify.Enabled = !busy;
        _player.Enabled = !busy;
    }

    // ---------- fluxo principal ----------

    // 1) baixa as listas  2) localiza o GTA VI  3) confere os arquivos  4) confere o cliente online
    async Task RefreshAsync()
    {
        ShowError(null);
        SetState(UiState.Loading);
        SetGameChip(null, "GTA VI: verificando…");
        _gameLine.Text = "";
        try
        {
            var mTask = _dl.FetchManifestAsync(_cfg.ManifestUrl);
            if (string.IsNullOrWhiteSpace(_cfg.Game.CheckUrl))
                throw new LauncherException("Configure \"game.checkUrl\" em launcher.config.json (lista de arquivos do jogo original).");
            var gTask = _dl.FetchGameCheckAsync(_cfg.Game.CheckUrl);
            _manifest = await mTask;
            _gc = await gTask;
        }
        catch (Exception e)
        {
            SetState(UiState.Error);
            SetGameChip(null, "GTA VI: não verificado");
            ShowError(e.Message + (_cfg.ManifestUrl.Contains("SEU-DOMINIO")
                ? "\nEdite launcher.config.json (ao lado do .exe) com as URLs reais." : ""));
            return;
        }
        _versionChip.Text = "v" + _manifest.Version;

        // localizar o jogo original
        var path = GameLocator.Find(_cfg.Game, _gc.Executable, _settings.GamePath);
        if (path == null)
        {
            SetState(UiState.GameMissing);
            SetGameChip(false, "GTA VI: não encontrado");
            _gameLine.Text = $"Instale o jogo original (Steam, Epic ou Rockstar) ou clique em \"Localizar\". Procurando por {_gc.Executable}.";
            return;
        }
        _settings.GamePath = path;
        _gameDir.Text = path;
        SaveSettings();

        // conferir os arquivos do jogo (hash dos arquivos que têm sha256 na lista)
        _cts = new CancellationTokenSource();
        SetState(UiState.Busy);
        _status.Text = "Verificando arquivos do GTA VI…";
        _bar.Value = 0;
        _detail.Text = "";
        _speed.Text = "";
        VerifyResult result;
        try
        {
            result = await GameVerifier.VerifyAsync(path, _gc, deep: true,
                new Progress<VerifyProgress>(OnVerifyProgress), _cts.Token);
        }
        catch (OperationCanceledException)
        {
            SetState(UiState.GameInvalid);
            _status.Text = "Verificação cancelada.";
            SetGameChip(null, "GTA VI: não verificado");
            return;
        }
        catch (Exception e)
        {
            SetState(UiState.Error);
            ShowError($"Falha ao ler os arquivos do jogo: {e.Message}");
            return;
        }
        finally { _cts?.Dispose(); _cts = null; }

        if (!result.Ok)
        {
            SetState(UiState.GameInvalid);
            SetGameChip(false, $"GTA VI: {result.ProblemCount} problema(s)");
            _gameLine.Text = path;
            var lines = result.Problems.Take(5).ToList();
            if (result.ProblemCount > 5) lines.Add($"… e mais {result.ProblemCount - 5}");
            ShowError(string.Join("\n", lines) +
                "\nRepare o jogo na Steam/Epic/Rockstar (verificar integridade) e clique em \"Verificar novamente\".");
            return;
        }
        SetGameChip(true, "GTA VI verificado");
        _gameLine.Text = $"{path}  ·  {result.Checked} arquivos conferidos";

        // cliente online
        var st = Downloader.CheckStatus(_manifest, _settings.InstallDir);
        SetState(st switch
        {
            InstallStatus.Update => UiState.Update,
            InstallStatus.Repair => UiState.Repair,
            InstallStatus.Ready => UiState.Ready,
            _ => UiState.NotInstalled,
        });
        if (st is InstallStatus.NotInstalled or InstallStatus.Update)
            _status.Text += $" {Bytes(_manifest.TotalBytes)}";
    }

    void OnVerifyProgress(VerifyProgress p)
    {
        if (_state != UiState.Busy) return;
        _bar.Value = p.Total > 0 ? (double)p.Done / p.Total : (double)p.Index / Math.Max(p.Count, 1);
        _detail.Text = $"{p.Index}/{p.Count} · {p.File}";
        _speed.Text = p.Total > 0 ? $"{Bytes(p.Done)} / {Bytes(p.Total)}" : "";
    }

    async Task LocateGameAsync()
    {
        if (_gc == null) { await RefreshAsync(); if (_gc == null) return; }
        using var dlg = new FolderBrowserDialog
        {
            Description = $"Selecione a pasta onde o {_cfg.Game.Name} está instalado (contém {_gc.Executable})",
            UseDescriptionForTitle = true,
            ShowNewFolderButton = false,
            SelectedPath = _settings.GamePath,
        };
        if (dlg.ShowDialog(this) != DialogResult.OK) return;
        if (!GameLocator.IsGameDir(dlg.SelectedPath, _gc.Executable))
        {
            ShowError($"Essa pasta não contém {_gc.Executable}. Escolha a pasta raiz do jogo instalado.");
            return;
        }
        _settings.GamePath = dlg.SelectedPath;
        _gameDir.Text = dlg.SelectedPath;
        SaveSettings();
        await RefreshAsync();
    }

    async Task RunInstallAsync()
    {
        if (_manifest == null) return;
        ShowError(null);
        SetState(UiState.Busy);
        _status.Text = "Instalando o cliente…";
        _bar.Value = 0;
        _detail.Text = "Preparando…";
        _speed.Text = "";
        _cts = new CancellationTokenSource();
        try
        {
            await _dl.InstallAsync(_manifest, _settings.InstallDir, new Progress<Progress>(OnProgress), _cts.Token);
            await RefreshAsync();
        }
        catch (OperationCanceledException)
        {
            await RefreshAsync();
            if (_state is UiState.NotInstalled or UiState.Update or UiState.Repair)
                _status.Text = "Pausado. O download continua de onde parou.";
        }
        catch (Exception e)
        {
            await RefreshAsync();
            ShowError(e.Message);
        }
        finally
        {
            _cts?.Dispose();
            _cts = null;
        }
    }

    void OnProgress(Progress p)
    {
        if (_state != UiState.Busy) return;
        if (p.Phase == Phase.Verifying)
        {
            _status.Text = "Verificando arquivos do cliente…";
            _bar.Value = (double)p.FileIndex / Math.Max(p.FileCount, 1);
            _detail.Text = $"{p.FileIndex}/{p.FileCount} · {p.File}";
            _speed.Text = "";
        }
        else if (p.Phase == Phase.Downloading)
        {
            _status.Text = "Baixando o cliente…";
            _bar.Value = p.Total > 0 ? (double)p.Done / p.Total : 0;
            _detail.Text = $"{Bytes(p.Done)} / {Bytes(p.Total)} · arquivo {p.FileIndex}/{p.FileCount}";
            int eta = p.Speed > 0 ? (int)((p.Total - p.Done) / p.Speed) : 0;
            _speed.Text = $"{Bytes(p.Speed)}/s" + (eta > 0 ? $" · {eta / 60}m {eta % 60}s" : "");
        }
    }

    async Task PlayAsync()
    {
        ShowError(null);
        SaveSettings();
        if (_manifest == null || _gc == null) return;
        if (_list.SelectedItem is not ServerRow row) { ShowError("Escolha um servidor na lista."); return; }
        _main.Enabled = false;
        try
        {
            // reconfere o jogo original (existência e tamanho) e o cliente antes de abrir
            var quick = await GameVerifier.VerifyAsync(_settings.GamePath, _gc, deep: false);
            if (!quick.Ok)
                throw new LauncherException($"O {_cfg.Game.Name} mudou desde a última verificação ({quick.ProblemCount} arquivo(s)). Clique em \"Verificar\".");
            if (Downloader.CheckStatus(_manifest, _settings.InstallDir) != InstallStatus.Ready)
                throw new LauncherException("O cliente online precisa ser instalado/atualizado primeiro");
            GameLauncher.Launch(_settings.InstallDir, _manifest, row.Info, _cfg.LaunchArgs, _settings.Player, _settings.GamePath);
            _status.Text = $"Iniciado. Conectando em {row.Info.Display}…";
        }
        catch (Exception e)
        {
            ShowError(e.Message);
        }
        finally
        {
            _main.Enabled = _state == UiState.Ready;
        }
    }

    // ---------- servidores ----------

    async Task LoadServersAsync()
    {
        _servers = _cfg.Servers.Count > 0 ? _cfg.Servers : new List<ServerInfo>();
        if (!string.IsNullOrWhiteSpace(_cfg.ServerListUrl))
        {
            try { _servers = await _dl.FetchServersAsync(_cfg.ServerListUrl); }
            catch { /* mantém a lista da config */ }
        }
        _list.Items.Clear();
        foreach (var s in _servers) _list.Items.Add(new ServerRow { Info = s });
        int idx = _servers.FindIndex(s => s.Key == _settings.LastServer);
        if (_list.Items.Count > 0) _list.SelectedIndex = idx >= 0 ? idx : 0;
        await PollServersAsync();
    }

    async Task PollServersAsync()
    {
        var rows = _list.Items.Cast<ServerRow>().ToList();
        await Task.WhenAll(rows.Select(async r =>
        {
            var p = await GameLauncher.PingAsync(r.Info.Host, r.Info.Port);
            r.Online = p.Online; r.Ms = p.Ms;
        }));
        if (!IsDisposed) _list.Invalidate();
    }

    void DrawServer(object? sender, DrawItemEventArgs e)
    {
        if (e.Index < 0 || e.Index >= _list.Items.Count) return;
        var row = (ServerRow)_list.Items[e.Index];
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using (var bg = new SolidBrush(_list.BackColor)) g.FillRectangle(bg, e.Bounds);
        var r = Rectangle.Inflate(e.Bounds, -4, -3);
        bool sel = (e.State & DrawItemState.Selected) != 0;
        using (var path = Theme.Round(r, 10))
        {
            if (sel)
            {
                using var br = new SolidBrush(Color.FromArgb(70, Theme.Pink));
                g.FillPath(br, path);
                using var pen = new Pen(Theme.Pink);
                g.DrawPath(pen, path);
            }
        }
        var dot = row.Online == null ? Color.Gray : row.Online.Value ? Theme.Teal : Theme.Bad;
        using (var db = new SolidBrush(dot)) g.FillEllipse(db, r.X + 12, r.Y + r.Height / 2 - 5, 10, 10);
        using var f1 = new Font("Segoe UI", 10.5f, FontStyle.Bold);
        using var f2 = new Font("Segoe UI", 8.5f);
        TextRenderer.DrawText(g, row.Info.Display, f1, new Rectangle(r.X + 32, r.Y + 5, r.Width - 110, 22), Theme.Text,
            TextFormatFlags.Left | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);
        TextRenderer.DrawText(g, row.Info.Key, f2, new Rectangle(r.X + 32, r.Y + 26, r.Width - 110, 18), Theme.Muted,
            TextFormatFlags.Left | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);
        var ping = row.Online == null ? "…" : row.Online.Value ? $"{row.Ms} ms" : "offline";
        TextRenderer.DrawText(g, ping, f2, new Rectangle(r.Right - 80, r.Y, 72, r.Height),
            row.Online == true ? Theme.Teal : Theme.Muted,
            TextFormatFlags.Right | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
    }
}
