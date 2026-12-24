using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;
using PostTimetable.Core;

namespace PostTimetable;

sealed partial class MainWindow
{
    const double HourHeight = 48;
    bool _dragging;
    Point _press;
    double _grab;

    List<Post> On(DateTime day)
    {
        long from = Clock.From(day.Date), to = Clock.From(day.Date.AddDays(1));
        return [.. Db.Posts.Where(p => !p.Draft && p.At >= from && p.At < to).OrderBy(p => p.At)];
    }

    // ---------- moving posts by dragging ----------
    void Drags(Button chip, Post p)
    {
        if (!Words.Movable(p)) return;
        chip.PreviewMouseLeftButtonDown += (_, e) => { _press = e.GetPosition(this); _grab = e.GetPosition(chip).Y; };
        chip.PreviewMouseMove += (_, e) =>
        {
            if (e.LeftButton != MouseButtonState.Pressed || _dragging || (e.GetPosition(this) - _press).Length < 6) return;
            _dragging = true;
            chip.Opacity = 0.4;
            try { DragDrop.DoDragDrop(chip, new DataObject("PostTimetable.Post", p.Id), DragDropEffects.Move); }
            finally { _dragging = false; chip.Opacity = 1; chip.ReleaseMouseCapture(); Refresh(); }
        };
    }

    /// <param name="when">The new time for a post dropped here.</param>
    void Drops(FrameworkElement zone, Func<DragEventArgs, DateTime, DateTime> when)
    {
        zone.AllowDrop = true;
        var back = zone is Border ? Border.BackgroundProperty : Panel.BackgroundProperty;
        // The usual color is named in Tag.
        void Reset() { if (zone.Tag is string key) zone.SetResourceReference(back, key); else zone.SetValue(back, Brushes.Transparent); }
        zone.DragOver += (_, e) => { var ok = e.Data.GetDataPresent("PostTimetable.Post"); e.Effects = ok ? DragDropEffects.Move : DragDropEffects.None; if (ok) zone.SetResourceReference(back, "Mark2"); e.Handled = true; };
        zone.DragLeave += (_, _) => Reset();
        zone.Drop += (_, e) =>
        {
            Reset();
            if (e.Data.GetData("PostTimetable.Post") is not string id || Db.Posts.Find(p => p.Id == id) is not { } p) return;
            var to = Clock.From(when(e, Clock.Local(p.At)));
            if (to != p.At) Dispatcher.BeginInvoke(() => Move([(id, to)], $"Moved to {Words.Stamp(to)}."));
        };
    }

    void Move(IReadOnlyCollection<(string Id, long When)> moves, string done) => Try(() =>
    {
        List<(string Id, long When)> old = [.. moves.Select(m => (m.Id, Db.Posts.First(p => p.Id == m.Id).At))];
        Engine.Reschedule(moves);
        Toast(done, undo: old.All(o => o.When > Clock.Now) ? () => Try(() => { Engine.Reschedule(old); Toast("Moved back."); }) : null);
    });

    // ---------- shared ----------
    Button Chip(Post p, bool tall = false, bool narrow = false)
    {
        var time = Ui.Bold(Words.Time(p.At), 13.5, wrap: false);
        var title = Ui.Text(_words.TitleOf(p), 13.5, FontWeights.Medium, wrap: false);
        UIElement inside = narrow ? Ui.Col(time, Ui.Codes(p.Ordered()).At(t: 1)) : tall
            ? Ui.Col(Ui.Row(5, time, Ui.Codes(p.Ordered())), title)
            : Ui.Columns("auto,auto,*", time.At(r: 5), Ui.Codes(p.Ordered()).At(r: 3), title);
        var b = Ui.Flat(inside, () => OpenPost(p.Id), $"{Words.Time(p.At)}, {_words.TitleOf(p)}, {_words.Summary(p)}").Tip(_words.TitleOf(p));
        b.Padding = new Thickness(6, 3, 6, 3);
        b.Uid = p.Id;
        if (Words.IsAlert(p)) b.Color(BackgroundProperty, "Bad2"); else if (!p.IsDone) b.Color(BackgroundProperty, "Soft2");
        if (p.IsDone) b.Opacity = 0.75;
        Drags(b, p);
        return b;
    }

    Grid Head(string title, params UIElement?[] extra)
    {
        var steps = _view is "month" or "week" or "day"
            ? Ui.Row(8, Ui.Btn("‹", () => Step(-1)).Named("Earlier"), Ui.Btn("Today", () => { _cursor = DateTime.Today; Draw(); }), Ui.Btn("›", () => Step(1)).Named("Later"))
            : Ui.Row(8, extra);
        steps.VerticalAlignment = VerticalAlignment.Center;
        var t = Ui.Text(title, 26, FontWeights.Bold, wrap: false); t.VerticalAlignment = VerticalAlignment.Center;
        return Ui.Columns("*,auto", t, steps).At(20, 16, 20, 14);
    }
    void Step(int n) { _cursor = _view switch { "day" => _cursor.AddDays(n), "week" => _cursor.AddDays(7 * n), _ => new DateTime(_cursor.Year, _cursor.Month, 1).AddMonths(n) }; Draw(); }
    void OpenDay(DateTime d) { _cursor = d; Go("day"); }

