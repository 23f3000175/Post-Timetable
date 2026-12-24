using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using PostTimetable.Core;

namespace PostTimetable;

/// <summary>The panel for writing and changing one post.</summary>
sealed class Editor : Border
{
    readonly MainWindow _window;
    readonly string? _id;
    string _caption = "";
    readonly List<string> _media = [];
    readonly Dictionary<string, Target> _targets = [];
    DateTime _date;
    readonly bool _draft;
    string _tab = "all", _start = "";
    bool _tried, _sureDelete, _sureNow, _filling;
    readonly List<(string Name, double Done)> _adding = [];

    readonly StackPanel _track = new(), _tabs = new() { Orientation = Orientation.Horizontal }, _youtube = new(), _beyond = new(), _problems = new(), _when = new();
    readonly Grid _places = new();
    readonly WrapPanel _shots = new(), _counts = new();
    readonly StackPanel _foot = new();
    readonly TextBox _text = new() { AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, MinHeight = 130, MaxHeight = 320, VerticalContentAlignment = VerticalAlignment.Top, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, FontSize = 15 };
    readonly Border _drop;

    Engine Engine => _window.Engine;
    Database Db => Engine.Db;
    Post? Now => _id is null ? null : Db.Posts.Find(p => p.Id == _id);
    bool PostedOn(string p) => Now?.Targets.GetValueOrDefault(p)?.IsPosted == true;
    long When => Clock.From(_date);

    Editor(MainWindow window, Post? post, bool copy, DateTime? day, int? hour)
    {
        _window = window;
        _id = copy ? null : post?.Id;
        _draft = post is null || copy || post.Draft;

        // A sensible time: at least an hour from now, and not in the night.
        var t = DateTime.Today.AddHours(DateTime.Now.Hour + 2);
        if (t.Hour >= 22) t = t.Date.AddDays(1).AddHours(9);
        if (t.Hour < 9) t = t.Date.AddHours(9);
        if (day is { } d)
        {
            var wish = d.Date.AddHours(hour ?? 18);
            if (wish > (hour is null ? t : DateTime.Now)) t = wish;
            else if (hour is not null) { var soon = DateTime.Now.AddMinutes(9); t = new DateTime(soon.Year, soon.Month, soon.Day, soon.Hour, soon.Minute / 5 * 5, 0); }
        }
        _date = post?.When is { } at && !copy ? Clock.Local(at) : t;

        if (post is not null)
        {
            _caption = post.Caption;
            _media.AddRange(post.Media.Where(m => !copy || Db.Media.GetValueOrDefault(m) is { Gone: 0 }));
            foreach (var (p, x) in post.Ordered()) _targets[p] = new Target { Text = x.Text, ByHand = x.ByHand, Via = x.Via, BeyondPick = copy ? null : x.BeyondPick, Title = x.Title, Tags = x.Tags, Category = x.Category, Privacy = x.Privacy, Kids = x.Kids };
        }
        else
        {
            var last = Db.Posts.LastOrDefault();
            foreach (var p in last is null ? Platforms.Order.Where(Engine.Connected) : last.Targets.Keys) _targets[p] = Fresh(p);
        }
        _drop = Dropper();
        Build();
        _start = Snapshot();
    }

    public static Editor Blank(MainWindow w, DateTime? day, int? hour) => new(w, null, false, day, hour);
    public static Editor From(MainWindow w, Post p, bool copy) => new(w, p, copy, null, null);
    static Target Fresh(string p) => p == Platforms.YouTube ? new Target { Title = "", Tags = "", Category = "22", Privacy = "public" } : new Target();
    string Snapshot() => System.Text.Json.JsonSerializer.Serialize(new { _caption, _media, _targets = _targets.OrderBy(t => t.Key), _date });
    public bool Changed => _adding.Count > 0 || Snapshot() != _start;

    static UIElement Section(string title, params UIElement?[] items) => Ui.Col([Ui.Bold(title).At(b: 7), .. items]).At(t: 20);

