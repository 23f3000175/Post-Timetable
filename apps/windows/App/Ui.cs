using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using PostTimetable.Core;

namespace PostTimetable;

/// <summary>Short ways to build the same few pieces of interface.</summary>
static class Ui
{
    public static readonly FontFamily Font = new(new Uri("pack://application:,,,/"), "./Assets/#Barlow, Segoe UI, Nirmala UI, Segoe UI Emoji");
    public static Style Style(string key) => (Style)Application.Current.FindResource(key);

    public static T Color<T>(this T e, DependencyProperty p, string key) where T : FrameworkElement { e.SetResourceReference(p, key); return e; }
    public static T At<T>(this T e, double l = 0, double t = 0, double r = 0, double b = 0) where T : FrameworkElement { e.Margin = new Thickness(l, t, r, b); return e; }
    public static T Cell<T>(this T e, int row = 0, int col = 0, int cols = 1) where T : UIElement { Grid.SetRow(e, row); Grid.SetColumn(e, col); Grid.SetColumnSpan(e, cols); return e; }
    public static T Named<T>(this T e, string name) where T : DependencyObject { AutomationProperties.SetName(e, name); return e; }
    public static T Tip<T>(this T e, string? tip) where T : FrameworkElement { if (!string.IsNullOrEmpty(tip)) e.ToolTip = tip; return e; }

    public static TextBlock Text(string s, double size = 15, FontWeight? weight = null, string color = "Ink", bool wrap = true) =>
        new TextBlock { Text = s, FontSize = size, FontWeight = weight ?? FontWeights.Normal, TextWrapping = wrap ? TextWrapping.Wrap : TextWrapping.NoWrap, TextTrimming = wrap ? TextTrimming.None : TextTrimming.CharacterEllipsis }.Color(TextBlock.ForegroundProperty, color);
    public static TextBlock Bold(string s, double size = 15, string color = "Ink", bool wrap = true) => Text(s, size, FontWeights.SemiBold, color, wrap);

    /// <summary>Text where the parts between * are bold.</summary>
    public static TextBlock Rich(string s, string color = "Ink", double size = 15)
    {
        var t = Text("", size, color: color);
        var bold = false;
        foreach (var part in s.Split('*')) { if (part.Length > 0) t.Inlines.Add(new Run(part) { FontWeight = bold ? FontWeights.SemiBold : FontWeights.Normal }); bold = !bold; }
        return t;
    }

    public static Button Btn(string text, Action click, string style = "Btn")
    {
        var b = new Button { Content = text, Style = Style(style), FontSize = 15 };
        b.Click += (_, _) => click();
        return b;
    }

    public static Button Flat(UIElement content, Action click, string name)
    {
        var b = new Button { Content = content, Style = Style("Flat") };
        b.Click += (_, _) => click();
        return b.Named(name);
    }

    public static StackPanel Col(params UIElement?[] items) { var p = new StackPanel(); foreach (var i in items) if (i is not null) p.Children.Add(i); return p; }
    public static StackPanel Col(double gap, params UIElement?[] items) => Gapped(new StackPanel(), gap, items);
    public static StackPanel Row(double gap, params UIElement?[] items) => Gapped(new StackPanel { Orientation = Orientation.Horizontal }, gap, items);
    static StackPanel Gapped(StackPanel p, double gap, UIElement?[] items)
    {
        foreach (var i in items.OfType<FrameworkElement>())
        {
            if (p.Children.Count > 0) i.Margin = p.Orientation == Orientation.Horizontal ? new Thickness(i.Margin.Left + gap, i.Margin.Top, i.Margin.Right, i.Margin.Bottom) : new Thickness(i.Margin.Left, i.Margin.Top + gap, i.Margin.Right, i.Margin.Bottom);
            p.Children.Add(i);
        }
        return p;
    }
    /// <summary>Buttons side by side that move to the next line when there's no room.</summary>
    public static WrapPanel Wrap(double gap, params UIElement?[] items)
    {
        var p = new WrapPanel { Margin = new Thickness(0, 0, -gap, -gap) };
        foreach (var i in items.OfType<FrameworkElement>()) { i.Margin = new Thickness(0, 0, gap, gap); p.Children.Add(i); }
        return p;
    }

    public static Border Card(UIElement child, string color = "Paper", double radius = 12, Thickness? pad = null) =>
        new Border { Child = child, CornerRadius = new CornerRadius(radius), Padding = pad ?? new Thickness(13, 12, 13, 12) }.Color(Border.BackgroundProperty, color);

