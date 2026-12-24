using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using PostTimetable.Core;

namespace PostTimetable;

sealed partial class MainWindow
{
    TextBlock? _count;
    bool _late;
    readonly HashSet<string> _putOff = [];

    Post? Next() => Db.Posts.Where(p => !p.Draft && p.At > Clock.Now && !p.IsDone).MinBy(p => p.At);
    IEnumerable<(Post Post, string P, Target T)> Todo() => Db.Posts.Where(p => !p.Draft).SelectMany(p => p.Ordered().Where(t => t.Value.Status is "remind" or "failed" or "missed" or "toset").Select(t => (p, t.Key, t.Value)));

    void Countdown()
    {
        if (_count is null || Next() is not { } p) return;
        var left = TimeSpan.FromMilliseconds(Math.Max(0, p.At - Clock.Now));
        _count.FontSize = left.Days > 0 ? 36 : 50;
        _count.Text = left.Days > 0 ? $"{left.Days} {(left.Days == 1 ? "day" : "days")} {left.Hours} h" : $"{left.Hours:00}:{left.Minutes:00}:{left.Seconds:00}";
    }

    void DrawRail()
    {
        _rail.Children.Clear();
        void Section(string title, params UIElement?[] items) => _rail.Children.Add(Ui.Col([Ui.Bold(title), .. items]).At(t: _rail.Children.Count > 0 ? 26 : 0));

        _count = null;
        if (Next() is { } next)
        {
            _count = Ui.Text("", 50, FontWeights.Bold, wrap: false);
            System.Windows.Documents.Typography.SetNumeralAlignment(_count, FontNumeralAlignment.Tabular);
            _count.Margin = new Thickness(0, 0, 0, 8);
            var line = Ui.Wrap(8, Ui.Bold(Words.Stamp(next.At)), Ui.Codes(next.Ordered()));
            var b = Ui.Flat(Ui.Col(line, Ui.Text(_words.TitleOf(next), weight: FontWeights.Medium).At(t: 6)), () => OpenPost(next.Id), $"Next: {_words.TitleOf(next)}");
            b.Color(BackgroundProperty, "Paper"); b.Padding = new Thickness(13, 11, 13, 11);
            Section("Next out", _count, b);
            Countdown();
        }
        else Section("Next out", Ui.Text("Nothing is scheduled.").At(t: 6));

        UIElement Entry(Post p)
        {
            var b = Ui.Flat(Ui.Text(_words.TitleOf(p), wrap: false), () => OpenPost(p.Id), _words.TitleOf(p)); b.Padding = new Thickness(0, 7, 0, 7);
            return new Border { Child = b, BorderThickness = new Thickness(0, 0, 0, 1) }.Color(Border.BorderBrushProperty, "RailLine");
        }
        var held = Db.Posts.Where(p => !p.Draft && p.Targets.Values.Any(t => t is { Status: "waiting", Held: true })).ToList();
        if (held.Count > 0) Section("Waiting for the internet", [.. held.Select(Entry)]);

        var lost = Db.Posts.Where(p => p.Media.Any(m => Db.Media.TryGetValue(m, out var x) && x.Missing) && (p.Draft || Alerts.IsLost(p, Db))).ToList();
        if (lost.Count > 0)
            Section("File not found", [.. lost.Select(p =>
            {
                var m = p.Media.Select(id => Db.Media.GetValueOrDefault(id)).First(x => x?.Missing == true)!;
                return Notice(true, Ui.Bold(_words.TitleOf(p)), Ui.Text($"\"{m.Name}\" isn't at {m.Path} any more. Put it back, or open the post and add it again."), Ui.Wrap(6, Ui.Btn("Open post", () => OpenPost(p.Id), "BtnGo")).At(t: 10));
            })]);

        var todo = Todo().ToList();
        if (todo.Count > 0)
            Section("Needs you", [.. todo.Select(x =>
            {
                var (p, k, t) = x;
                var name = Platforms.Name(k);
                var title = t.Status switch
                {
                    "toset" => t.Moved ? $"Change it on {name}" : $"Schedule it on {name}",
                    "remind" => "Post this now",
                    "missed" => "Late. Post it now?",
                    _ => p.At > Clock.Now ? $"Not with {Platforms.Scheduler(k)} yet" : "Didn't go out",
                };
                var quote = Ui.Text(_words.TitleOf(p), color: "Ink2").At(t: 2); quote.MaxHeight = 40;
                return Notice(t.Status is "failed" or "missed", Ui.Row(6, Ui.Code(k), Ui.Bold(title)), quote, Note(p, k, t), Ui.Wrap(6, [.. Actions(p, k, t), Ui.Btn("Reschedule", () => OpenPost(p.Id))]).At(t: 10));
            })]);

        var drafts = Db.Posts.Where(p => p.Draft).ToList();
        if (drafts.Count > 0) Section("Drafts", [.. drafts.Select(Entry)]);
    }