    void Build()
    {
        Width = 620; HorizontalAlignment = HorizontalAlignment.Right; CornerRadius = new CornerRadius(22, 0, 0, 22);
        this.Color(BackgroundProperty, "Paper");
        var close = Ui.Btn("×", () => _window.CloseEditor(), "Flat").Named("Close"); (close.FontSize, close.Padding) = (24, new Thickness(10, 0, 10, 3));
        var head = Ui.Columns("*,auto", Ui.Text(_id is null ? "New post" : _draft ? "Draft" : "Edit post", 24, FontWeights.Bold), close).At(22, 18, 18, 12);

        _text.Text = _caption;
        _text.TextChanged += (_, _) =>
        {
            if (_filling) return;
            if (_tab == "all") _caption = _text.Text;
            else { var first = _targets[_tab].Text is null; _targets[_tab].Text = _text.Text; if (first) Tabs(); }
            Typed(); Verdict();
        };
        SpellCheck.SetIsEnabled(_text, true);
        _places.ColumnDefinitions.Add(new ColumnDefinition()); _places.ColumnDefinitions.Add(new ColumnDefinition());

        var body = Ui.Scroll(Ui.Col(_track, Section("Post to", _places), Section("Photos and video", _shots, _drop), Section("Text", _tabs.At(b: 8), _text.Named("Text"), _counts.At(t: 6)), _youtube, Section("When", _when, _beyond), _problems.At(t: 20)).At(22, 0, 22, 28));
        var foot = new Border { Child = _foot, BorderThickness = new Thickness(0, 1, 0, 0), Padding = new Thickness(22, 14, 22, 14) }.Color(BorderBrushProperty, "Line");
        var dock = new DockPanel();
        DockPanel.SetDock(head, Dock.Top); DockPanel.SetDock(foot, Dock.Bottom);
        dock.Children.Add(head); dock.Children.Add(foot); dock.Children.Add(body);
        Child = dock;
        AllowDrop = true;
        DragOver += (_, e) => { var ok = e.Data.GetDataPresent(DataFormats.FileDrop); e.Effects = ok ? DragDropEffects.Copy : DragDropEffects.None; if (ok) _drop.Color(BackgroundProperty, "Mark2"); e.Handled = true; };
        DragLeave += (_, _) => _drop.Color(BackgroundProperty, "Paper");
        Drop += (_, e) => { _drop.Color(BackgroundProperty, "Paper"); if (e.Data.GetData(DataFormats.FileDrop) is string[] files) Add(files); };
        Places(); Shots(); Tabs(); YouTubePart(); Times(); Foot(); Track();
    }

    public void Ready() => Dispatcher.BeginInvoke(() => { if (_id is null) _text.Focus(); else Focus(); }, DispatcherPriority.Input);
    /// <summary>Something changed in the background.</summary>
    public void Update()
    {
        if (_id is not null && Now is null) { _window.CloseEditor(force: true); return; }
        Track();
        if (Now is { IsDone: true } && _foot.Tag as string != "done") { Places(); Tabs(); YouTubePart(); Foot(); }
    }
    void Typed() { if (_foot.Children.Count > 0 && _foot.Tag as string == "error") Foot(); }

