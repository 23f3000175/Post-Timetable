using System.IO;
using System.Windows;
using System.Windows.Threading;
using Microsoft.Win32;
using PostTimetable.Core;
using Forms = System.Windows.Forms;

namespace PostTimetable;

public partial class App : Application
{
    Mutex? _only;
    EventWaitHandle? _wake, _leave;
    Forms.NotifyIcon? _tray;
    MainWindow? _window;
    string _log = "";
    bool _awake, _toldAboutTray;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        // For computers with troublesome graphics drivers.
        if (e.Args.Contains("--software")) System.Windows.Media.RenderOptions.ProcessRenderMode = System.Windows.Interop.RenderMode.SoftwareOnly;
        var data = e.Args.SkipWhile(a => a != "--data").Skip(1).FirstOrDefault() ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "PostTimetable");
        data = Path.GetFullPath(data);
        // One copy per data folder. A second start brings the first one to the front.
        var id = "PostTimetable-" + Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(data.ToUpperInvariant())))[..16];
        _only = new Mutex(true, @"Local\" + id, out var first);
        _wake = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\" + id + "-show");
        // The installer asks a running copy to close before it changes the files.
        _leave = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\" + id + "-quit");
        var quit = e.Args.Contains("--quit");
        if (!first || quit) { if (!first) (quit ? _leave : _wake).Set(); Shutdown(); return; }

        _log = Path.Combine(data, "log.txt");
        DispatcherUnhandledException += (_, x) => { Note(x.Exception); x.Handled = true; _window?.Toast(x.Exception is UserError ? x.Exception.Message : "Something went wrong. The details are in log.txt in the app's data folder.", bad: true); };
        TaskScheduler.UnobservedTaskException += (_, x) => { Note(x.Exception); x.SetObserved(); };

        Store store;
        try { store = new Store(data, new WindowsVault()); }
        catch (Exception x) when (x is UserError or IOException or UnauthorizedAccessException) { MessageBox.Show(x.Message, "Post Timetable", MessageBoxButton.OK, MessageBoxImage.Error); Shutdown(); return; }
        Theme.Apply(store.Db.Settings.Theme);
        var engine = new Engine(store);
        _window = new MainWindow(engine);
        var stack = new AlertStack(engine, _window);
        _window.TestAlert = stack.Test;
        _window.Activated += (_, _) => stack.Close(AlertKind.Missed); // the window asks by itself
        var alerts = new Alerts(engine, stack);
        engine.Ticked += () => { alerts.Update(); StayAwake(engine.Db.Posts.Any(p => p.IsBusy)); };

        _tray = new Forms.NotifyIcon { Text = "Post Timetable", Icon = new System.Drawing.Icon(GetResourceStream(new Uri("Assets/app.ico", UriKind.Relative)).Stream, Forms.SystemInformation.SmallIconSize), Visible = true, ContextMenuStrip = new Forms.ContextMenuStrip() };
        _tray.ContextMenuStrip.Items.Add("Open Post Timetable", null, (_, _) => _window.Bring());
        _tray.ContextMenuStrip.Items.Add("New post", null, (_, _) => { _window.Bring(); _window.NewPost(); });
        _tray.ContextMenuStrip.Items.Add("Quit", null, (_, _) => Quit());
        _tray.MouseClick += (_, m) => { if (m.Button == Forms.MouseButtons.Left) _window.Bring(); };
        _window.Hidden += () =>
        {
            if (_toldAboutTray) return;
            _toldAboutTray = true;
            _tray.ShowBalloonTip(6000, "Still running", "Post Timetable keeps running here so your posts go out. Right-click this icon to quit.", Forms.ToolTipIcon.None);
        };

        ThreadPool.RegisterWaitForSingleObject(_wake, (_, _) => Dispatcher.BeginInvoke(_window.Bring), null, -1, false);
        ThreadPool.RegisterWaitForSingleObject(_leave, (_, _) => Dispatcher.BeginInvoke(() => { if (!engine.Db.Posts.Any(p => p.IsBusy)) Quit(); }), null, -1, false);
        engine.Start();
        Every(5, engine.Tick);
        Every(60, engine.Housekeeping);
        // Don't wait for the next check after waking up or reconnecting.
        SystemEvents.PowerModeChanged += (_, p) => { if (p.Mode == PowerModes.Resume) Dispatcher.BeginInvoke(engine.Tick); };
        System.Net.NetworkInformation.NetworkChange.NetworkAvailabilityChanged += (_, _) => Dispatcher.BeginInvoke(engine.Tick);
        if (!e.Args.Contains("--background")) _window.Bring();
    }

    static void Every(int seconds, Action a) { var t = new DispatcherTimer { Interval = TimeSpan.FromSeconds(seconds) }; t.Tick += (_, _) => a(); t.Start(); }
    void StayAwake(bool on) { if (_awake != on) Native.StayAwake(_awake = on); }

    void Note(Exception e)
    {
        if (e is UserError) return;
        try { if (File.Exists(_log) && new FileInfo(_log).Length > 500_000) File.Delete(_log); File.AppendAllText(_log, $"{DateTime.Now:s} {e}\n\n"); } catch (IOException) { }
    }

    void Quit()
    {
        if (_window!.Engine.Db.Posts.Any(p => p.IsBusy) && !_window.Sure("A post is being sent right now. If you quit, it may not finish. Quit anyway?")) return;
        _tray!.Visible = false;
        _tray.Dispose();
        Shutdown();
    }
}
