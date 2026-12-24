using System.Windows;
using System.Windows.Controls;
using PostTimetable.Core;

namespace PostTimetable;

sealed partial class MainWindow
{
    string _filter = "coming";
    readonly HashSet<string> _picked = [];
    int _dir = 1, _unit; // later or earlier; days, hours, weeks
    string _amount = "1";

    UIElement List()
    {
        IEnumerable<Post> all = Db.Posts.Where(p => !p.Draft);
        var posts = _filter switch
        {
            "problems" => all.Where(Words.IsAlert).OrderBy(p => p.At),
            "posted" => all.Where(p => p.IsDone).OrderByDescending(p => p.At),
            _ => all.Where(p => !p.IsDone && !Words.IsAlert(p)).OrderBy(p => p.At),
        };
        var shown = posts.ToList();
        _picked.RemoveWhere(id => !shown.Any(p => p.Id == id && Words.Movable(p)));

        Button Filter(string id, string label) => Ui.Btn(label, () => { _filter = id; _picked.Clear(); _scroll.Remove("list"); Draw(); }, _filter == id ? "BtnGo" : "Btn");
        var pickAll = _picked.Count == 0 && shown.Any(Words.Movable) ? Ui.Btn("Select all", () => { foreach (var p in shown.Where(Words.Movable)) _picked.Add(p.Id); Draw(); }) : null;
        var head = Head(_filter switch { "problems" => "Not sent", "posted" => "Posted", _ => "Coming up" }, Filter("coming", "Coming up"), Filter("problems", "Not sent"), Filter("posted", "Posted"), pickAll);
        if (shown.Count == 0)
        {
            var empty = Ui.Text(_filter switch { "problems" => "Everything went out as planned.", "posted" => "Posts show up here once they have gone out.", _ => "Nothing is scheduled. Write a post, pick a time, and it shows up here." });
            var add = _filter == "coming" ? Ui.Btn("New post", () => NewPost(), "BtnGo").At(t: 14) : null;
            if (add is not null) add.HorizontalAlignment = HorizontalAlignment.Left;
            return Stack(head, Ui.Col(empty, add).At(20, 26, 20));
        }

        var rows = new StackPanel { MaxWidth = 980, HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(20, 0, 20, 40) };
        DateTime? day = null;
        foreach (var p in shown)
        {
            var at = Clock.Local(p.At).Date;
            if (day != at) { day = at; rows.Children.Add(Ui.Bold(Words.Long(at), 17).At(0, 20, 0, 4)); }
            CheckBox? pick = null;
            if (Words.Movable(p))
            {
                pick = new CheckBox { IsChecked = _picked.Contains(p.Id), VerticalAlignment = VerticalAlignment.Center, Uid = "pick" + p.Id }.Named($"Select {_words.TitleOf(p)}");
                pick.Click += (_, _) => { if (!_picked.Remove(p.Id)) _picked.Add(p.Id); Draw(true); };
            }
            var say = _words.Summary(p);
            var state = Ui.Text(say, 14, color: Words.IsAlert(p) ? "Bad" : p.IsDone ? "Good" : "Ink2", wrap: false).Tip(say); state.MaxWidth = 340;
            var time = Ui.Bold(Words.Time(p.At), wrap: false);
            var pic = p.Media.Count > 0 && Db.Media.TryGetValue(p.Media[0], out var m) && m.Thumb ? Ui.Picture(Engine.Store.ThumbOf(m.Id), 46, 9) : null;
            var open = Ui.Flat(Ui.Text(_words.TitleOf(p), wrap: false), () => OpenPost(p.Id), _words.TitleOf(p)); open.Uid = p.Id;
            foreach (var t in new FrameworkElement[] { time, state, open }) t.VerticalAlignment = VerticalAlignment.Center;
            rows.Children.Add(new Border { Child = Ui.Columns("34,88,116,58,*,auto", pick, time, Ui.Codes(p.Ordered()), pic, open, state.At(l: 12)), BorderThickness = new Thickness(0, 1, 0, 0), Padding = new Thickness(0, 7, 0, 7) }.Color(Border.BorderBrushProperty, "Line"));
        }
        var body = new DockPanel();
        if (_picked.Count > 0) { var bulk = Bulk(); DockPanel.SetDock(bulk, Dock.Bottom); body.Children.Add(bulk); }
        body.Children.Add(Page(rows));
        return Stack(head, body);
    }

    Border Bulk()
    {
        TextBlock T(string s) { var t = Ui.Text(s, color: "GoInk"); t.VerticalAlignment = VerticalAlignment.Center; return t; }
        var amount = new TextBox { Text = _amount, Width = 64, FontSize = 15, Uid = "amount" }.Named("Amount");
        amount.TextChanged += (_, _) => _amount = amount.Text;
        var count = T($"{_picked.Count} selected"); count.FontWeight = FontWeights.SemiBold;
        var row = Ui.Row(10, count, T("Move"),
            Ui.Choose([(1, "later"), (-1, "earlier")], _dir, v => _dir = v, "Direction"), T("by"), amount,
            Ui.Choose([(0, "days"), (1, "hours"), (2, "weeks")], _unit, v => _unit = v, "Unit"),
            Ui.Btn("Move", MovePicked, "BtnNew"));
        var clear = Ui.Btn("Clear selection", () => { _picked.Clear(); Draw(); }, "Link").Color(ForegroundProperty, "GoInk"); clear.VerticalAlignment = VerticalAlignment.Center;
        return new Border { Child = Ui.Columns("*,auto", row, clear), Padding = new Thickness(20, 12, 20, 12) }.Color(Border.BackgroundProperty, "Go");
    }

    void MovePicked()
    {
        if (!int.TryParse(_amount, out var n) || n is < 1 or > 999) { Toast("Enter a number from 1 to 999.", bad: true); return; }
        n *= _dir;
        List<(string, long)> moves = [.. _picked.Select(id =>
        {
            var d = Clock.Local(Db.Posts.First(p => p.Id == id).At);
            return (id, _unit == 1 ? Db.Posts.First(p => p.Id == id).At + n * Clock.Hour : Clock.From(d.AddDays(_unit == 2 ? n * 7 : n)));
        })];
        if (moves.Any(m => m.Item2 < Clock.Now)) { Toast("Some of these would land in the past. Move them by a different amount.", bad: true); return; }
        _picked.Clear();
        Move(moves, $"Moved {Words.Posts(moves.Count)}.");
    }
}