    // ---------- where ----------
    void Places()
    {
        _places.Children.Clear(); _places.RowDefinitions.Clear();
        _places.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); _places.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        var i = 0;
        foreach (var p in Platforms.Order)
        {
            var k = p;
            var (on, posted) = (_targets.ContainsKey(k), PostedOn(k));
            var name = Ui.Row(7, Ui.Code(k), Ui.Bold(Platforms.Name(k)));
            var tick = new CheckBox { IsChecked = on, IsEnabled = !posted, Content = name }.Named(Platforms.Name(k));
            tick.Click += (_, _) => { if (tick.IsChecked == true) _targets[k] = Fresh(k); else _targets.Remove(k); Places(); Tabs(); YouTubePart(); Typed(); };
            var card = Ui.Card(Ui.Col(tick, posted ? Ui.Text("Already posted", 14, color: "Ink2").At(27, 3) : on ? Chooser(k).At(27, 6) : null), on ? "Soft" : "Paper", 12, new Thickness(12, 10, 12, 10)).At(i % 2 == 0 ? 0 : 4, i < 2 ? 0 : 8, i % 2 == 0 ? 4 : 0).Cell(i / 2, i % 2);
            card.BorderThickness = new Thickness(1.5); card.Color(BorderBrushProperty, on ? "Go" : "Line");
            _places.Children.Add(card);
            i++;
        }
        Beyond();
    }

    /// <summary>Who publishes this post on one platform.</summary>
    FrameworkElement Chooser(string k)
    {
        var (t, on, live) = (_targets[k], Engine.Connected(k), Now?.Targets.GetValueOrDefault(k));
        if (live is { Status: "handed" } && Now is { Draft: false }) return Ui.Text(live.Manual ? $"You scheduled it on {Platforms.Name(k)}" : $"{Platforms.Scheduler(k)} has it", 14, color: "Ink2");
        var now = t.ByHand ? "hand" : Rules.PickFor(k, t, Db.Settings, on) == "platform" ? "platform" : on ? "app" : "hand";
        List<(string, string)> options = [];
        if (on) options.Add(("app", "Post Timetable posts it"));
        if (!(k == Platforms.YouTube && on && t.Visibility != "public")) options.Add(("platform", on && Platforms.All[k].Api ? Platforms.Scheduler(k) : $"{Platforms.Scheduler(k)}, set by me"));
        options.Add(("hand", "Remind me to post"));
        var c = Ui.Choose(options, now, v =>
        {
            (t.ByHand, t.Via) = (false, null);
            // Keep following Settings unless this post really differs from them.
            if (v is "platform" or "app" || !on) { var pick = v == "platform" ? "platform" : "app"; if (Rules.PickFor(k, t, Db.Settings, on) != pick) t.Via = pick; }
            else t.ByHand = true;
            Beyond(); Verdict();
        }, $"Who posts it on {Platforms.Name(k)}");
        c.FontSize = 14;
        return c;
    }

    /// <summary>The platform's scheduler can't reach that far: say so and let the user decide.</summary>
    void Beyond()
    {
        _beyond.Children.Clear();
        foreach (var k in Platforms.Order.Where(k => _targets.ContainsKey(k) && !PostedOn(k)))
        {
            var (t, on, live, name) = (_targets[k], Engine.Connected(k), Now?.Targets.GetValueOrDefault(k), Platforms.Name(k));
            if (t.ByHand || Rules.PickFor(k, t, Db.Settings, on) != "platform" || Engine.ReachOf(k, When) != Reach.Beyond) continue;
            var from = Words.Day(Engine.OpensAt(k, When));
            var pick = t.BeyondPick ?? Db.Settings.Beyond;
            var back = live is not { Status: "handed" } ? "" : live.Manual ? " You'll need to delete the one you scheduled there." : $" It is taken back from {name} for now.";
            var away = (int)Math.Round((When - Clock.Now) / (double)Clock.Day);
            _beyond.Children.Add(Ui.Card(Ui.Col(
                Ui.Rich($"*{name} takes posts up to {Rules.DaysFor(k, Db.Settings, on)} days ahead.* This one is {away} days away, so the app keeps it until then.{back}"),
                Ui.Radio(Ui.Text(on && Platforms.All[k].Api ? $"On {from}, hand it to {Platforms.Scheduler(k)}" : $"On {from}, ask me to schedule it on {name}"), "far" + k, pick != "app", () => t.BeyondPick = "platform").At(t: 8),
                Ui.Radio(Ui.Text(on ? "Keep it here, and Post Timetable posts it at the set time" : "Keep it here, and remind me at the set time"), "far" + k, pick == "app", () => t.BeyondPick = "app").At(t: 7)), "Mark2", pad: new Thickness(14, 11, 14, 12)).At(t: 10));
        }
    }

    // ---------- files ----------
    Border Dropper()
    {
        var b = Ui.Btn("Drop files here or choose them", () =>
        {
            var d = new Microsoft.Win32.OpenFileDialog { Multiselect = true, Filter = Adder.Filter, Title = "Add photos or a video" };
            if (d.ShowDialog(_window) == true) Add(d.FileNames);
        }, "Flat");
        (b.Padding, b.HorizontalContentAlignment) = (new Thickness(16), HorizontalAlignment.Center);
        return new Border { Child = b, CornerRadius = new CornerRadius(12), BorderThickness = new Thickness(1.5) }.Color(BorderBrushProperty, "Edge").Color(BackgroundProperty, "Paper");
    }

    async void Add(string[] files)
    {
        Typed();
        foreach (var f in files)
        {
            var slot = (Name: Path.GetFileName(f), Done: 0.0);
            _adding.Add(slot); Shots();
            try { _media.Add((await Adder.Add(Engine.Store, f, new Progress<double>(d => { var i = _adding.FindIndex(a => a.Name == slot.Name); if (i >= 0) { _adding[i] = (slot.Name, d); Shots(); } }))).Id); }
            catch (UserError e) { _window.Toast(e.Message, bad: true); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { _window.Toast($"{slot.Name} can't be opened: {e.Message}", bad: true); }
            finally { _adding.RemoveAt(_adding.FindIndex(a => a.Name == slot.Name)); Shots(); Verdict(); }
        }
    }

    void Shots()
    {
        _shots.Children.Clear();
        for (var n = 0; n < _media.Count; n++)
        {
            var i = n;
            if (!Db.Media.TryGetValue(_media[i], out var m)) continue;
            FrameworkElement pic = m.Thumb ? Ui.Picture(Engine.Store.ThumbOf(m.Id), 96, 12) : Label(m.Name);
            var state = m.Gone > 0 ? ("Deleted after posting", "Ink2") : m.Missing ? ("File not found", "Bad") : m.Path is not null ? ("Your original", "Ink2") : ("", "Ink2");
            var done = Now?.IsDone == true;
            var remove = done ? null : Ui.Btn("Remove", () => { _media.RemoveAt(i); Shots(); Verdict(); Typed(); }, "Link").Named($"Remove {m.Name}");
            var earlier = done || i == 0 ? null : Ui.Btn("‹", () => { (_media[i - 1], _media[i]) = (_media[i], _media[i - 1]); Shots(); }, "Flat").Named($"Move {m.Name} earlier");
            var box = Ui.Col(pic.Tip(m.Path ?? m.Name).Named(m.Name), state.Item1.Length > 0 ? Ui.Text(state.Item1, 13, color: state.Item2).At(t: 3) : null, Ui.Columns("*,auto", remove, earlier)).At(r: 8, b: 8);
            if (remove is not null) { remove.HorizontalAlignment = HorizontalAlignment.Left; remove.FontSize = 14; }
            box.Width = 96;
            _shots.Children.Add(box);
        }
        foreach (var a in _adding)
        {
            var bar = new Border { Height = 6, Width = 96 * a.Done, CornerRadius = new CornerRadius(3), HorizontalAlignment = HorizontalAlignment.Left }.Color(BackgroundProperty, "Go");
            var box = Ui.Col(Label("Adding " + a.Name), new Border { Child = bar, Height = 6, CornerRadius = new CornerRadius(3) }.Color(BackgroundProperty, "Soft2").At(t: 5)).At(r: 8, b: 8); box.Width = 96;
            _shots.Children.Add(box);
        }
        static Border Label(string s) { var t = Ui.Text(s, 13, color: "Ink2"); t.TextAlignment = TextAlignment.Center; t.VerticalAlignment = VerticalAlignment.Center; var b = Ui.Card(t, "Soft", 12, new Thickness(6)); (b.Width, b.Height, b.ClipToBounds) = (96, 96, true); return b; }
    }

    // ---------- text ----------
    void Tabs()
    {
        List<string> on = [.. Platforms.Order.Where(k => _targets.ContainsKey(k) && !PostedOn(k))];
        if (_tab != "all" && !on.Contains(_tab)) { _tab = "all"; Fill(_caption); }
        _tabs.Children.Clear();
        foreach (var k in on.Prepend("all"))
        {
            var b = Ui.Btn(k == "all" ? "Everywhere" : Platforms.Name(k) + (_targets[k].Text is not null ? " *" : ""), () => { _tab = k; Fill(k == "all" ? _caption : _targets[k].Text ?? _caption); Tabs(); _text.Focus(); }, "Flat").At(r: 4);
            b.Padding = new Thickness(12, 5, 12, 5);
            if (k == _tab) { b.Color(BackgroundProperty, "Soft2"); b.FontWeight = FontWeights.SemiBold; } else b.Color(Control.ForegroundProperty, "Ink2");
            _tabs.Children.Add(b);
        }
        Verdict();
    }
    void Fill(string s) { _filling = true; _text.Text = s; _filling = false; }

    Dictionary<string, Findings> Verdict()
    {
        var open = new Post { Caption = _caption, Media = _media, Targets = _targets.Where(t => !PostedOn(t.Key)).ToDictionary() };
        var found = Rules.Check(open, Db.Media, Db.Settings);
        _counts.Children.Clear();
        foreach (var k in found.Keys)
        {
            int n = Rules.LengthOf(k, open.TextFor(k)), limit = Rules.LimitOf(k, Db.Settings);
            _counts.Children.Add(Ui.Text($"{Platforms.All[k].Code} {n:N0} / {limit:N0}", 14, n > limit ? FontWeights.SemiBold : null, n > limit ? "Bad" : "Ink2").At(r: 14));
        }
        if (_tab != "all" && _targets.TryGetValue(_tab, out var mine))
            _counts.Children.Add(mine.Text is not null ? Ui.Btn("Use the shared text", () => { mine.Text = null; Fill(_caption); Tabs(); }, "Link") : Ui.Text($"Typing here changes {Platforms.Name(_tab)} only.", 14, color: "Ink2"));
        // Hold back what's missing until something has been entered or a save was tried.
        _problems.Children.Clear();
        if (_tried || _caption.Length > 0 || _media.Count > 0 || _id is not null)
            foreach (var (k, f) in found)
            {
                foreach (var e in f.Errors) _problems.Children.Add(Line(Platforms.Order.Any(p => e.StartsWith(Platforms.Name(p) + " ")) ? e : $"{Platforms.Name(k)}: {e}", "Bad2"));
                if (Engine.WayOf(k, _targets[k]) == Way.App) foreach (var e in f.Notes) _problems.Children.Add(Line(e, "Mark2"));
            }
        return found;
        static Border Line(string s, string color) => Ui.Card(Ui.Text(s), color, 10, new Thickness(12, 8, 12, 8)).At(t: 6);
    }

    void YouTubePart()
    {
        _youtube.Children.Clear();
        if (!_targets.TryGetValue(Platforms.YouTube, out var t) || PostedOn(Platforms.YouTube)) return;
        TextBox Field(string value, string name, Action<string> set) { var b = new TextBox { Text = value, FontSize = 15 }.Named(name); b.TextChanged += (_, _) => { set(b.Text); Typed(); Verdict(); }; return b; }
        var kids = new CheckBox { Content = "This video is made for kids", IsChecked = t.Kids, FontSize = 15 };
        kids.Click += (_, _) => t.Kids = kids.IsChecked == true;
        _youtube.Children.Add(Section("YouTube details",
            Ui.Bold("Title").At(b: 5), Field(t.Title ?? "", "YouTube title", v => t.Title = v),
            Ui.Bold("Tags, separated by commas").At(t: 12, b: 5), Field(t.Tags ?? "", "YouTube tags", v => t.Tags = v),
            Ui.Columns("*,12,*",
                Ui.Col(Ui.Bold("Who can see it").At(b: 5), Ui.Choose([("public", "Everyone"), ("unlisted", "Anyone with the link"), ("private", "Only me")], t.Visibility, v => { t.Privacy = v; Places(); }, "Who can see it")), null,
                Ui.Col(Ui.Bold("Category").At(b: 5), Ui.Choose([("22", "People and blogs"), ("1", "Film and animation"), ("20", "Gaming"), ("24", "Entertainment"), ("23", "Comedy"), ("27", "Education"), ("28", "Science and technology"), ("26", "How-to and style"), ("10", "Music"), ("17", "Sports"), ("19", "Travel"), ("25", "News")], t.Category ?? "22", v => t.Category = v, "Category"))).At(t: 12),
            kids.At(t: 14)));
    }

    // ---------- when ----------
    void Times()
    {
        _when.Children.Clear();
        var date = new DatePick(_date.Date, d => { _date = d + _date.TimeOfDay; Beyond(); Typed(); });
        var time = new ComboBox { IsEditable = true, IsTextSearchEnabled = false, FontSize = 15, Text = _date.ToString("t") }.Named("Time");
        for (var m = 0; m < 1440; m += 30) time.Items.Add(DateTime.Today.AddMinutes(m).ToString("t"));
        // Opens the list at the current time.
        time.SelectedItem = _date.ToString("t");
        time.Text = _date.ToString("t");
        void Read()
        {
            if (DateTime.TryParse(time.Text, System.Globalization.CultureInfo.CurrentCulture, System.Globalization.DateTimeStyles.NoCurrentDateDefault, out var x)) { _date = _date.Date + new TimeSpan(x.Hour, x.Minute, 0); Beyond(); Typed(); }
            time.Text = _date.ToString("t");
        }
        time.LostKeyboardFocus += (_, _) => Read();
        time.DropDownClosed += (_, _) => Read();
        time.PreviewKeyDown += (_, e) => { if (e.Key == Key.Enter && !time.IsDropDownOpen) { Read(); e.Handled = true; } };
        _readTime = Read;
        _when.Children.Add(Ui.Columns("*,12,*", date, null, time));
        void Later(Func<DateTime, DateTime> f) { Read(); _date = f(_date > DateTime.Now ? _date : DateTime.Now); _date = _date.AddTicks(-(_date.Ticks % TimeSpan.TicksPerMinute)); Times(); Beyond(); Typed(); }
        _when.Children.Add(Ui.Wrap(6, Ui.Btn("1 hour later", () => Later(d => d.AddHours(1))), Ui.Btn("1 day later", () => Later(d => d.AddDays(1))), Ui.Btn("1 week later", () => Later(d => d.AddDays(7)))).At(t: 8));
    }
    Action _readTime = () => { };

    // ---------- saving ----------
    void Foot(string? error = null)
    {
        _foot.Children.Clear();
        var (p, done) = (Now, Now?.IsDone == true);
        _foot.Tag = done ? "done" : error is null ? "" : "error";
        if (error is not null) _foot.Children.Add(Ui.Text(error, weight: FontWeights.Medium, color: "Bad").At(b: 10));
        var left = Ui.Row(8,
            done ? null : Ui.Btn(p is { Draft: false } ? "Save changes" : "Schedule post", () => Save(false), "BtnGo"),
            p is null || p.Draft ? Ui.Btn("Save draft", () => Save(true)) : done ? null : Ui.Btn(_sureNow ? "Really post now?" : "Post now", PostNow));
        var right = p is null ? null : Ui.Row(8, Ui.Btn("Duplicate", Duplicate), Ui.Btn(_sureDelete ? "Really delete?" : "Delete", Delete, "BtnWarn"));
        _foot.Children.Add(Ui.Columns("*,auto", left, right));
    }

    async void Save(bool draft)
    {
        _readTime();
        _tried = true;
        if (_adding.Count > 0) { Foot("Wait for the files to finish loading."); return; }
        var found = Verdict();
        if (!draft)
        {
            if (_targets.Count == 0) { Foot("Pick at least one place to post."); return; }
            if (found.Values.Any(f => f.Errors.Count > 0)) { Foot("Fix the points marked in red first."); _ = Dispatcher.BeginInvoke(_problems.BringIntoView, DispatcherPriority.Loaded); return; }
        }
        var (was, when) = (Now, When);
        var edit = new PostEdit { Caption = _caption, Media = [.. _media], Targets = _targets.ToDictionary(t => t.Key, t => t.Value), When = when, Draft = draft };
        _foot.IsEnabled = false;
        try
        {
            var scheduled = was is { Draft: false };
            var id = _id;
            if (id is null) id = (await Engine.Create(edit)).Id; else await Engine.Update(id, edit);
            _window.CloseEditor(force: true);
            List<string> mine = draft ? [] : [.. Db.Posts.First(p => p.Id == id).Ordered().Where(t => t.Value.Status == "toset").Select(t => Platforms.Name(t.Key))];
            _window.Toast(mine.Count > 0 ? $"Saved. Now schedule it on {Words.Join(mine)}: see Needs you." : draft ? "Draft saved." : scheduled ? $"Saved. Goes out {Words.Stamp(when)}." : $"Scheduled for {Words.Stamp(when)}.");
        }
        catch (UserError e) { Foot(e.Message); }
        finally { _foot.IsEnabled = true; }
    }

    void PostNow()
    {
        if (Changed) { Foot("Save your changes first, then post."); return; }
        if (!_sureNow) { _sureNow = true; Foot(); return; }
        try { Engine.PostNow(_id!); _window.CloseEditor(force: true); _window.Toast("Sending it now."); }
        catch (UserError e) { Foot(e.Message); }
    }

    void Duplicate()
    {
        var lost = _media.Any(m => Db.Media.GetValueOrDefault(m) is { Gone: > 0 });
        var id = _id!;
        if (!_window.CloseEditor()) return;
        _window.OpenPost(id, copy: true);
        _window.Toast(lost ? "This is a copy, but its photos or videos were deleted after posting. Add them again." : "This is a copy. Pick a new time for it.", bad: lost);
    }

    async void Delete()
    {
        if (!_sureDelete) { _sureDelete = true; Foot(); return; }
        var live = Now!.Ordered().Where(t => t.Value.Status == "handed").ToList();
        List<string> own = [.. live.Where(t => t.Value.Manual).Select(t => Platforms.Name(t.Key))];
        var tube = live.Any(t => t.Key == Platforms.YouTube && !t.Value.Manual);
        _foot.IsEnabled = false;
        try
        {
            await Engine.Delete(_id!);
            _window.CloseEditor(force: true);
            _window.Toast(own.Count > 0 ? $"Deleted here. Delete it on {Words.Join(own)} too, or it will still go out." : tube ? "Deleted here. The video stays on YouTube as private." : "Post deleted.", bad: own.Count > 0);
        }
        catch (UserError e) { Foot(e.Message); }
        finally { _foot.IsEnabled = true; }
    }

    /// <summary>How the post is doing on each platform.</summary>
    void Track()
    {
        _track.Children.Clear();
        if (Now is not { Draft: false } p || p.Targets.Values.All(t => t is { Status: "waiting", Error: null })) return;
        var words = new Words(Engine);
        foreach (var (k, t) in p.Ordered())
        {
            var say = Ui.Text(Words.Cap(words.Status(p, k, t)), 14, color: t.Status is "failed" or "missed" ? "Bad" : t.IsPosted ? "Good" : "Ink2").At(l: 10);
            var actions = _window.Actions(p, k, t).ToArray();
            _track.Children.Add(Ui.Card(Ui.Col(Ui.Columns("auto,*", Ui.Code(k), say), actions.Length > 0 ? Ui.Wrap(6, actions).At(t: 8) : null), "Soft", 12, new Thickness(12, 9, 12, 9)).At(t: 6));
        }
    }
}