    static Border Notice(bool bad, params UIElement?[] items)
    {
        var b = Ui.Card(Ui.Col(items)).At(t: 8);
        if (bad) { b.BorderThickness = new Thickness(1.5); b.Color(Border.BorderBrushProperty, "Bad"); }
        return b;
    }

    TextBlock? Note(Post p, string k, Target t)
    {
        var name = Platforms.Name(k);
        return t.Status switch
        {
            "toset" when t.Moved && Engine.ReachOf(k, p.At) == Reach.Beyond => Ui.Rich($"You already scheduled this there. Delete it there: the new time, *{Words.Stamp(p.At)}*, is too far ahead for {name}. The app keeps it for now."),
            "toset" when t.Moved => Ui.Rich($"You already scheduled this there. The new time is *{Words.Stamp(p.At)}*."),
            "toset" => Ui.Rich($"Pick *{Words.Stamp(p.At)}* in {name}'s own scheduler."),
            "remind" => t.Moved ? Ui.Text($"Check {name} first. You had scheduled an earlier version there.") : null,
            "missed" => Ui.Text($"It was due {Words.Stamp(p.At)}, when this computer was off or offline."),
            _ => Ui.Text(t.Error ?? ""),
        };
    }

    /// <summary>What the user can do about one platform of a post.</summary>
    public IEnumerable<UIElement> Actions(Post p, string k, Target t)
    {
        IEnumerable<UIElement> Files()
        {
            var many = p.Media.Count > 1;
            for (var i = 0; i < p.Media.Count; i++)
                if (Db.Media.TryGetValue(p.Media[i], out var m) && m.Gone == 0) yield return Ui.Btn("Show file" + (many ? $" {i + 1}" : ""), () => Try(() => Native.Reveal(Engine.Store.PathOf(m))));
        }
        var copy = Ui.Btn("Copy text", () => Try(() =>
        {
            var text = k == Platforms.YouTube ? $"{p.Targets[k].Title}\n\n{p.TextFor(k)}" : p.TextFor(k);
            try { Clipboard.SetDataObject(text, true); } catch (System.Runtime.InteropServices.ExternalException) { throw new UserError("Another program is using the clipboard. Try again."); }
            Toast("Text copied.");
        }));
        var compose = "https://x.com/intent/post?text=" + Uri.EscapeDataString(p.TextFor(k));
        switch (t.Status)
        {
            case "toset":
                var gone = t.Moved && Engine.ReachOf(k, p.At) == Reach.Beyond;
                if (!gone) { yield return copy; if (!t.Moved) foreach (var f in Files()) yield return f; }
                var url = k != Platforms.X ? Platforms.All[k].Url : t.Moved ? "https://x.com/compose/post/unsent/scheduled" : compose;
                yield return Ui.Btn("Open " + Platforms.All[k].Site, () => Ui.OpenWeb(url));
                yield return Ui.Btn(gone ? "I've deleted it" : t.Moved ? "I've changed it" : "I've scheduled it", () => Try(() => { Engine.MarkPlaced(p.Id, k); Toast("Noted."); }), "BtnGo");
                break;
            case "handed" when t.Manual:
                yield return Ui.Btn("I haven't scheduled it", () => Try(() => Engine.MarkNotPlaced(p.Id, k)));
                break;
            case "remind":
                yield return copy;
                foreach (var f in Files()) yield return f;
                yield return Ui.Btn("Open " + Platforms.Name(k), () => Ui.OpenWeb(k switch { Platforms.X => compose, Platforms.YouTube => "https://studio.youtube.com/", Platforms.Instagram => "https://www.instagram.com/", _ => "https://www.facebook.com/" }));
                yield return Ui.Btn("I've posted it", () => Try(() => Engine.MarkPosted(p.Id, k)), "BtnGo");
                break;
            case "failed" or "missed":
                var auto = Engine.WayOf(k, t) is Way.App or Way.HandOver;
                yield return Ui.Btn(!string.IsNullOrEmpty(t.RemoteId) ? "Check again" : !auto ? "Post by hand" : t.Status == "missed" ? "Post now" : "Try again", () => Try(() => Engine.TryAgain(p.Id, k)), "BtnGo");
                yield return Ui.Btn("Mark as posted", () => Try(() => Engine.MarkPosted(p.Id, k)));
                break;
            case "posted" when t.Url is { } link:
                yield return Ui.Btn("View", () => Ui.OpenWeb(link));
                break;
        }
    }

