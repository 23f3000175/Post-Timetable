using System.Windows;
using System.Windows.Controls;
using PostTimetable.Core;

namespace PostTimetable;

sealed partial class MainWindow
{
    bool _custom; // choosing an own time for deleting copies
    static readonly (double? Hours, string Label)[] DeleteTimes = [(null, "Never, keep them"), (0, "Right after posting"), (1, "1 hour after posting"), (6, "6 hours after posting"), (24, "1 day after posting"), (72, "3 days after posting"), (168, "1 week after posting"), (720, "30 days after posting")];
    static string After(double h) => h == 0 ? "right after posting" : h % 24 != 0 ? $"{h} {(h == 1 ? "hour" : "hours")} after posting" : $"{h / 24} {(h == 24 ? "day" : "days")} after posting";

    void Set(Action<Settings> change, string said = "Saved.") => Try(() => { Engine.ChangeSettings(change); Toast(said); });

    static Border Option(RadioButton pick, UIElement? more)
    {
        var on = pick.IsChecked == true;
        var b = Ui.Card(Ui.Col(pick, more), on ? "Soft" : "Paper", 14, new Thickness(14)).At(t: 8);
        b.BorderThickness = new Thickness(1.5); b.MaxWidth = 620; b.HorizontalAlignment = HorizontalAlignment.Left; b.Width = 620;
        return b.Color(Border.BorderBrushProperty, on ? "Go" : "Line");
    }

    UIElement SettingsPage()
    {
        var page = Ui.Col(Colors(), Publishers(), Offline(), Starting(), Where(), Deleting(), AlertsPart());
        page.Margin = new Thickness(20, 0, 20, 30); page.MaxWidth = 720; page.HorizontalAlignment = HorizontalAlignment.Left;
        return Stack(Head("Settings"), Page(page));
    }

    UIElement Colors() => Article(true, Heading("Colors"), Ui.Wrap(10, [.. Theme.All.Select(t =>
    {
        Border Swatch(string key) => new() { CornerRadius = new CornerRadius(7), Background = Theme.Brush(Theme.Color(t.Id, key)) };
        var pick = Ui.Radio(new TextBlock { Text = t.Name, Foreground = Theme.Brush(Theme.Color(t.Id, "Ink")), FontWeight = FontWeights.Medium }, "theme", Db.Settings.Theme == t.Id, () => { Theme.Apply(t.Id); Engine.ChangeSettings(s => s.Theme = t.Id); }).At(12, 9, 12, 9);
        pick.Uid = "theme-" + t.Id;
        var picture = new Border { Height = 70, Padding = new Thickness(10), CornerRadius = new CornerRadius(12, 12, 0, 0), Background = Theme.Brush(Theme.Color(t.Id, "Ground")), Child = Ui.Columns("2*,6,3*,6,1*", Swatch("Rail"), null, Swatch("Paper"), null, Swatch("New")) };
        var card = new Border { Child = Ui.Col(picture, pick), Width = 168, CornerRadius = new CornerRadius(14), BorderThickness = new Thickness(Db.Settings.Theme == t.Id ? 3 : 1.5), Background = Theme.Brush(Theme.Color(t.Id, "Paper")), Cursor = System.Windows.Input.Cursors.Hand }.Color(Border.BorderBrushProperty, Db.Settings.Theme == t.Id ? "Go" : "Edge");
        card.MouseLeftButtonUp += (_, _) => pick.IsChecked = true;
        return (UIElement)card;
    })]).At(t: 12));

