namespace Leonida.Launcher;

static class Program
{
    [STAThread]
    static void Main()
    {
        using var mutex = new Mutex(true, "LeonidaVIOnline.Launcher", out bool first);
        if (!first) return; // já está aberto
        ApplicationConfiguration.Initialize();
        Application.Run(new MainForm());
    }
}