    static DockPanel Stack(UIElement head, UIElement body) { var d = new DockPanel(); DockPanel.SetDock(head, Dock.Top); d.Children.Add(head); d.Children.Add(body); return d; }

    Button DateButton(DateTime d, string text, int count)
    {
        var today = d == DateTime.Today;
        var t = Ui.Text(text, 15, today ? FontWeights.Bold : d < DateTime.Today ? FontWeights.Medium : FontWeights.SemiBold, today ? "MarkInk" : d < DateTime.Today ? "Ink2" : "Ink", false);
        var b = Ui.Flat(t, () => OpenDay(d), $"{Words.Long(d)}, {Words.Posts(count)}");
        if (today) b.Color(BackgroundProperty, "Mark");
        b.HorizontalAlignment = HorizontalAlignment.Left; b.Padding = new Thickness(7, 2, 7, 2);
        return b;
    }

    // ---------- month ----------
    UIElement Month()
    {
        var first = new DateTime(_cursor.Year, _cursor.Month, 1);
        var start = Words.WeekStart(first);
        var weeks = (int)Math.Ceiling((first.AddMonths(1) - start).TotalDays / 7);
        var names = new Border { Child = Ui.Columns("*,*,*,*,*,*,*", [.. Enumerable.Range(0, 7).Select(i => Ui.Bold(start.AddDays(i).ToString("ddd"), color: "Ink2").At(11, 7, 0, 7))]) }.Color(Border.BackgroundProperty, "Soft");
        var grid = new Grid();
        for (var i = 0; i < 7; i++) grid.ColumnDefinitions.Add(new ColumnDefinition());
        for (var i = 0; i < weeks; i++) grid.RowDefinitions.Add(new RowDefinition { MinHeight = 128 });
        for (var i = 0; i < weeks * 7; i++)
        {
            var d = start.AddDays(i);
            var posts = On(d);
            var show = posts.Count > 4 ? 3 : 4;
            var add = Ui.Btn("+", () => NewPost(d), "Flat").Named($"New post on {Words.Long(d)}");
            (add.FontSize, add.Padding, add.HorizontalAlignment, add.Opacity) = (18, new Thickness(8, 0, 8, 2), HorizontalAlignment.Right, 0);
            if (d < DateTime.Today) add.Visibility = Visibility.Hidden;
            add.GotKeyboardFocus += (_, _) => add.Opacity = 1; add.LostKeyboardFocus += (_, _) => add.Opacity = 0;
            List<UIElement> items = [Ui.Columns("*,auto", DateButton(d, d.Day.ToString(), posts.Count), add)];
            items.AddRange(posts.Take(show).Select(p => Chip(p).At(t: 3)));
            if (posts.Count > show) { var more = Ui.Btn($"{posts.Count - show} more", () => OpenDay(d), "Link").At(7, 3); more.HorizontalAlignment = HorizontalAlignment.Left; items.Add(more); }
            var cell = new Border { Child = Ui.Col([.. items]), Padding = new Thickness(5), BorderThickness = new Thickness(0, 0, i % 7 < 6 ? 1 : 0, i / 7 < weeks - 1 ? 1 : 0), Tag = d.Month == first.Month ? "Paper" : "Soft" }
                .Color(Border.BorderBrushProperty, "Line").Color(Border.BackgroundProperty, d.Month == first.Month ? "Paper" : "Soft").Cell(i / 7, i % 7);
            cell.MouseEnter += (_, _) => add.Opacity = 1; cell.MouseLeave += (_, _) => add.Opacity = 0;
            Drops(cell, (_, t) => d + t.TimeOfDay);
            grid.Children.Add(cell);
        }
        var scroll = Page(grid);
        grid.SetBinding(MinHeightProperty, new Binding(nameof(ScrollViewer.ViewportHeight)) { Source = scroll });
        return Stack(Ui.Col(Head(first.ToString("MMMM yyyy")), names), scroll);
    }

