using System.Windows;
using System.Windows.Controls;
using PostTimetable.Core;

namespace PostTimetable;

/// <summary>Alerts in the corner of the screen. They stay until they're answered.</summary>
sealed class AlertStack(Engine engine, MainWindow window) : IAlertView
{
    readonly Dictionary<AlertKind, Window> _open = [];

    public void Close(AlertKind kind) { if (_open.Remove(kind, out var w)) { w.Close(); Arrange(); } }

    public void Show(Alert a)
    {
        Close(a.Kind);
        // The window asks about late posts itself when it's in front.
        if (a.Kind == AlertKind.Missed && window.IsActive) return;
        var buttons = a.Buttons.Select((b, i) => Ui.Btn(b.Label, () => { Close(a.Kind); if (b.Key == "post") engine.PostLate(a.PostIds); else window.Bring(); }, i == 0 ? "BtnGo" : "Btn")).ToArray<UIElement?>();
        var close = Ui.Btn("×", () => Close(a.Kind), "Flat").Named("Close alert"); close.FontSize = 20; close.Padding = new Thickness(8, 0, 8, 2); close.VerticalAlignment = VerticalAlignment.Top;
        Add(a.Kind, Ui.Col(Ui.Columns("*,auto", Ui.Bold(a.Title, 16), close), Ui.Text(a.Body, color: "Ink2").At(t: 2), Ui.Wrap(8, buttons).At(t: 12)));
        System.Media.SystemSounds.Asterisk.Play();
    }

    public void Test()
    {
        const AlertKind kind = (AlertKind)99;
        Close(kind);
        Add(kind, Ui.Col(Ui.Bold("Alerts are working", 16), Ui.Text("Late posts and reminders show up here.", color: "Ink2").At(t: 2), Ui.Wrap(8, Ui.Btn("OK", () => Close(kind), "BtnGo")).At(t: 12)));
    }

    void Add(AlertKind kind, UIElement content)
    {
        var card = new Border { Child = content, Padding = new Thickness(18, 14, 14, 16), BorderThickness = new Thickness(2) }.Color(Border.BackgroundProperty, "Paper").Color(Border.BorderBrushProperty, "Mark");
        var w = new Window { Title = "Post Timetable alert", Content = card, WindowStyle = WindowStyle.None, Topmost = true, ShowInTaskbar = false, ShowActivated = false, ResizeMode = ResizeMode.NoResize, Width = 360, FontFamily = Ui.Font, FontSize = 15, WindowStartupLocation = WindowStartupLocation.Manual };
        w.Color(Control.BackgroundProperty, "Paper");
        w.SourceInitialized += (_, _) => Native.DressAlert(w);
        // Know the size and place before it appears.
        System.Windows.Documents.TextElement.SetFontFamily(card, Ui.Font);
        card.Measure(new Size(360, double.PositiveInfinity));
        w.Height = Math.Ceiling(card.DesiredSize.Height);
        _open[kind] = w;
        Arrange();
        w.Show();
    }

    void Arrange()
    {
        var area = SystemParameters.WorkArea;
        var y = area.Bottom - 16;
        foreach (var w in _open.Values) { y -= w.Height; w.Left = area.Right - w.Width - 16; w.Top = y; y -= 10; }
    }
}