    public static Grid Columns(string widths, params UIElement?[] items)
    {
        var g = new Grid();
        foreach (var w in widths.Split(',')) g.ColumnDefinitions.Add(new ColumnDefinition { Width = (GridLength)new GridLengthConverter().ConvertFromInvariantString(w)! });
        for (var i = 0; i < items.Length; i++) if (items[i] is { } e) g.Children.Add(e.Cell(0, i));
        return g;
    }

    public static Border Code(string p, string status = "")
    {
        var (back, ink, edge) = status switch { "posted" => ("Paper", "Good", "Good"), "failed" or "missed" => ("Paper", "Bad", "Bad"), "remind" or "toset" => ("Mark", "MarkInk", "Mark"), _ => ("", "", "") };
        var t = new TextBlock { Text = Platforms.All[p].Code, FontSize = 11.5, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center, Foreground = Brushes.White, LineHeight = 15 };
        var b = new Border { Child = t, CornerRadius = new CornerRadius(5), MinWidth = 24, Height = 18, Padding = new Thickness(4, 0, 4, 0), BorderThickness = new Thickness(1), VerticalAlignment = VerticalAlignment.Center, Background = Theme.Platform(p) };
        if (back.Length > 0) { b.Color(Border.BackgroundProperty, back).Color(Border.BorderBrushProperty, edge); t.Color(TextBlock.ForegroundProperty, ink); }
        if (status == "sending") b.Opacity = 0.55;
        return b.Named(Platforms.Name(p));
    }

    public static StackPanel Codes(IEnumerable<KeyValuePair<string, Target>> targets, bool draft = false)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        foreach (var (p, t) in targets) row.Children.Add(Code(p, draft ? "" : t.Status).At(r: 2));
        return row;
    }

    public static FrameworkElement Picture(string? file, double size, double radius)
    {
        var b = new Border { Width = size, Height = size, CornerRadius = new CornerRadius(radius) }.Color(Border.BackgroundProperty, "Soft");
        if (file is not null && System.IO.File.Exists(file))
            try
            {
                var i = new BitmapImage();
                i.BeginInit(); i.CacheOption = BitmapCacheOption.OnLoad; i.CreateOptions = BitmapCreateOptions.IgnoreImageCache; i.DecodePixelWidth = 200; i.UriSource = new Uri(file); i.EndInit(); i.Freeze();
                b.Background = new ImageBrush(i) { Stretch = Stretch.UniformToFill };
            }
            catch (Exception e) when (e is NotSupportedException or System.IO.IOException or System.IO.FileFormatException or ArgumentException) { }
        return b;
    }

    public static Path Icon(string data) { var p = new Path { Data = Geometry.Parse(data), StrokeThickness = 1.8, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round, Width = 18, Height = 18, Margin = new Thickness(0, 1, 7, 0), VerticalAlignment = VerticalAlignment.Center }; p.SetBinding(Shape.StrokeProperty, new System.Windows.Data.Binding("(TextElement.Foreground)") { RelativeSource = new(System.Windows.Data.RelativeSourceMode.Self) }); return p; }

    public static ComboBox Choose<T>(IEnumerable<(T Value, string Label)> options, T now, Action<T> changed, string name)
    {
        var c = new ComboBox { FontSize = 15 };
        foreach (var (v, l) in options) { c.Items.Add(new ComboBoxItem { Content = l, Tag = v }); if (Equals(v, now)) c.SelectedIndex = c.Items.Count - 1; }
        c.SelectionChanged += (_, _) => { if (c.SelectedItem is ComboBoxItem { Tag: var v }) changed((T)v!); };
        return c.Named(name);
    }

    public static RadioButton Radio(object content, string group, bool on, Action picked)
    {
        var r = new RadioButton { Content = content, GroupName = group, IsChecked = on, FontSize = 15 };
        r.Checked += (_, _) => picked();
        return r;
    }

    public static ScrollViewer Scroll(UIElement content, bool sideways = false) => new() { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = sideways ? ScrollBarVisibility.Auto : ScrollBarVisibility.Disabled, Focusable = false };

    public static void OpenWeb(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var u) || u.Scheme != "https") return;
        System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(u.AbsoluteUri) { UseShellExecute = true });
    }
    public static TextBlock LinkTo(string before, string label, string url, string after = "")
    {
        var t = Text(before);
        var h = new Hyperlink(new Run(label)) { NavigateUri = new Uri(url) };
        h.SetResourceReference(TextElement.ForegroundProperty, "Ink");
        h.RequestNavigate += (_, e) => OpenWeb(e.Uri.AbsoluteUri);
        t.Inlines.Add(h); t.Inlines.Add(new Run(after));
        return t;
    }
}
