using System.Drawing.Drawing2D;

namespace Leonida.Launcher;

static class Theme
{
    // Paleta "Vice City": rosa neon, ciano, roxo profundo e pôr do sol.
    public static readonly Color Bg = Color.FromArgb(13, 6, 32);
    public static readonly Color Panel = Color.FromArgb(28, 14, 52);
    public static readonly Color Line = Color.FromArgb(120, 52, 160);
    public static readonly Color Text = Color.FromArgb(248, 240, 255);
    public static readonly Color Muted = Color.FromArgb(178, 160, 210);
    public static readonly Color Pink = Color.FromArgb(255, 46, 147);
    public static readonly Color Orange = Color.FromArgb(255, 140, 66);
    public static readonly Color Yellow = Color.FromArgb(255, 214, 10);
    public static readonly Color Teal = Color.FromArgb(0, 229, 255); // ciano neon (online)
    public static readonly Color Bad = Color.FromArgb(255, 96, 120);

    public static GraphicsPath Round(Rectangle r, int radius)
    {
        int d = radius * 2;
        var p = new GraphicsPath();
        p.AddArc(r.X, r.Y, d, d, 180, 90);
        p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }
}

// Botão com gradiente rosa → laranja (primário) ou painel escuro (secundário).
sealed class GradientButton : Control
{
    bool _hover, _down;
    public bool Primary { get; set; } = true;

    public GradientButton()
    {
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.ResizeRedraw | ControlStyles.Selectable | ControlStyles.SupportsTransparentBackColor, true);
        Cursor = Cursors.Hand;
        TabStop = true;
        BackColor = Color.Transparent;
    }

    protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
    protected override void OnMouseLeave(EventArgs e) { _hover = false; _down = false; Invalidate(); base.OnMouseLeave(e); }
    protected override void OnMouseDown(MouseEventArgs e) { _down = true; Focus(); Invalidate(); base.OnMouseDown(e); }
    protected override void OnMouseUp(MouseEventArgs e) { _down = false; Invalidate(); base.OnMouseUp(e); }
    protected override void OnEnabledChanged(EventArgs e) { Cursor = Enabled ? Cursors.Hand : Cursors.Default; Invalidate(); base.OnEnabledChanged(e); }
    protected override void OnTextChanged(EventArgs e) { Invalidate(); base.OnTextChanged(e); }
    protected override bool IsInputKey(Keys k) => k == Keys.Enter || k == Keys.Space || base.IsInputKey(k);
    protected override void OnKeyDown(KeyEventArgs e)
    {
        if (Enabled && (e.KeyCode == Keys.Enter || e.KeyCode == Keys.Space)) { OnClick(EventArgs.Empty); e.Handled = true; }
        base.OnKeyDown(e);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var r = new Rectangle(0, 0, Width - 1, Height - 1);
        using var path = Theme.Round(r, 12);
        float alpha = Enabled ? 1f : 0.45f;
        if (Primary)
        {
            var c1 = Theme.Pink; var c2 = Theme.Orange;
            if (_hover && Enabled) { c1 = ControlPaint.Light(c1, 0.15f); c2 = ControlPaint.Light(c2, 0.15f); }
            if (_down && Enabled) { c1 = ControlPaint.Dark(c1, 0.1f); c2 = ControlPaint.Dark(c2, 0.1f); }
            using var br = new LinearGradientBrush(r, Color.FromArgb((int)(255 * alpha), c1), Color.FromArgb((int)(255 * alpha), c2), 0f);
            g.FillPath(br, path);
        }
        else
        {
            using var br = new SolidBrush(_hover && Enabled ? Color.FromArgb(58, 42, 82) : Theme.Panel);
            g.FillPath(br, path);
            using var pen = new Pen(Theme.Line);
            g.DrawPath(pen, path);
        }
        using var f = Primary ? new Font("Segoe UI", 14f, FontStyle.Bold) : new Font("Segoe UI", 10f, FontStyle.Regular);
        var text = Primary ? Text.ToUpperInvariant() : Text;
        TextRenderer.DrawText(g, text, f, r, Color.FromArgb((int)(255 * alpha), Theme.Text),
            TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        if (Focused && ShowFocusCues)
        {
            using var pen = new Pen(Color.FromArgb(160, Theme.Teal)) { DashStyle = DashStyle.Dot };
            g.DrawPath(pen, Theme.Round(Rectangle.Inflate(r, -3, -3), 9));
        }
    }
}

// Barra de progresso com gradiente teal → rosa.
sealed class GradientBar : Control
{
    double _value;
    public double Value { get => _value; set { _value = Math.Clamp(value, 0, 1); Invalidate(); } }