    // ---------- week ----------
    UIElement Week()
    {
        var start = Words.WeekStart(_cursor);
        var end = start.AddDays(6);
        const string columns = "62,*,*,*,*,*,*,*";
        var names = new Border { Child = Ui.Columns(columns, [null, .. Enumerable.Range(0, 7).Select(i => { var d = start.AddDays(i); var n = On(d).Count; return Ui.Row(5, DateButton(d, d.ToString("ddd d"), n), n > 0 ? Ui.Text(n.ToString(), 14, color: "Ink2").At(t: 2) : null).At(4, 5, 0, 5); })]), Padding = new Thickness(0, 0, 11, 0) }.Color(Border.BackgroundProperty, "Soft");
        var grid = Ui.Columns(columns);
        grid.Height = 24 * HourHeight;
        var hours = new Canvas();
        for (var h = 1; h < 24; h++) { var t = Ui.Text(Words.Hour(h), 13, FontWeights.Medium, "Ink2", false); t.Width = 54; t.TextAlignment = TextAlignment.Right; Canvas.SetTop(t, h * HourHeight - 9); hours.Children.Add(t); }
        grid.Children.Add(hours);
        for (var h = 1; h < 24; h++) grid.Children.Add(new Rectangle { Height = 1, VerticalAlignment = VerticalAlignment.Top, IsHitTestVisible = false }.At(t: h * HourHeight).Color(Shape.FillProperty, "Line").Cell(0, 1, 7));
        for (var i = 0; i < 7; i++)
        {
            var d = start.AddDays(i);
            var column = new Grid { Background = Brushes.Transparent };
            // Posts closer than an hour share the width.
            List<List<Post>> groups = [];
            foreach (var p in On(d)) if (groups.Count > 0 && p.At - groups[^1][^1].At < 55 * Clock.Minute) groups[^1].Add(p); else groups.Add([p]);
            foreach (var g in groups)
            {
                var side = new Grid { VerticalAlignment = VerticalAlignment.Top };
                foreach (var (p, n) in g.Select((p, n) => (p, n)))
                {
                    side.ColumnDefinitions.Add(new ColumnDefinition());
                    var c = Chip(p, tall: true, narrow: g.Count > 1); c.Height = 44; c.VerticalAlignment = VerticalAlignment.Top;
                    side.Children.Add(c.At(1, Math.Min(Clock.Local(p.At).TimeOfDay.TotalHours * HourHeight, 24 * HourHeight - 44), 1).Cell(0, n));
                }
                column.Children.Add(side);
            }
            if (d == DateTime.Today)
            {
                var y = DateTime.Now.TimeOfDay.TotalHours * HourHeight;
                column.Children.Add(new Rectangle { Height = 3, VerticalAlignment = VerticalAlignment.Top, IsHitTestVisible = false }.At(t: y).Color(Shape.FillProperty, "Mark"));
                column.Children.Add(new Ellipse { Width = 13, Height = 13, VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left, IsHitTestVisible = false }.At(-6, y - 5).Color(Shape.FillProperty, "Mark"));
            }
            Drops(column, (e, _) => d.AddMinutes(Math.Clamp(Math.Round((e.GetPosition(column).Y - _grab) / HourHeight * 4) * 15, 0, 1425)));
            grid.Children.Add(new Border { Child = column, BorderThickness = new Thickness(1, 0, 0, 0) }.Color(Border.BorderBrushProperty, "Line").Cell(0, i + 1));
        }
        _startAt = Math.Max(0, (DateTime.Now.Hour - 2) * HourHeight);
        var scroll = Page(grid); scroll.VerticalScrollBarVisibility = ScrollBarVisibility.Visible;
        return Stack(Ui.Col(Head($"{start:d MMM} to {end:d MMM yyyy}"), names), scroll);
    }

