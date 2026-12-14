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
    enum Tab { Servers, Favorites, Settings }

    readonly LauncherConfig _cfg;
    readonly string _cfgPath = Path.Combine(AppContext.BaseDirectory, "launcher.config.json");
    readonly UserSettings _settings = UserSettings.Load();
    readonly Downloader _dl = new();
    Manifest? _manifest;
    GameCheckManifest? _gc;
    UiState _state = UiState.Loading;
    Tab _tab = Tab.Servers;
    CancellationTokenSource? _cts;
    bool _askedFirstRun, _rebuilding;
    readonly List<ServerRow> _rows = new();
    Bitmap? _bg;

    // estrutura
    readonly Pane _top = new(), _host = new(), _footer = new(), _pageServers = new(), _pageSettings = new();
    readonly NavTab _tabServers = new() { Text = "Servidores", Selected = true };
    readonly NavTab _tabFav = new() { Text = "Favoritos" };
    readonly NavTab _tabSettings = new() { Text = "Configurações" };
    readonly Chip _gameChip = new() { Text = "GTA VI: verificando…" };
    readonly Chip _versionChip = new() { Text = "v—", ShowDot = false };

    // navegador de servidores
    readonly Pane _toolbar = new(), _hdr = new(), _detailsHost = new();
    readonly TextBox _search = new(), _direct = new();
    readonly CheckBox _hideOff = new() { Text = "Ocultar offline" }, _hideEmpty = new() { Text = "Ocultar vazios" };
    readonly ComboBox _sort = new();
    readonly GradientButton _directBtn = new() { Primary = false, Text = "Conectar direto" };
    readonly ListBox _list = new();
    readonly Label _dName = new(), _dDesc = new(), _dAddr = new(), _dPlayers = new(), _dPing = new(), _dVer = new(), _dTags = new();
    readonly GradientButton _favBtn = new() { Primary = false, Text = "☆ Favoritar" };
    readonly GradientButton _copyBtn = new() { Primary = false, Text = "Copiar endereço" };

    // rodapé (status / progresso / ação principal)
    readonly Label _status = new(), _gameLine = new(), _detail = new(), _speed = new(), _error = new();
    readonly GradientBar _bar = new();
    readonly GradientButton _main = new() { Primary = true };
    readonly GradientButton _cancel = new() { Primary = false, Text = "Cancelar" };

    // configurações
    readonly TextBox _player = new(), _gameDir = new(), _dir = new();
    readonly GradientButton _locate = new() { Primary = false, Text = "Localizar" };
    readonly GradientButton _verify = new() { Primary = false, Text = "Verificar" };
    readonly GradientButton _choose = new() { Primary = false, Text = "Alterar" };
    readonly GradientButton _open = new() { Primary = false, Text = "Abrir" };
    readonly GradientButton _openCfg = new() { Primary = false, Text = "Abrir launcher.config.json" };
    readonly CheckBox _closeOnPlay = new() { Text = "Fechar o launcher ao iniciar o jogo" };
    readonly LinkLabel _repair = new();
    readonly System.Windows.Forms.Timer _pingTimer = new() { Interval = 15000 };

    public MainForm()
    {
        _cfg = LauncherConfig.Load(_cfgPath);
        // game.path editado no launcher.config.json tem prioridade sobre o salvo nas configurações
        if (!string.IsNullOrWhiteSpace(_cfg.Game.Path)) _settings.GamePath = _cfg.Game.Path;

        Text = _cfg.Name;
        ClientSize = new Size(1120, 720);
        MinimumSize = new Size(1000, 680);
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Theme.Bg;
        DoubleBuffered = true;
        Font = new Font("Segoe UI", 10f);
        try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { /* sem ícone */ }

        BuildUi();
        Wire();

        Shown += async (_, _) =>
        {
            LoadServers();
            _pingTimer.Start();
            await PollServersAsync();
            await RefreshAsync();
        };
        FormClosing += (_, _) =>
        {
            _cts?.Cancel();
            SaveSettings();
        };
    }

    // =====================================================================
    //  Interface
    // =====================================================================

    void BuildUi()
    {
        // ---- barra superior: logo (pintado no fundo), abas e chips ----
        _top.Dock = DockStyle.Top; _top.Height = 76;
        foreach (var t in new[] { _tabServers, _tabFav, _tabSettings }) { t.FitWidth(); _top.Controls.Add(t); }
        _tabServers.Location = new Point(330, 28);
        _tabFav.Location = new Point(_tabServers.Right, 28);
        _tabSettings.Location = new Point(_tabFav.Right, 28);
        _top.Controls.Add(_gameChip);
        _top.Controls.Add(_versionChip);
        _versionChip.Top = _gameChip.Top = 22;
        _gameChip.Dot = Color.Gray;
        void PlaceChips()
        {
            _versionChip.Left = _top.Width - 30 - _versionChip.Width;
            _gameChip.Left = _versionChip.Left - 10 - _gameChip.Width;
        }
        _top.Resize += (_, _) => PlaceChips();
        _gameChip.Resize += (_, _) => PlaceChips();
        _versionChip.Resize += (_, _) => PlaceChips();

        // ---- rodapé ----
        _footer.Dock = DockStyle.Bottom; _footer.Height = 124;
        StyleLabel(_status, new Point(30, 8), new Size(600, 30), 13f, FontStyle.Bold, Theme.Text);
        _status.Text = "Verificando…";
        StyleLabel(_gameLine, new Point(30, 40), new Size(600, 22), 9f, FontStyle.Regular, Theme.Muted);
        _gameLine.AutoEllipsis = true;
        StyleLabel(_error, new Point(30, 38), new Size(600, 80), 9.5f, FontStyle.Regular, Theme.Bad);
        _error.Visible = false;
        _bar.Location = new Point(30, 72); _bar.Size = new Size(600, 12); _bar.Visible = false;
        StyleLabel(_detail, new Point(30, 90), new Size(400, 22), 9f, FontStyle.Regular, Theme.Muted);
        _detail.AutoEllipsis = true;
        StyleLabel(_speed, new Point(430, 90), new Size(200, 22), 9f, FontStyle.Regular, Theme.Muted);
        _speed.TextAlign = ContentAlignment.TopRight;
        _detail.Visible = _speed.Visible = false;
        _main.Size = new Size(300, 62); _main.Top = 28; _main.Text = "Aguarde…"; _main.Enabled = false;
        _cancel.Size = new Size(110, 44); _cancel.Top = 37; _cancel.Visible = false;
        _footer.Controls.AddRange(new Control[] { _status, _gameLine, _error, _bar, _detail, _speed, _main, _cancel });
        _footer.Resize += (_, _) => LayoutFooter();

        // ---- páginas ----
        _host.Dock = DockStyle.Fill; _host.Padding = new Padding(30, 6, 30, 6);
        BuildServersPage();
        BuildSettingsPage();
        _pageServers.Dock = DockStyle.Fill;
        _pageSettings.Dock = DockStyle.Fill; _pageSettings.Visible = false;
        _host.Controls.Add(_pageSettings);
        _host.Controls.Add(_pageServers);

        // ordem de docking: o último adicionado é posicionado primeiro
        Controls.Add(_host);
        Controls.Add(_footer);
        Controls.Add(_top);

        _versionChip.Text = "v—";
        _gameChip.Text = "GTA VI: verificando…";
        PlaceChips();
        LayoutFooter();
    }

    void LayoutFooter()
    {
        _main.Left = _footer.Width - 30 - _main.Width;
        _cancel.Left = _main.Left - 12 - _cancel.Width;
        int w = Math.Max(_main.Left - 30 - 24, 200);
        _status.Width = _gameLine.Width = _error.Width = _bar.Width = w;
        _detail.Width = Math.Max(w - 210, 50); _speed.Left = 30 + w - 200;
    }

    void BuildServersPage()
    {
        // lista (ocupa o resto) → cabeçalho → detalhes → barra de ferramentas
        _list.Dock = DockStyle.Fill;
        _list.BorderStyle = BorderStyle.None;
        _list.BackColor = Color.FromArgb(22, 10, 44);
        _list.DrawMode = DrawMode.OwnerDrawFixed;
        _list.ItemHeight = 54;
        _list.IntegralHeight = false;

        _hdr.Dock = DockStyle.Top; _hdr.Height = 30;
        _hdr.Paint += PaintHeader;

        _detailsHost.Dock = DockStyle.Right; _detailsHost.Width = 350; _detailsHost.Padding = new Padding(14, 0, 0, 0);
        var details = new RoundPanel { Dock = DockStyle.Fill };
        StyleLabel(_dName, new Point(18, 16), new Size(310, 56), 15f, FontStyle.Bold, Theme.Text);
        _dName.Text = "Selecione um servidor";
        StyleLabel(_dDesc, new Point(18, 76), new Size(310, 76), 9.5f, FontStyle.Regular, Theme.Muted);
        StyleLabel(_dAddr, new Point(18, 160), new Size(310, 22), 9.5f, FontStyle.Regular, Theme.Text);
        StyleLabel(_dPlayers, new Point(18, 184), new Size(310, 22), 9.5f, FontStyle.Regular, Theme.Text);
        StyleLabel(_dPing, new Point(18, 208), new Size(310, 22), 9.5f, FontStyle.Regular, Theme.Text);
        StyleLabel(_dVer, new Point(18, 232), new Size(310, 22), 9.5f, FontStyle.Regular, Theme.Text);
        StyleLabel(_dTags, new Point(18, 262), new Size(310, 44), 9.5f, FontStyle.Bold, Theme.Teal);
        _favBtn.Location = new Point(18, 316); _favBtn.Size = new Size(150, 38);
        _copyBtn.Location = new Point(176, 316); _copyBtn.Size = new Size(152, 38);
        _favBtn.Enabled = _copyBtn.Enabled = false;
        details.Controls.AddRange(new Control[] { _dName, _dDesc, _dAddr, _dPlayers, _dPing, _dVer, _dTags, _favBtn, _copyBtn });
        _detailsHost.Controls.Add(details);

        _toolbar.Dock = DockStyle.Top; _toolbar.Height = 58;
        StyleInput(_search, new Point(0, 12), new Size(240, 30));
        _search.PlaceholderText = "Buscar servidor, IP ou tag";
        StyleCheck(_hideOff, new Point(256, 16));
        StyleCheck(_hideEmpty, new Point(396, 16));
        _sort.DropDownStyle = ComboBoxStyle.DropDownList;
        _sort.FlatStyle = FlatStyle.Flat;
        _sort.BackColor = Color.FromArgb(24, 11, 46); _sort.ForeColor = Theme.Text;
        _sort.Items.AddRange(new object[] { "Mais jogadores", "Menor ping", "Nome (A–Z)" });
        _sort.SelectedIndex = 0;
        _sort.Location = new Point(534, 12); _sort.Size = new Size(150, 30);
        StyleInput(_direct, new Point(0, 12), new Size(210, 30));
        _direct.PlaceholderText = "IP:porta (conexão direta)";
        _directBtn.Size = new Size(140, 34); _directBtn.Top = 10;
        _toolbar.Controls.AddRange(new Control[] { _search, _hideOff, _hideEmpty, _sort, _direct, _directBtn });
        _toolbar.Resize += (_, _) =>
        {
            _directBtn.Left = _toolbar.Width - _directBtn.Width;
            _direct.Left = _directBtn.Left - 8 - _direct.Width;
        };

        _pageServers.Controls.Add(_list);
        _pageServers.Controls.Add(_hdr);
        _pageServers.Controls.Add(_detailsHost);
        _pageServers.Controls.Add(_toolbar);
    }

    void BuildSettingsPage()
    {
        var panel = new RoundPanel { Location = new Point(0, 8), Size = new Size(820, 340) };
        panel.Controls.Add(MiniLabel("Nome de jogador", new Point(24, 18)));
        StyleInput(_player, new Point(24, 42), new Size(260, 30));
        _player.MaxLength = 20; _player.Text = _settings.Player; _player.PlaceholderText = "Seu nome no online";

        panel.Controls.Add(MiniLabel("Pasta do GTA VI (jogo original)", new Point(24, 90)));
        StyleInput(_gameDir, new Point(24, 114), new Size(560, 30));
        _gameDir.ReadOnly = true; _gameDir.Text = _settings.GamePath;
        _gameDir.PlaceholderText = "Não definida (será pedida na primeira configuração)";
        _locate.Location = new Point(596, 112); _locate.Size = new Size(94, 34);
        _verify.Location = new Point(696, 112); _verify.Size = new Size(94, 34);

        panel.Controls.Add(MiniLabel("Pasta do Leonida Online (cliente)", new Point(24, 160)));
        StyleInput(_dir, new Point(24, 184), new Size(560, 30));
        _dir.ReadOnly = true; _dir.Text = _settings.InstallDir;
        _choose.Location = new Point(596, 182); _choose.Size = new Size(94, 34);
        _open.Location = new Point(696, 182); _open.Size = new Size(94, 34);

        StyleCheck(_closeOnPlay, new Point(24, 236));
        _closeOnPlay.Checked = _settings.CloseOnPlay;
        _openCfg.Location = new Point(24, 280); _openCfg.Size = new Size(240, 38);
        _repair.Text = "Reparar arquivos do cliente";
        _repair.AutoSize = true; _repair.Location = new Point(290, 290);
        _repair.LinkColor = Theme.Muted; _repair.ActiveLinkColor = Theme.Text; _repair.VisitedLinkColor = Theme.Muted;
        _repair.BackColor = Color.Transparent; _repair.Visible = false;

        panel.Controls.AddRange(new Control[] { _player, _gameDir, _locate, _verify, _dir, _choose, _open, _closeOnPlay, _openCfg, _repair });
        _pageSettings.Controls.Add(panel);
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
        t.BackColor = Color.FromArgb(24, 11, 46); t.ForeColor = Theme.Text; t.Font = new Font("Segoe UI", 10f);
    }

    static void StyleCheck(CheckBox c, Point loc)
    {
        c.Location = loc; c.AutoSize = true; c.ForeColor = Theme.Muted; c.BackColor = Color.Transparent;
        c.FlatStyle = FlatStyle.Flat; c.Font = new Font("Segoe UI", 9.5f); c.Cursor = Cursors.Hand;
        c.FlatAppearance.BorderColor = Theme.Line;
        c.FlatAppearance.CheckedBackColor = Theme.Pink;
    }

    // ---- fundo "Vice City": céu degradê, sol listrado, grade neon e o título ----
    protected override void OnPaintBackground(PaintEventArgs e)
    {
        if (_bg == null || _bg.Width != ClientSize.Width || _bg.Height != ClientSize.Height)
        {
            if (ClientSize.Width < 10 || ClientSize.Height < 10) return;
            _bg?.Dispose();
            _bg = RenderBackground(ClientSize.Width, ClientSize.Height);
        }
        e.Graphics.DrawImageUnscaled(_bg, 0, 0);
    }

    protected override void OnResize(EventArgs e) { base.OnResize(e); Invalidate(true); }

    static Color Lerp(Color a, Color b, double t) => Color.FromArgb(
        (int)(a.R + (b.R - a.R) * t), (int)(a.G + (b.G - a.G) * t), (int)(a.B + (b.B - a.B) * t));

    static Color SkyAt(int y, int h)
    {
        double t = Math.Clamp(y / (double)h, 0, 1);
        var top = Color.FromArgb(10, 4, 28);
        var mid = Color.FromArgb(52, 14, 84);
        var low = Color.FromArgb(150, 30, 120);
        return t < 0.6 ? Lerp(top, mid, t / 0.6) : Lerp(mid, low, (t - 0.6) / 0.4);
    }

    static Bitmap RenderBackground(int w, int h)
    {
        var bmp = new Bitmap(w, h);
        using var g = Graphics.FromImage(bmp);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using (var sky = new LinearGradientBrush(new Rectangle(0, 0, w, h), Color.Black, Color.Black, 90f))
        {
            sky.InterpolationColors = new ColorBlend(3)
            {
                Colors = new[] { SkyAt(0, h), SkyAt((int)(h * 0.6), h), SkyAt(h, h) },
                Positions = new[] { 0f, 0.6f, 1f },
            };
            g.FillRectangle(sky, 0, 0, w, h);
        }

        // sol com listras (pôr do sol de Vice City)
        int r = Math.Min(w, h) / 3;
        int cx = (int)(w * 0.5), cy = (int)(h * 0.60);
        var sun = new Rectangle(cx - r, cy - r, r * 2, r * 2);
        using (var sb = new LinearGradientBrush(sun, Color.FromArgb(210, Theme.Yellow), Color.FromArgb(210, Theme.Pink), 90f))
            g.FillEllipse(sb, sun);
        for (int i = 0; i < 7; i++) // listras que "cortam" a metade de baixo do sol
        {
            int y = cy + 12 + i * (r / 7 + 4);
            int bar = 3 + i * 2;
            using var br = new SolidBrush(SkyAt(y, h));
            g.FillRectangle(br, cx - r - 2, y, r * 2 + 4, bar);
        }

        // chão com grade neon em perspectiva
        int hz = (int)(h * 0.80);
        using (var floor = new SolidBrush(Color.FromArgb(14, 5, 34))) g.FillRectangle(floor, 0, hz, w, h - hz);
        using (var pen = new Pen(Color.FromArgb(90, Theme.Teal), 1.2f))
        {
            for (int i = -24; i <= 24; i++)
                g.DrawLine(pen, cx, hz, cx + i * (w / 14), h);
            double yy = hz;
            double step = 6;
            while (yy < h) { g.DrawLine(pen, 0, (float)yy, w, (float)yy); step *= 1.35; yy += step; }
        }
        using (var glow = new Pen(Color.FromArgb(160, Theme.Pink), 2f)) g.DrawLine(glow, 0, hz, w, hz);

        // título neon
        using var f = new Font("Segoe UI", 24f, FontStyle.Bold | FontStyle.Italic);
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
        const string t1 = "LEONIDA VI";
        var sz = g.MeasureString(t1, f);
        using (var sh = new SolidBrush(Color.FromArgb(150, Theme.Teal))) g.DrawString(t1, f, sh, 34, 14);
        using (var tb = new LinearGradientBrush(new RectangleF(30, 12, sz.Width, sz.Height), Theme.Pink, Theme.Orange, 0f))
            g.DrawString(t1, f, tb, 30, 12);
        using var f2 = new Font("Segoe UI", 9.5f, FontStyle.Bold);
        using (var cb = new SolidBrush(Theme.Teal)) g.DrawString("O N L I N E", f2, cb, 34, 12 + sz.Height - 6);
        return bmp;
    }

    // =====================================================================
    //  Eventos
    // =====================================================================

    void Wire()
    {
        foreach (var (tab, id) in new[] { (_tabServers, Tab.Servers), (_tabFav, Tab.Favorites), (_tabSettings, Tab.Settings) })
        {
            var captured = id;
            tab.Click += (_, _) => SelectTab(captured);
        }

        _main.Click += async (_, _) =>
        {
            switch (_state)
            {
                case UiState.Ready: await PlayAsync(SelectedServer()); break;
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
        _open.Click += (_, _) => OpenPath(_settings.InstallDir, createDir: true);
        _openCfg.Click += (_, _) => OpenPath(_cfgPath, createDir: false);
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
        _closeOnPlay.CheckedChanged += (_, _) => SaveSettings();
        _pingTimer.Tick += async (_, _) => await PollServersAsync();

        // navegador de servidores
        _list.DrawItem += DrawServer;
        _list.SelectedIndexChanged += (_, _) =>
        {
            if (_rebuilding) return;
            if (_list.SelectedItem is ServerRow r) { _settings.LastServer = r.Info.Key; SaveSettings(); }
            UpdateDetails();
        };
        _list.MouseDown += (_, e) =>
        {
            int i = _list.IndexFromPoint(e.Location);
            if (i >= 0 && e.X < 40 && _list.Items[i] is ServerRow r) ToggleFavorite(r);
        };
        _list.DoubleClick += async (_, _) => { if (_list.SelectedItem is ServerRow r) await PlayAsync(r.Info); };
        _list.KeyDown += async (_, e) =>
        {
            if (e.KeyCode == Keys.Enter && _list.SelectedItem is ServerRow r) { e.Handled = true; await PlayAsync(r.Info); }
        };
        _search.TextChanged += (_, _) => RebuildList();
        _hideOff.CheckedChanged += (_, _) => RebuildList();
        _hideEmpty.CheckedChanged += (_, _) => RebuildList();
        _sort.SelectedIndexChanged += (_, _) => RebuildList();
        _favBtn.Click += (_, _) => { if (_list.SelectedItem is ServerRow r) ToggleFavorite(r); };
        _copyBtn.Click += (_, _) =>
        {
            if (_list.SelectedItem is ServerRow r) { try { Clipboard.SetText(r.Info.Key); } catch { /* área de transferência ocupada */ } }
        };
        _directBtn.Click += async (_, _) => await ConnectDirectAsync();
        _direct.KeyDown += async (_, e) =>
        {
            if (e.KeyCode == Keys.Enter) { e.Handled = e.SuppressKeyPress = true; await ConnectDirectAsync(); }
        };
    }

    void SelectTab(Tab t)
    {
        _tab = t;
        _tabServers.Selected = t == Tab.Servers;
        _tabFav.Selected = t == Tab.Favorites;
        _tabSettings.Selected = t == Tab.Settings;
        foreach (var n in new[] { _tabServers, _tabFav, _tabSettings }) n.Invalidate();
        _pageSettings.Visible = t == Tab.Settings;
        _pageServers.Visible = t != Tab.Settings;
        if (t != Tab.Settings) RebuildList();
    }

    static void OpenPath(string path, bool createDir)
    {
        try
        {
            if (createDir) Directory.CreateDirectory(path);
            Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
        }
        catch { /* sem programa associado */ }
    }

    void SaveSettings()
    {
        _settings.Player = _player.Text.Trim();
        _settings.CloseOnPlay = _closeOnPlay.Checked;
        _settings.Save();
    }

    // Guarda a pasta do jogo nas configurações do usuário e no launcher.config.json (campo game.path).
    void SetGamePath(string path)
    {
        _settings.GamePath = path;
        _gameDir.Text = path;
        _settings.Save();
        if (_cfg.Game.Path != path)
        {
            _cfg.Game.Path = path;
            _cfg.Save(_cfgPath);
        }
    }

    void ShowError(string? msg)
    {
        _error.Text = msg ?? "";
        _error.Visible = !string.IsNullOrEmpty(msg);
        _gameLine.Visible = !_error.Visible && _state != UiState.Busy;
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
            UiState.Ready => ("Tudo pronto. Escolha um servidor e jogue.", "Jogar online", true),
            _ => ("Aguarde…", "Trabalhando…", false),
        };
        bool busy = s == UiState.Busy;
        _status.Text = status;
        _main.Text = btn;
        _main.Enabled = enabled;
        _cancel.Visible = busy;
        _bar.Visible = _detail.Visible = _speed.Visible = busy;
        _gameLine.Visible = !busy && !_error.Visible;
        _repair.Visible = s is UiState.Ready or UiState.Repair;
        _choose.Enabled = _locate.Enabled = _verify.Enabled = !busy;
        _player.Enabled = !busy;
    }

    // =====================================================================
    //  Fluxo: localizar GTA VI → verificar arquivos → cliente online
    // =====================================================================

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

        var path = GameLocator.Find(_cfg.Game, _gc.Executable, _settings.GamePath);
        if (path == null && !_askedFirstRun && string.IsNullOrWhiteSpace(_settings.GamePath))
        {
            // primeira configuração: pergunta onde o jogo está instalado
            _askedFirstRun = true;
            if (await LocateGameAsync(firstRun: true)) return; // já refez a verificação
        }
        if (path == null)
        {
            SetState(UiState.GameMissing);
            SetGameChip(false, "GTA VI: não encontrado");
            _gameLine.Text = $"Instale o jogo original (Steam, Epic ou Rockstar) ou clique em \"Localizar jogo\". Procurando {_gc.Executable}.";
            return;
        }
        SetGamePath(path);

        _cts = new CancellationTokenSource();
        SetState(UiState.Busy);
        _status.Text = "Verificando arquivos do GTA VI…";
        _bar.Value = 0; _detail.Text = ""; _speed.Text = "";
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
            var lines = result.Problems.Take(4).ToList();
            if (result.ProblemCount > 4) lines.Add($"… e mais {result.ProblemCount - 4}");
            ShowError(string.Join("\n", lines) +
                "\nRepare o jogo na Steam/Epic/Rockstar (verificar integridade) e clique em \"Verificar novamente\".");
            return;
        }
        SetGameChip(true, "GTA VI verificado");
        _gameLine.Text = $"{path}  ·  {result.Checked} arquivos conferidos";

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

    // Pede a pasta do jogo. Devolve true se o jogador respondeu ao diálogo (e a verificação foi refeita ou o erro mostrado).
    async Task<bool> LocateGameAsync(bool firstRun = false)
    {
        if (_gc == null) { await RefreshAsync(); if (_gc == null) return false; }
        using var dlg = new FolderBrowserDialog
        {
            Description = firstRun
                ? $"Primeira configuração: selecione a pasta onde o {_cfg.Game.Name} está instalado (a que contém {_gc.Executable}). " +
                  "Você poderá mudar depois em Configurações → Localizar, ou no campo game.path do launcher.config.json."
                : $"Selecione a pasta onde o {_cfg.Game.Name} está instalado (contém {_gc.Executable})",
            UseDescriptionForTitle = true,
            ShowNewFolderButton = false,
            SelectedPath = _settings.GamePath,
        };
        if (dlg.ShowDialog(this) != DialogResult.OK) return false;
        if (!GameLocator.IsGameDir(dlg.SelectedPath, _gc.Executable))
        {
            SetState(UiState.GameMissing);
            ShowError($"Essa pasta não contém {_gc.Executable}. Escolha a pasta raiz do jogo instalado.");
            return true;
        }
        SetGamePath(dlg.SelectedPath);
        await RefreshAsync();
        return true;
    }

    async Task RunInstallAsync()
    {
        if (_manifest == null) return;
        ShowError(null);
        SetState(UiState.Busy);
        _status.Text = "Instalando o cliente…";
        _bar.Value = 0; _detail.Text = "Preparando…"; _speed.Text = "";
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
        finally { _cts?.Dispose(); _cts = null; }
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

    async Task ConnectDirectAsync()
    {
        var text = _direct.Text.Trim();
        if (text.Length == 0) { ShowError("Digite IP:porta para a conexão direta."); return; }
        string host = text; int port = 30120;
        int i = text.LastIndexOf(':');
        if (i > 0)
        {
            host = text[..i];
            if (!int.TryParse(text[(i + 1)..], out port) || port is < 1 or > 65535)
            { ShowError("Porta inválida. Use IP:porta, por exemplo 127.0.0.1:30120."); return; }
        }
        await PlayAsync(new ServerInfo { Name = "Conexão direta", Host = host, Port = port });
    }

    async Task PlayAsync(ServerInfo? target)
    {
        ShowError(null);
        SaveSettings();
        if (_manifest == null || _gc == null) return;
        if (target == null) { ShowError("Escolha um servidor na lista (ou use a conexão direta)."); return; }
        if (_state != UiState.Ready)
        {
            ShowError("Conclua a verificação/instalação (botão no canto inferior direito) antes de jogar.");
            return;
        }
        if (GameLauncher.SanitizePlayer(_settings.Player) == null)
        {
            SelectTab(Tab.Settings);
            _player.Focus();
            ShowError("Defina seu nome de jogador (3 a 20 caracteres) em Configurações.");
            return;
        }
        _main.Enabled = false;
        try
        {
            // reconfere o jogo original (existência e tamanho) e o cliente antes de abrir
            var quick = await GameVerifier.VerifyAsync(_settings.GamePath, _gc, deep: false);
            if (!quick.Ok)
                throw new LauncherException($"O {_cfg.Game.Name} mudou desde a última verificação ({quick.ProblemCount} arquivo(s)). Clique em Verificar em Configurações.");
            if (Downloader.CheckStatus(_manifest, _settings.InstallDir) != InstallStatus.Ready)
                throw new LauncherException("O cliente online precisa ser instalado/atualizado primeiro");
            GameLauncher.Launch(_settings.InstallDir, _manifest, target, _cfg.LaunchArgs, _settings.Player, _settings.GamePath);
            _status.Text = $"Iniciado. Conectando em {target.Display}…";
            if (_settings.CloseOnPlay) Close();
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

    // =====================================================================
    //  Servidores (navegador estilo FiveM)
    // =====================================================================

    ServerInfo? SelectedServer() => (_list.SelectedItem as ServerRow)?.Info;
    bool IsFav(ServerRow r) => _settings.Favorites.Contains(r.Info.Key);

    void LoadServers()
    {
        _rows.Clear();
        foreach (var s in _cfg.Servers) _rows.Add(new ServerRow { Info = s });
        RebuildList();
        if (!string.IsNullOrWhiteSpace(_cfg.ServerListUrl)) _ = LoadRemoteListAsync();
    }

    async Task LoadRemoteListAsync()
    {
        try
        {
            var remote = await _dl.FetchServersAsync(_cfg.ServerListUrl);
            _rows.Clear();
            foreach (var s in remote) _rows.Add(new ServerRow { Info = s });
            RebuildList();
            await PollServersAsync();
        }
        catch { /* mantém a lista da config */ }
    }

    void ToggleFavorite(ServerRow r)
    {
        if (!_settings.Favorites.Remove(r.Info.Key)) _settings.Favorites.Add(r.Info.Key);
        _settings.Save();
        RebuildList();
    }

    void RebuildList()
    {
        if (_list.IsDisposed) return;
        var keep = (_list.SelectedItem as ServerRow)?.Info.Key ?? _settings.LastServer;
        int top = _list.TopIndex;
        IEnumerable<ServerRow> q = _rows;
        if (_tab == Tab.Favorites) q = q.Where(IsFav);
        var term = _search.Text.Trim();
        if (term.Length > 0)
            q = q.Where(r => r.Info.Display.Contains(term, StringComparison.CurrentCultureIgnoreCase)
                          || r.Info.Key.Contains(term, StringComparison.OrdinalIgnoreCase)
                          || r.Info.Tags.Any(t => t.Contains(term, StringComparison.CurrentCultureIgnoreCase)));
        if (_hideOff.Checked) q = q.Where(r => r.Online != false);
        if (_hideEmpty.Checked) q = q.Where(r => r.Info.Players > 0);
        var ordered = q.OrderByDescending(IsFav);
        ordered = _sort.SelectedIndex switch
        {
            0 => ordered.ThenByDescending(r => r.Info.Players),
            1 => ordered.ThenBy(r => r.Ms ?? long.MaxValue),
            _ => ordered.ThenBy(r => r.Info.Display, StringComparer.CurrentCultureIgnoreCase),
        };
        var result = ordered.ToList();

        _rebuilding = true;
        _list.BeginUpdate();
        _list.Items.Clear();
        foreach (var r in result) _list.Items.Add(r);
        int idx = result.FindIndex(r => r.Info.Key == keep);
        if (idx < 0 && result.Count > 0) idx = 0;
        if (idx >= 0) _list.SelectedIndex = idx;
        if (top >= 0 && top < _list.Items.Count) _list.TopIndex = top;
        _list.EndUpdate();
        _rebuilding = false;
        UpdateDetails();
        _list.Invalidate();
    }

    void UpdateDetails()
    {
        if (_list.SelectedItem is not ServerRow r)
        {
            _dName.Text = _tab == Tab.Favorites ? "Nenhum favorito ainda" : "Selecione um servidor";
            _dDesc.Text = _tab == Tab.Favorites ? "Clique na estrela de um servidor para favoritar." : "";
            _dAddr.Text = _dPlayers.Text = _dPing.Text = _dVer.Text = _dTags.Text = "";
            _favBtn.Enabled = _copyBtn.Enabled = false;
            return;
        }
        var i = r.Info;
        _dName.Text = i.Display;
        _dDesc.Text = string.IsNullOrWhiteSpace(i.Description) ? "Sem descrição." : i.Description;
        _dAddr.Text = $"Endereço:  {i.Key}";
        _dPlayers.Text = i.MaxPlayers > 0 ? $"Jogadores:  {i.Players} / {i.MaxPlayers}" : "Jogadores:  —";
        _dPing.Text = r.Online == null ? "Ping:  …" : r.Online.Value ? $"Ping:  {r.Ms} ms" : "Ping:  offline";
        _dVer.Text = string.IsNullOrWhiteSpace(i.Version) ? "" : $"Versão:  {i.Version}";
        _dTags.Text = string.Join("  ", i.Tags.Select(t => "#" + t));
        _favBtn.Text = IsFav(r) ? "★ Favorito" : "☆ Favoritar";
        _favBtn.Enabled = _copyBtn.Enabled = true;
    }

    async Task PollServersAsync()
    {
        var rows = _rows.ToList();
        await Task.WhenAll(rows.Select(async r =>
        {
            var p = await GameLauncher.PingAsync(r.Info.Host, r.Info.Port);
            r.Online = p.Online; r.Ms = p.Ms;
            if (p.Online)
            {
                try { await _dl.RefreshServerInfoAsync(r.Info); } catch { /* sem info.json */ }
            }
            else { r.Info.Players = 0; }
        }));
        if (!IsDisposed) RebuildList();
    }

    // colunas compartilhadas entre o cabeçalho e as linhas
    static (int nameX, int nameW, int playersX, int pingX) Cols(int w) => (40, Math.Max(w - 40 - 200, 100), w - 200, w - 80);

    void PaintHeader(object? sender, PaintEventArgs e)
    {
        var g = e.Graphics;
        var (nameX, _, playersX, pingX) = Cols(_hdr.Width);
        using var f = new Font("Segoe UI", 8.5f, FontStyle.Bold);
        void H(string t, int x, int w) =>
            TextRenderer.DrawText(g, t, f, new Rectangle(x + 2, 0, w, _hdr.Height), Theme.Muted,
                TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
        H("SERVIDOR", nameX, 200);
        H("JOGADORES", playersX, 100);
        H("PING", pingX, 70);
        using var pen = new Pen(Color.FromArgb(120, Theme.Line));
        g.DrawLine(pen, 0, _hdr.Height - 1, _hdr.Width, _hdr.Height - 1);
    }

    void DrawServer(object? sender, DrawItemEventArgs e)
    {
        if (e.Index < 0 || e.Index >= _list.Items.Count) return;
        var row = (ServerRow)_list.Items[e.Index];
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using (var bg = new SolidBrush(_list.BackColor)) g.FillRectangle(bg, e.Bounds);
        var r = Rectangle.Inflate(e.Bounds, -2, -3);
        bool sel = (e.State & DrawItemState.Selected) != 0;
        using (var path = Theme.Round(r, 10))
        {
            using var fill = new SolidBrush(sel ? Color.FromArgb(60, Theme.Pink) : Color.FromArgb(24, 255, 255, 255));
            g.FillPath(fill, path);
            if (sel) { using var pen = new Pen(Theme.Pink, 1.5f); g.DrawPath(pen, path); }
        }
        var (nameX, nameW, playersX, pingX) = Cols(r.Width + 4);
        bool fav = IsFav(row);
        using var star = new Font("Segoe UI Symbol", 13f);
        TextRenderer.DrawText(g, fav ? "★" : "☆", star, new Rectangle(r.X + 8, r.Y, 28, r.Height),
            fav ? Theme.Yellow : Theme.Muted, TextFormatFlags.VerticalCenter | TextFormatFlags.HorizontalCenter | TextFormatFlags.NoPadding);

        var dot = row.Online == null ? Color.Gray : row.Online.Value ? Theme.Teal : Theme.Bad;
        using (var db = new SolidBrush(dot)) g.FillEllipse(db, r.X + nameX - 2, r.Y + 11, 8, 8);
        using var f1 = new Font("Segoe UI", 10.5f, FontStyle.Bold);
        using var f2 = new Font("Segoe UI", 8.5f);
        TextRenderer.DrawText(g, row.Info.Display, f1, new Rectangle(r.X + nameX + 12, r.Y + 5, nameW - 16, 22), Theme.Text,
            TextFormatFlags.Left | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);
        var sub = row.Info.Tags.Count > 0 ? string.Join("  ", row.Info.Tags.Select(t => "#" + t)) : row.Info.Key;
        TextRenderer.DrawText(g, sub, f2, new Rectangle(r.X + nameX + 12, r.Y + 27, nameW - 16, 18),
            row.Info.Tags.Count > 0 ? Theme.Teal : Theme.Muted, TextFormatFlags.Left | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);

        // jogadores + mini barra
        var pl = row.Info.MaxPlayers > 0 ? $"{row.Info.Players}/{row.Info.MaxPlayers}" : (row.Online == true ? "—" : "");
        TextRenderer.DrawText(g, pl, f1, new Rectangle(r.X + playersX, r.Y + 6, 100, 20), Theme.Text,
            TextFormatFlags.Left | TextFormatFlags.NoPadding);
        if (row.Info.MaxPlayers > 0)
        {
            var track = new Rectangle(r.X + playersX, r.Y + 31, 90, 5);
            using (var tb = new SolidBrush(Color.FromArgb(60, 255, 255, 255))) g.FillRectangle(tb, track);
            int fw = (int)(track.Width * Math.Min(1.0, (double)row.Info.Players / row.Info.MaxPlayers));
            if (fw > 1)
            {
                using var fb = new LinearGradientBrush(new Rectangle(track.X, track.Y, Math.Max(fw, 2), track.Height), Theme.Teal, Theme.Pink, 0f);
                g.FillRectangle(fb, track.X, track.Y, fw, track.Height);
            }
        }

        // ping colorido
        string ping; Color pc;
        if (row.Online == null) { ping = "…"; pc = Theme.Muted; }
        else if (!row.Online.Value) { ping = "offline"; pc = Theme.Bad; }
        else { ping = $"{row.Ms} ms"; pc = row.Ms < 60 ? Theme.Teal : row.Ms < 120 ? Theme.Yellow : Theme.Orange; }
        TextRenderer.DrawText(g, ping, f1, new Rectangle(r.X + pingX, r.Y, 74, r.Height), pc,
            TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
    }
}
