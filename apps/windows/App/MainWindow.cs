using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using PostTimetable.Core;

namespace PostTimetable;

/// <summary>The frame: top bar, side panel, page, and the layers on top (editor, late posts, messages).</summary>
sealed partial class MainWindow : Window
{
    public Engine Engine { get; }
    readonly Words _words;
    readonly StackPanel _rail = new();
    readonly Border _page = new() { CornerRadius = new CornerRadius(20), ClipToBounds = true };
    readonly Border _veil = new() { Visibility = Visibility.Collapsed };
    readonly Grid _layer = new() { Visibility = Visibility.Collapsed };
    readonly Border _toast = new() { CornerRadius = new CornerRadius(12), Padding = new Thickness(17, 11, 17, 11), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(0, 0, 0, 30), MaxWidth = 560, Visibility = Visibility.Collapsed };
    readonly DispatcherTimer _toastTimer = new();
    readonly Dictionary<string, RadioButton> _tabs = [];
    readonly Dictionary<string, (double X, double Y)> _scroll = [];
    string _view = "month";
    DateTime _cursor = DateTime.Today;
    Editor? _editor;
    bool _queued;

    Database Db => Engine.Db;
    public event Action? Hidden;

    public MainWindow(Engine engine)
    {
        (Engine, _words) = (engine, new Words(engine));
        Title = "Post Timetable"; Width = 1360; Height = 860; MinWidth = 860; MinHeight = 560; FontFamily = Ui.Font; FontSize = 15; UseLayoutRounding = true;
        Icon = BitmapFrame.Create(new Uri("pack://application:,,,/Assets/app.ico"));
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        this.Color(BackgroundProperty, "Ground").Color(ForegroundProperty, "Ink");
        Language = System.Windows.Markup.XmlLanguage.GetLanguage(System.Globalization.CultureInfo.CurrentCulture.IetfLanguageTag is { Length: > 0 } l ? l : "en-US");

        _page.Color(Border.BackgroundProperty, "Paper"); _veil.Color(Border.BackgroundProperty, "Veil"); _toast.Color(Border.BackgroundProperty, "Ink");
        var rail = new Border { CornerRadius = new CornerRadius(20), Child = Ui.Scroll(_rail), Padding = new Thickness(6, 6, 6, 6) }.Color(Border.BackgroundProperty, "Rail");
        _rail.Margin = new Thickness(14, 14, 12, 14);
        var body = new Grid { Margin = new Thickness(18, 0, 18, 18) };
        body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(280) }); body.ColumnDefinitions.Add(new ColumnDefinition());
        body.Children.Add(rail.Cell(0, 0)); body.Children.Add(_page.At(l: 14).Cell(0, 1));
        var frame = new DockPanel(); var bar = Bar(); DockPanel.SetDock(bar, Dock.Top); frame.Children.Add(bar); frame.Children.Add(body);
        // Keep scrolled content inside the round corners.
        _page.SizeChanged += (_, _) => { if (_page.Child is not null) _page.Clip = new RectangleGeometry(new Rect(_page.RenderSize), 20, 20); };
        _veil.MouseLeftButtonDown += (_, _) => { if (_editor is not null) CloseEditor(); };
        Content = new Grid { Children = { frame, _veil, _layer, _toast } };

        _toastTimer.Tick += (_, _) => { _toastTimer.Stop(); _toast.Visibility = Visibility.Collapsed; };
        var second = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        second.Tick += (_, _) => { if (IsVisible) Countdown(); };
        second.Start();
        var minute = new DispatcherTimer { Interval = TimeSpan.FromMinutes(1) };
        minute.Tick += (_, _) => Refresh();
        minute.Start();
        Engine.Store.Changed += Refresh;
        PreviewKeyDown += (_, e) =>
        {
            // Esc closes an open list or calendar first.
            if (e.Key == Key.Escape && (DatePick.CloseOpen() || ListIsOpen())) return;
            if (e.Key == Key.Escape && _editor is not null) { CloseEditor(); e.Handled = true; }
            else if (e.Key == Key.Escape && _late) { PutOffLate(); e.Handled = true; }
            else if (e.Key == Key.N && Keyboard.Modifiers == ModifierKeys.Control && _editor is null && !_late) { NewPost(); e.Handled = true; }
        };
        Closing += (_, e) => { e.Cancel = true; if (_editor is not null && !CloseEditor()) return; Hide(); Hidden?.Invoke(); };
        IsVisibleChanged += (_, _) => { if (IsVisible) Draw(); };
        Draw();
    }

    static bool ListIsOpen()
    {
        for (var d = Keyboard.FocusedElement as DependencyObject; d is not null; d = (d as FrameworkElement)?.TemplatedParent ?? LogicalTreeHelper.GetParent(d) ?? (d is Visual ? VisualTreeHelper.GetParent(d) : null))
            if (d is ComboBox { IsDropDownOpen: true }) return true;
        return false;
    }

    public void Bring() { Show(); if (WindowState == WindowState.Minimized) WindowState = WindowState.Normal; Activate(); }
    public bool Sure(string question) => MessageBox.Show(this, question, "Post Timetable", MessageBoxButton.OKCancel, MessageBoxImage.Question) == MessageBoxResult.OK;

    Grid Bar()
    {
        RadioButton Tab(string view, object content, string style)
        {
            var b = new RadioButton { Content = content, Style = Ui.Style(style), GroupName = "view", FontSize = 15 };
            b.Click += (_, _) => Go(view);
            return _tabs[view] = b;
        }
        static StackPanel Icon(string data, string label) => Ui.Row(0, Ui.Icon(data), new TextBlock { Text = label, VerticalAlignment = VerticalAlignment.Center });
        var seg = Ui.Card(Ui.Row(0, Tab("month", "Month", "Seg"), Tab("week", "Week", "Seg"), Tab("day", "Day", "Seg")), pad: new Thickness(4));
        seg.HorizontalAlignment = HorizontalAlignment.Left;
        var tools = Ui.Row(0,
            Tab("list", Icon("M7,5 L17,5 M7,10 L17,10 M7,15 L17,15 M3,5 L3.01,5 M3,10 L3.01,10 M3,15 L3.01,15", "List"), "Tool").Named("List"),
            Tab("accounts", Icon("M10,3.8 A3.2,3.2 0 1 1 9.99,3.8 M3.8,17 C4.5,13.8 6.9,12.2 10,12.2 C13.1,12.2 15.500,13.8 16.2,17", "Accounts"), "Tool").Named("Accounts"),
            Tab("settings", Icon("M3,6 L11,6 M15,6 L17,6 M3,14 L5,14 M9,14 L17,14 M13,4 A2,2 0 1 1 12.99,4 M7,12 A2,2 0 1 1 6.99,12", "Settings"), "Tool").Named("Settings"));
        var title = Ui.Text("Post Timetable", 21, FontWeights.Bold, wrap: false).At(l: 6); title.VerticalAlignment = VerticalAlignment.Center;
        return Ui.Columns("294,*,auto,auto", title, seg, tools.At(r: 12), Ui.Btn("New post", () => NewPost(), "BtnNew")).At(18, 14, 18, 14);
    }

    void Go(string view)
    {
        if (_view != view) { _scroll.Remove(view); if (view != "accounts") _forms.Clear(); }
        (_view, _custom) = (view, false);
        Draw();
    }

    /// <summary>Redraws once, however many things changed.</summary>
    void Refresh()
    {
        if (_queued || !IsVisible) return;
        _queued = true;
        Dispatcher.BeginInvoke(() => { _queued = false; Draw(true); }, DispatcherPriority.Background);
    }

    void Draw(bool background = false)
    {
        if (_dragging) return;
        _tabs[_view].IsChecked = true;
        DrawRail();
        var typing = background && ((_view == "accounts" && _forms.Any(f => f())) || (_view == "settings" && _custom));
        if (!typing)
        {
            var old = Find<ScrollViewer>(_page, "main");
            if (old is not null && old.Tag as string is { } was) _scroll[was] = (old.HorizontalOffset, old.VerticalOffset);
            var focus = background ? (Keyboard.FocusedElement as FrameworkElement)?.Uid : null;
            var content = _view switch { "month" => Month(), "week" => Week(), "day" => Day(), "list" => List(), "accounts" => Accounts(), _ => SettingsPage() };
            _page.Child = content;
            if (Find<ScrollViewer>(_page, "main") is { } now)
            {
                now.Tag = _view;
                if (_scroll.TryGetValue(_view, out var at)) { now.ScrollToHorizontalOffset(at.X); now.ScrollToVerticalOffset(at.Y); }
                else if (_startAt is { } y) now.ScrollToVerticalOffset(y);
            }
            _startAt = null;
            if (!string.IsNullOrEmpty(focus)) Find<FrameworkElement>(_page, null, e => e.Uid == focus)?.Focus();
        }
        _editor?.Update();
        AskLate();
        Title = Todo().Count() is var n and > 0 ? $"({n}) Post Timetable" : "Post Timetable";
    }
    double? _startAt;

    static T? Find<T>(DependencyObject? root, string? name, Func<T, bool>? ok = null) where T : FrameworkElement
    {
        if (root is null) return null;
        if (root is T t && (name is null || t.Name == name) && (ok is null || ok(t))) return t;
        foreach (var c in LogicalTreeHelper.GetChildren(root).OfType<DependencyObject>()) if (Find(c, name, ok) is { } hit) return hit;
        return null;
    }
    static ScrollViewer Page(UIElement content, bool sideways = false) { var s = Ui.Scroll(content, sideways); s.Name = "main"; return s; }

    // ---------- messages ----------
    public void Toast(string text, bool bad = false, Action? undo = null)
    {
        var t = Ui.Text(text, color: "Paper");
        t.MaxWidth = _editor is null ? 460 : Math.Clamp(ActualWidth - 760, 160, 460);
        _toast.Color(Border.BackgroundProperty, bad ? "Bad" : "Ink");
        var link = undo is null ? null : Ui.Btn("Undo", () => { _toast.Visibility = Visibility.Collapsed; undo(); }, "Link").Color(ForegroundProperty, "Paper");
        _toast.Child = Ui.Row(16, t, link);
        // Beside the editor, not on its buttons.
        _toast.HorizontalAlignment = _editor is null ? HorizontalAlignment.Center : HorizontalAlignment.Left;
        _toast.Margin = new Thickness(_editor is null ? 0 : 24, 0, 0, _view == "list" && _picked.Count > 0 ? 100 : 30);
        _toast.Visibility = Visibility.Visible;
        System.Windows.Automation.AutomationProperties.SetLiveSetting(t, System.Windows.Automation.AutomationLiveSetting.Polite);
        _toastTimer.Stop();
        _toastTimer.Interval = TimeSpan.FromSeconds(bad || undo is not null ? 8 : 4);
        _toastTimer.Start();
    }

    /// <summary>Does something the user asked for, and says why if it can't.</summary>
    public async void Try(Func<Task> act)
    {
        try { await act(); }
        catch (UserError e) { Toast(e.Message, bad: true); }
    }
    public void Try(Action act) => Try(() => { act(); return System.Threading.Tasks.Task.CompletedTask; });

    // ---------- layers ----------
    void Open(UIElement content)
    {
        _layer.Children.Clear(); _layer.Children.Add(content);
        _layer.Visibility = _veil.Visibility = Visibility.Visible;
        KeyboardNavigation.SetTabNavigation(_layer, KeyboardNavigationMode.Cycle);
    }
    void Shut() { _layer.Children.Clear(); _layer.Visibility = _veil.Visibility = Visibility.Collapsed; }

    public void NewPost(DateTime? day = null, int? hour = null) { if (_editor is not null) return; if (_late) PutOffLate(); OpenEditor(Editor.Blank(this, day, hour)); }
    public void OpenPost(string id, bool copy = false) { if (Db.Posts.Find(p => p.Id == id) is { } p) OpenEditor(Editor.From(this, p, copy)); }
    void OpenEditor(Editor e) { _toast.Visibility = Visibility.Collapsed; _editor = e; Open(e); e.Ready(); }
    public bool CloseEditor(bool force = false)
    {
        if (_editor is null) return true;
        if (!force && _editor.Changed && !Sure("Close without saving your changes?")) return false;
        _editor = null;
        Shut();
        AskLate();
        return true;
    }
}