    // ---------- one day, hour by hour ----------
    UIElement Day()
    {
        var d = _cursor.Date;
        var now = DateTime.Now;
        var posts = On(d);
        var start = Words.WeekStart(d);
        var strip = new Grid { Margin = new Thickness(17, 0, 17, 0) };
        for (var i = 0; i < 7; i++)
        {
            strip.ColumnDefinitions.Add(new ColumnDefinition());
            var x = start.AddDays(i);
            var n = On(x);
            var bad = n.Any(Words.NeedsYou);
            var name = Ui.Bold(x.ToString("ddd d"), color: x == DateTime.Today ? "MarkInk" : "Ink", wrap: false);
            var label = new Border { Child = name, CornerRadius = new CornerRadius(8), HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(x == DateTime.Today ? 7 : 0, 1, x == DateTime.Today ? 7 : 0, 1) };
            if (x == DateTime.Today) label.Color(Border.BackgroundProperty, "Mark");
            var b = Ui.Flat(Ui.Col(label, Ui.Text(n.Count > 0 ? Words.Posts(n.Count) : "None", 14, bad ? FontWeights.SemiBold : null, bad ? "Bad" : "Ink2")), () => OpenDay(x), $"{Words.Long(x)}, {Words.Posts(n.Count)}{(bad ? ", needs you" : "")}");
            b.Padding = new Thickness(10, 7, 10, 7);
            var box = new Border { Child = b, CornerRadius = new CornerRadius(12), BorderThickness = new Thickness(1.5), Margin = new Thickness(3, 0, 3, 0), Tag = x == d ? "Paper" : "Soft" }.Color(Border.BackgroundProperty, x == d ? "Paper" : "Soft").Color(Border.BorderBrushProperty, x == d ? "Go" : "Soft").Cell(0, i);
            Drops(box, (_, t) => x + t.TimeOfDay);
            strip.Children.Add(box);
        }
        var tally = posts.Count > 0 ? Ui.Rich($"*{Words.Posts(posts.Count)}*  {Words.Tally(posts)}") : Ui.Text("No posts on this day. Pick an hour to add one.");
        var rows = new StackPanel { Margin = new Thickness(0, 0, 0, 30) };
        for (var hour = 0; hour < 24; hour++)
        {
            var h = hour;
            var at = d.AddHours(h);
            var mine = posts.Where(p => Clock.Local(p.At).Hour == h).ToList();
            bool past = at.AddHours(1) <= now, current = d == now.Date && now.Hour == h;
            var label = new Border { Child = Ui.Text(Words.Hour(h), 15, past ? FontWeights.Medium : FontWeights.SemiBold, current ? "MarkInk" : past ? "Ink2" : "Ink", false), CornerRadius = new CornerRadius(8), Padding = new Thickness(8, 1, 8, 1), HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 9, 6, 0) };
            if (current) label.Color(Border.BackgroundProperty, "Mark");
            var list = new StackPanel { Margin = new Thickness(8, 4, 0, 4) };
            foreach (var p in mine)
            {
                var say = _words.Summary(p);
                var state = Ui.Text(say, 14, color: Words.IsAlert(p) ? "Bad" : p.IsDone ? "Good" : "Ink2", wrap: false); state.MaxWidth = 340;
                var time = Ui.Bold(Words.Time(p.At), wrap: false); time.MinWidth = 72;
                var pic = p.Media.Count > 0 && Db.Media.TryGetValue(p.Media[0], out var m) && m.Thumb ? Ui.Picture(Engine.Store.ThumbOf(m.Id), 32, 8).At(r: 10) : null;
                foreach (var t in new[] { time, state }) t.VerticalAlignment = VerticalAlignment.Center;
                var title = Ui.Text(_words.TitleOf(p), wrap: false).At(l: 6, r: 12); title.VerticalAlignment = VerticalAlignment.Center;
                var chip = Ui.Flat(Ui.Columns("auto,auto,auto,*,auto", time, Ui.Codes(p.Ordered()), pic?.At(l: 8), title, state), () => OpenPost(p.Id), $"{Words.Time(p.At)}, {_words.TitleOf(p)}, {say}").Tip(say).At(b: 4);
                chip.Padding = new Thickness(12, 6, 12, 6); chip.Uid = p.Id;
                chip.Color(BackgroundProperty, Words.IsAlert(p) ? "Bad2" : current || p.IsDone ? "Paper" : "Soft2");
                Drags(chip, p);
                list.Children.Add(chip);
            }
            var add = Ui.Btn(mine.Count > 0 ? "+" : "Add a post", () => NewPost(d, h), "Flat").Named($"New post at {Words.Hour(h)}");
            (add.Opacity, add.Padding, add.HorizontalContentAlignment) = (0, new Thickness(12, 5, 12, 5), HorizontalAlignment.Left);
            add.Color(ForegroundProperty, "Ink2");
            add.GotKeyboardFocus += (_, _) => add.Opacity = 1; add.LostKeyboardFocus += (_, _) => add.Opacity = 0;
            if (mine.Count == 0 && !past) list.Children.Add(add);
            var count = Ui.Row(4, mine.Count > 0 ? Ui.Text(Words.Posts(mine.Count), 14, color: "Ink2").At(t: 9) : null, mine.Count > 0 && !past ? add : null).At(12);
            var middle = new Border { Child = list, BorderThickness = new Thickness(1, 0, 0, 0) }.Color(Border.BorderBrushProperty, "Line");
            var row = new Border { Child = Ui.Columns("82,*,112", label, middle, count), BorderThickness = new Thickness(0, 1, 0, 0), MinHeight = 41, Tag = current ? "Mark2" : "Paper" }.Color(Border.BorderBrushProperty, "Line").Color(Border.BackgroundProperty, current ? "Mark2" : "Paper");
            row.MouseEnter += (_, _) => add.Opacity = 1; row.MouseLeave += (_, _) => add.Opacity = 0;
            Drops(row, (_, t) => d.AddHours(h).AddMinutes(t.Minute));
            rows.Children.Add(row);
        }
        _startAt = d == now.Date ? Math.Max(0, (now.Hour - 4) * 41) : 0;
        return Stack(Ui.Col(Head(Words.Long(d)), strip, tally.At(22, 14, 22, 12)), Page(rows));
    }
}