    UIElement Publishers()
    {
        var s = Db.Settings;
        var rows = Platforms.Order.Select(k =>
        {
            var (on, info) = (Engine.Connected(k), Platforms.All[k]);
            var pick = Rules.PickFor(k, new Target(), s, on);
            var who = Ui.Choose([("app", on ? "Post Timetable" : "Me, with a reminder"), ("platform", Platforms.Scheduler(k))], pick, v => SetVia(k, v), $"Who publishes on {info.Name}"); who.Uid = "via-" + k; who.Width = 210;
            var days = new TextBox { Text = Rules.DaysFor(k, s, on).ToString(), Width = 64, FontSize = 15, Uid = "days-" + k }.Named($"Days ahead for {info.Name}");
            days.LostKeyboardFocus += (_, _) =>
            {
                if (days.Text == Rules.DaysFor(k, Db.Settings, on).ToString()) return;
                if (int.TryParse(days.Text, out var n) && n is >= 1 and <= 730) Set(x => x.Days[k] = n);
                else { Toast("Enter a number of days from 1 to 730.", bad: true); days.Text = Rules.DaysFor(k, Db.Settings, on).ToString(); }
            };
            TextBlock T(string x) { var t = Ui.Text(x); t.VerticalAlignment = VerticalAlignment.Center; return t; }
            var note = pick != "platform" ? null : on && info.Api ? "The app fills in the scheduler for you."
                : info.Api ? $"You fill in the scheduler, and the app gives you the text, file and time. Connect {info.Name} and the app does it for you."
                : $"{info.Name} doesn't let apps fill in its scheduler. The app gives you the text, file and time, and you set it there.";
            var name = Ui.Row(7, Ui.Code(k), Ui.Bold(info.Name)); name.VerticalAlignment = VerticalAlignment.Center;
            return (UIElement)Ui.Card(Ui.Col(Ui.Columns("130,auto,*", name, who, Ui.Row(7, T("Takes posts"), days, T("days ahead")).At(l: 14)), note is null ? null : Ui.Text(note, 14, color: "Ink2").At(t: 7)), "Soft", pad: new Thickness(14, 10, 14, 10));
        }).ToArray();
        return Article(false, Heading("Who publishes your posts"),
            Ui.Text("The app can post at the set time, or use the platform's own scheduler. With the platform's scheduler, posts go out even when this computer is off. You can choose differently for a single post.").At(t: 8, b: 12),
            Ui.Col(8, rows),
            Ui.Rich("*If a post is further ahead than the platform allows*, the app keeps it until it's close enough. Then:").At(t: 16),
            Ui.Radio("Use the platform's scheduler as soon as it accepts the date", "beyond", s.Beyond != "app", () => Set(x => x.Beyond = "platform")).At(t: 10),
            Ui.Radio("Leave it with Post Timetable until the set time", "beyond", s.Beyond == "app", () => Set(x => x.Beyond = "app")).At(t: 10));
    }

    void SetVia(string k, string v)
    {
        // This also changes posts that are waiting, unless they have their own choice.
        var n = Db.Posts.Count(p => !p.Draft && p.Targets.TryGetValue(k, out var t) && t is { Status: "waiting", ByHand: false, Via: null });
        if (n > 0 && !Sure($"This also applies to {Words.Posts(n)} waiting for {Platforms.Name(k)}.{(v == "platform" ? $" Those close enough go to {Platforms.Scheduler(k)} now." : "")} Continue?")) { Draw(); return; }
        Set(s => s.Via[k] = v);
    }

    UIElement Offline()
    {
        var s = Db.Settings;
        var grace = Ui.Choose([(15, "15 minutes"), (60, "1 hour"), (120, "2 hours"), (360, "6 hours"), (1440, "1 day"), (0, "never ask, always post")], s.GraceMinutes, v => Set(x => (x.GraceMinutes, x.WhenOffline) = (v, "send")), "How late a post may be");
        grace.Uid = "grace";
        var later = Ui.Text("If it's later than this, ask me instead:"); later.VerticalAlignment = VerticalAlignment.Center;
        return Article(false, Heading("If this computer is off or offline when a post is due"),
            Option(Ui.Radio(Ui.Bold("Post it as soon as I'm back online"), "offline", s.WhenOffline != "ask", () => Set(x => x.WhenOffline = "send")), Ui.Row(8, later, grace).At(28, 8)),
            Option(Ui.Radio(Ui.Bold("Ask me first"), "offline", s.WhenOffline == "ask", () => Set(x => x.WhenOffline = "ask")), Ui.Text("You get an alert when you sign in, wake the computer or reconnect. Post it now, or pick a new time.").At(28, 6)),
            Ui.Text("This is for automatic posts. Reminders always show up as soon as the app is running. Posts that a platform's own scheduler already has go out on time, even when this computer is off.").At(t: 12));
    }

    UIElement Starting()
    {
        var box = new CheckBox { Content = "Start Post Timetable when I sign in to Windows", IsChecked = Startup.On, FontSize = 15, Uid = "startup" };
        box.Click += (_, _) => Try(() =>
        {
            try { Startup.On = box.IsChecked == true; } catch (Exception e) when (e is UnauthorizedAccessException or System.Security.SecurityException) { throw new UserError("Windows didn't allow that change."); }
            Toast(Startup.On ? "Saved. It starts in the background, next to the clock." : "Saved. It only runs when you open it.");
            Draw();
        });
        return Article(false, Heading("Running in the background"),
            Startup.On ? null : Tinted(Ui.Text("The app doesn't start with Windows yet, so after a restart your posts wait until you open it.")),
            box.At(t: 12), Ui.Text("Closing the window doesn't stop the app. It stays next to the clock so your posts go out. To stop it, right-click its icon there and choose Quit.").At(t: 10));
    }