    public GradientBar()
    {
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var r = new Rectangle(0, 0, Width - 1, Height - 1);
        using (var path = Theme.Round(r, Height / 2))
        using (var br = new SolidBrush(Color.FromArgb(50, 255, 255, 255)))
            g.FillPath(br, path);
        int w = (int)(r.Width * _value);
        if (w < 4) return;
        var fr = new Rectangle(0, 0, w, r.Height);
        using var fp = Theme.Round(fr, Height / 2);
        using var fb = new LinearGradientBrush(new Rectangle(0, 0, Math.Max(w, 2), r.Height), Theme.Teal, Theme.Pink, 0f);
        g.FillPath(fb, fp);
    }
}

// Etiqueta arredondada com bolinha de status.
sealed class Chip : Control
{
    Color _dot = Color.Gray;
    public Color Dot { get => _dot; set { _dot = value; Invalidate(); } }
    public bool ShowDot { get; set; } = true;

    public Chip()
    {
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Color.Transparent;
        Height = 30;
    }

    protected override void OnTextChanged(EventArgs e)
    {
        using var f = new Font("Segoe UI", 9.5f, FontStyle.Regular);
        var sz = TextRenderer.MeasureText(Text, f);
        Width = sz.Width + (ShowDot ? 44 : 28);
        Invalidate();
        base.OnTextChanged(e);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var r = new Rectangle(0, 0, Width - 1, Height - 1);
        using (var path = Theme.Round(r, Height / 2))
        {
            using var br = new SolidBrush(Color.FromArgb(235, 22, 10, 44));
            g.FillPath(br, path);
            using var pen = new Pen(Color.FromArgb(160, Theme.Line));
            g.DrawPath(pen, path);
        }
        int x = 14;
        if (ShowDot)
        {
            using var glow = new SolidBrush(Color.FromArgb(70, _dot));
            g.FillEllipse(glow, 10, Height / 2 - 7, 14, 14);
            using var db = new SolidBrush(_dot);
            g.FillEllipse(db, 13, Height / 2 - 4, 8, 8);
            x = 30;
        }
        using var f = new Font("Segoe UI", 9.5f);
        TextRenderer.DrawText(g, Text, f, new Rectangle(x, 0, Width - x, Height), Theme.Text,
            TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.SingleLine);
    }
}

// Painel arredondado (área de configurações).
sealed class RoundPanel : Panel
{
    public RoundPanel()
    {
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Color.Transparent;
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var r = new Rectangle(0, 0, Width - 1, Height - 1);
        using var path = Theme.Round(r, 14);
        using var br = new SolidBrush(Color.FromArgb(225, 22, 10, 44));
        g.FillPath(br, path);
        using var pen = new Pen(Color.FromArgb(150, Theme.Line));
        g.DrawPath(pen, path);
    }
}


// Painel transparente com buffer duplo (contêiner das páginas).
sealed class Pane : Panel
{
    public Pane()
    {
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Color.Transparent;
    }
}

// Aba de navegação (SERVIDORES / FAVORITOS / CONFIGURAÇÕES) com sublinhado neon.
sealed class NavTab : Control
{
    bool _hover;
    public bool Selected { get; set; }

    public NavTab()
    {
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.SupportsTransparentBackColor | ControlStyles.Selectable, true);
        BackColor = Color.Transparent;
        Cursor = Cursors.Hand;
        TabStop = false;
        Height = 40;
    }

    public void FitWidth()
    {
        using var f = new Font("Segoe UI", 10.5f, FontStyle.Bold);
        Width = TextRenderer.MeasureText(Text.ToUpperInvariant(), f).Width + 32;
    }

    protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
    protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using var f = new Font("Segoe UI", 10.5f, FontStyle.Bold);
        var color = Selected ? Theme.Teal : _hover ? Theme.Text : Theme.Muted;
        TextRenderer.DrawText(g, Text.ToUpperInvariant(), f, new Rectangle(0, 0, Width, Height - 4), color,
            TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        if (Selected)
        {
            using var glow = new Pen(Color.FromArgb(80, Theme.Pink), 6);
            g.DrawLine(glow, 14, Height - 4, Width - 14, Height - 4);
            using var br = new LinearGradientBrush(new Rectangle(14, Height - 6, Math.Max(Width - 28, 2), 4), Theme.Pink, Theme.Teal, 0f);
            using var pen = new Pen(br, 3);
            g.DrawLine(pen, 14, Height - 4, Width - 14, Height - 4);
        }
    }
}