    // ---------- the question about late posts ----------
    void AskLate()
    {
        var late = Db.Posts.Where(p => !p.Draft && p.Targets.Values.Any(t => t.Status == "missed")).OrderBy(p => p.At).ToList();
        if (_editor is not null || !IsVisible) return;
        if (_late ? late.Count == 0 : late.All(p => _putOff.Contains(p.Id))) { if (_late) { _late = false; Shut(); } return; }
        _late = true;
        var one = late.Count == 1;
        void Send(IReadOnlyCollection<string> ids) => Try(() => { Engine.PostLate(ids); Toast(Engine.Net.IsOffline ? "It goes out as soon as you're back online." : "Sending it now."); });
        var rows = late.Select(p => (UIElement)Ui.Card(Ui.Col(
            Ui.Bold(_words.TitleOf(p)),
            Ui.Row(8, Ui.Text($"Due {Words.Stamp(p.At)}", 14, color: "Ink2"), Ui.Row(2, [.. p.Ordered().Where(t => t.Value.Status == "missed").Select(t => Ui.Code(t.Key))])),
            Ui.Wrap(8, Ui.Btn("Post now", () => Send([p.Id])), Ui.Btn("Reschedule", () => { _putOff.Add(p.Id); _late = false; Shut(); OpenPost(p.Id); })).At(t: 10)), "Soft")).ToArray();
        var box = Ui.Card(Ui.Col(
            Ui.Text(one ? "This post is late" : $"{late.Count} posts are late", 24, FontWeights.Bold),
            Ui.Text($"This computer was off or offline when {(one ? "it was" : "they were")} due.{(Engine.Net.IsOffline ? " You're still offline, so anything you post now goes out once the internet is back." : "")}"),
            Ui.Scroll(Ui.Col(8, rows)).At(t: 16),
            Ui.Wrap(8, one ? null : Ui.Btn("Post all now", () => Send([.. late.Select(p => p.Id)]), "BtnGo"), Ui.Btn("Decide later", PutOffLate)).At(t: 20)), radius: 20, pad: new Thickness(24, 22, 24, 24));
        ((ScrollViewer)((StackPanel)box.Child).Children[2]).MaxHeight = 380;
        (box.Width, box.HorizontalAlignment, box.VerticalAlignment) = (520, HorizontalAlignment.Center, VerticalAlignment.Center);
        Open(box);
    }
    void PutOffLate() { foreach (var p in Db.Posts.Where(p => p.Targets.Values.Any(t => t.Status == "missed"))) _putOff.Add(p.Id); _late = false; Shut(); }
}