    UIElement Where() => Article(false, Heading("Where your photos and videos are kept"),
        Option(Ui.Radio(Ui.Bold("Use my original files"), "keep", !Db.Settings.KeepCopies, () => Set(s => s.KeepCopies = false, "Saved. New files are used where they are.")), Ui.Text("Saves space. The app posts each file from where it already is, so keep it until the post has gone out. If you move or rename it, the app looks for it, and tells you if it can't find it.").At(28, 6)),
        Option(Ui.Radio(Ui.Bold("Make a copy in the app"), "keep", Db.Settings.KeepCopies, () => Set(s => s.KeepCopies = true, "Saved. New files are copied into the app.")), Ui.Text("Safer, but takes up space twice. You can move or delete the original as soon as you've added it.").At(28, 6)),
        Ui.Text("This applies to files you add from now on. PNG photos and photos over 4.8 MB always get a small JPG version, because Instagram and X need one.").At(t: 12));

    UIElement Deleting()
    {
        var now = Db.Settings.DeleteAfterHours;
        var preset = DeleteTimes.Any(d => d.Hours == now);
        var own = _custom || !preset;
        const double Own = -1;
        long Weigh(IEnumerable<string> ids) => ids.Sum(id => Db.Media[id].Size);
        List<string> kept = [.. Db.Media.Values.Where(m => m.Gone == 0 && m.Path is null).Select(m => m.Id)], spent = Rules.SpentMedia(Db.Posts, Db.Media, 0, Clock.Now);

        void Save(double? hours)
        {
            // A short time can apply to posts that went out long ago, so say so before anything is deleted.
            List<string> gone = hours is null ? [] : Rules.SpentMedia(Db.Posts, Db.Media, hours.Value, Clock.Now);
            if (gone.Count > 0 && !Sure($"This also deletes {Words.Files(gone.Count)} ({Words.Size(Weigh(gone))}) right now, from posts that already went out. Your original files stay. Continue?")) { _custom = false; Draw(); return; }
            _custom = false;
            Set(s => s.DeleteAfterHours = hours, hours is null ? "Saved. Files are kept." : $"Saved. Copies are deleted {After(hours.Value)}.");
            Draw();
        }

        var pick = Ui.Choose([.. DeleteTimes.Select(d => (d.Hours, d.Label)), ((double?)Own, preset ? "Choose my own time" : $"My own time: {After(now!.Value)}")], own ? Own : now, v => { if (v == Own) { _custom = true; Draw(); } else Save(v); }, "When to delete copies");
        pick.HorizontalAlignment = HorizontalAlignment.Left; pick.MinWidth = 230; pick.Uid = "wipe";
        UIElement? mine = null;
        if (own)
        {
            var days = !preset && now % 24 == 0;
            var n = new TextBox { Text = (preset ? 2 : days ? now!.Value / 24 : now!.Value).ToString("0"), Width = 80, FontSize = 15, Uid = "wipe-n" }.Named("Amount");
            var unit = days ? 24 : 1;
            var after = Ui.Text("after posting"); after.VerticalAlignment = VerticalAlignment.Center;
            mine = Ui.Row(8, n, Ui.Choose([(1, "hours"), (24, "days")], unit, v => unit = v, "Unit"), after, Ui.Btn("Save", () => { if (int.TryParse(n.Text, out var x) && x is >= 1 and <= 365) Save(x * unit); else Toast("Enter a number from 1 to 365.", bad: true); }, "BtnGo")).At(t: 10);
        }
        var clean = spent.Count == 0 ? null : Ui.Btn("Delete finished posts' files now", () =>
        {
            if (!Sure($"Delete {Words.Files(spent.Count)} ({Words.Size(Weigh(spent))}) from posts that already went out? Your original files stay.")) return;
            Try(() => Toast($"Deleted {Words.Files(Engine.Store.DeleteSpent(0))}."));
        }, "BtnWarn").At(t: 12);
        if (clean is not null) clean.HorizontalAlignment = HorizontalAlignment.Left;
        return Article(false, Heading("Delete copies after posting"), Ui.Text("This is only for copies that the app made. It never deletes your original files.").At(t: 8, b: 12), pick, mine,
            Ui.Text("A copy is deleted only after its post has gone out everywhere you picked. Files in drafts and in waiting, late or failed posts are kept. The post itself stays in your history with a small preview.").At(t: 12),
            Ui.Rich($"*{Words.Size(Weigh(kept))}* used by {(kept.Count == 1 ? "1 copy" : $"{kept.Count} copies")}{(spent.Count > 0 ? $", of which *{Words.Size(Weigh(spent))}* belongs to posts that are finished" : "")}.").At(t: 12), clean);
    }

    public Action? TestAlert { get; set; }
    UIElement AlertsPart()
    {
        var b = Ui.Btn("Show a test alert", () => TestAlert?.Invoke()).At(t: 12); b.HorizontalAlignment = HorizontalAlignment.Left;
        return Article(false, Heading("Alerts"), Ui.Text("Late posts and reminders show in the corner of your screen, even when this window is closed. They stay until you answer them.").At(t: 8), b);
    }
}