/// <summary>A date button that opens a small month.</summary>
sealed class DatePick : Grid
{
    readonly Button _button;
    readonly System.Windows.Controls.Primitives.Popup _popup;
    readonly Action<DateTime> _changed;
    DateTime _value, _month;
    static System.Windows.Controls.Primitives.Popup? _open;
    public static bool CloseOpen() { if (_open is not { IsOpen: true }) return false; _open.IsOpen = false; return true; }

    public DatePick(DateTime value, Action<DateTime> changed)
    {
        (_value, _changed) = (value, changed);
        _button = Ui.Btn("", () => { _month = new DateTime(_value.Year, _value.Month, 1); Fill(); _open = _popup; _popup!.IsOpen = true; });
        (_button.HorizontalContentAlignment, _button.Padding) = (HorizontalAlignment.Left, new Thickness(12, 7, 12, 7));
        _popup = new() { PlacementTarget = _button, StaysOpen = false, AllowsTransparency = true, Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom };
        Children.Add(_button); Children.Add(_popup);
        Label();
    }

    void Label() { _button.Content = _value.ToString("ddd d MMM yyyy"); _button.Named("Date, " + _value.ToString("D")); }

    void Fill()
    {
        var start = Words.WeekStart(_month);
        var days = new Grid { Margin = new Thickness(0, 8, 0, 0) };
        for (var i = 0; i < 7; i++) { days.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(38) }); days.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); var n = Ui.Text(start.AddDays(i).ToString("ddd")[..2], 13, color: "Ink2"); n.TextAlignment = TextAlignment.Center; days.Children.Add(n.Cell(0, i)); }
        for (var i = 0; i < 42; i++)
        {
            var d = start.AddDays(i);
            if (i >= 35 && d.Month != _month.Month) break;
            var b = Ui.Btn(d.Day.ToString(), () => { _value = d; Label(); _popup.IsOpen = false; _changed(d); }, "Flat").Named(d.ToString("D"));
            (b.HorizontalContentAlignment, b.Padding, b.IsEnabled) = (HorizontalAlignment.Center, new Thickness(0, 5, 0, 5), d >= DateTime.Today);
            if (d == _value) { b.Color(Control.BackgroundProperty, "Go").Color(Control.ForegroundProperty, "GoInk"); }
            else if (d == DateTime.Today) { b.Color(Control.BackgroundProperty, "Mark").Color(Control.ForegroundProperty, "MarkInk"); }
            else if (d.Month != _month.Month) b.Color(Control.ForegroundProperty, "Ink2");
            days.Children.Add(b.Cell(i / 7 + 1, i % 7));
        }
        var title = Ui.Bold(_month.ToString("MMMM yyyy")); title.VerticalAlignment = VerticalAlignment.Center;
        void Go(int n) { _month = _month.AddMonths(n); Fill(); }
        var box = Ui.Card(Ui.Col(Ui.Columns("*,auto,auto", title.At(l: 6), Ui.Btn("‹", () => Go(-1), "Flat").Named("Earlier month"), Ui.Btn("›", () => Go(1), "Flat").Named("Later month")), days), pad: new Thickness(10)).At(t: 4);
        box.BorderThickness = new Thickness(1.5);
        _popup.Child = box.Color(Border.BorderBrushProperty, "Edge");
        TextElementFont(box);
    }
    static void TextElementFont(Border b) { System.Windows.Documents.TextElement.SetFontFamily(b, Ui.Font); System.Windows.Documents.TextElement.SetFontSize(b, 15); }
}
