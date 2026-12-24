using System.Globalization;
using PostTimetable.Core;

namespace PostTimetable;

/// <summary>How dates, posts and their state are described.</summary>
sealed class Words(Engine engine)
{
    static CultureInfo C => CultureInfo.CurrentCulture;
    public static string Time(long ms) => Clock.Local(ms).ToString("t", C);
    public static string Day(long ms) => Clock.Local(ms).ToString("ddd d MMM", C);
    public static string Long(DateTime d) => d.ToString("dddd d MMMM", C);
    public static string Stamp(long ms) => $"{Day(ms)}, {Time(ms)}";
    public static string Hour(int h) => new DateTime(2026, 1, 1, h, 0, 0).ToString(C.DateTimeFormat.ShortTimePattern.Contains('H') ? "HH:00" : "h tt", C);
    public static string Posts(int n) => n == 1 ? "1 post" : $"{n} posts";
    public static string Files(int n) => n == 1 ? "1 file" : $"{n} files";
    public static string Size(long b) => b >= 1_000_000_000 ? $"{b / 1e9:0.0} GB" : b >= 1_000_000 ? $"{b / 1e6:0} MB" : b > 0 ? $"{Math.Max(1, b / 1000)} KB" : "0 MB";
    public static DateTime WeekStart(DateTime d) => d.Date.AddDays(-(((int)d.DayOfWeek - (int)C.DateTimeFormat.FirstDayOfWeek + 7) % 7));
    public static string Cap(string s) => s.Length == 0 ? s : char.ToUpper(s[0], C) + s[1..];
    public static string Join(IReadOnlyList<string> x) => x.Count < 2 ? string.Concat(x) : string.Join(", ", x.Take(x.Count - 1)) + " and " + x[^1];

    public string TitleOf(Post p)
    {
        var t = Alerts.TitleOf(p);
        return t == "Untitled post" && p.Media.Count > 0 && engine.Db.Media.TryGetValue(p.Media[0], out var m) && m.Name.Length > 0 ? m.Name : t;
    }
    public static bool IsAlert(Post p) => p.Targets.Values.Any(t => t.Status is "failed" or "missed");
    public static bool NeedsYou(Post p) => p.Targets.Values.Any(t => t.Status is "failed" or "missed" or "remind" or "toset");
    public static bool Movable(Post p) => !p.Draft && p.Targets.Values.Any(t => !t.IsPosted) && !p.IsBusy;

    public string Status(Post p, string k, Target t)
    {
        if (p.Draft) return "draft";
        var (name, theirs, ahead) = (Platforms.Name(k), Platforms.Scheduler(k), p.At > Clock.Now);
        switch (t.Status)
        {
            case "posted": return t.Assumed ? $"left to {theirs} for {Stamp(p.At)}" : $"posted {(t.PostedAt > 0 ? Stamp(t.PostedAt) : "")}";
            case "sending": return ahead ? $"going to {theirs} now" : "being sent now";
            case "handed":
                if (t.Manual) return $"you scheduled it on {name} for {Stamp(p.At)}";
                if (t.Stale && ahead) return $"{(engine.Net.IsOffline ? "offline, so " : "")}your change hasn't reached {name} yet";
                return ahead ? $"{theirs} has it and will release it on time" : $"with {name}, checking that it went out";
            case "toset": return !t.Moved ? "ready for you to schedule there" : engine.ReachOf(k, p.At) == Reach.Beyond ? $"delete the one you scheduled on {name}, because the new time is too far ahead" : $"change it on {name} too";
            case "remind": return "ready for you to post";
            case "missed": return "late. This computer was off or offline at the set time";
            case "failed": return t.Error ?? "failed";
        }
        if (t.Held) return ahead ? "waiting for the internet" : engine.Db.Settings.WhenOffline == "ask" && !t.Asap ? "waiting for the internet. You'll be asked when it's back" : "waiting for the internet. Goes out when it's back";
        if (t.Error is not null) return $"{t.Error} Trying again at {Time(t.NextTry)}.";
        var far = engine.ReachOf(k, p.At) == Reach.Beyond;
        return engine.WayOf(k, t) switch
        {
            Way.App => "Post Timetable will post it",
            Way.HandOver => far ? $"kept here until {Day(engine.OpensAt(k, p.At))}, then goes to {theirs}" : engine.ReachOf(k, p.At) == Reach.Soon ? "Post Timetable will post it" : $"going to {theirs}",
            Way.HandSet when far => $"kept here until {Day(engine.OpensAt(k, p.At))}, then you schedule it on {name}",
            _ => "will remind you to post",
        };
    }

    public string Summary(Post p)
    {
        var all = p.Ordered().ToList();
        var worst = all.Where(e => e.Value.Status is "failed" or "missed").Concat(all.Where(e => e.Value.Error is not null || e.Value.Held || e.Value.Status is "remind" or "toset" or "sending")).Take(1).ToList();
        if (worst.Count > 0) return $"{Platforms.Name(worst[0].Key)}: {Status(p, worst[0].Key, worst[0].Value)}";
        if (p.IsDone) return "Posted";
        return string.Join(", ", all.Select(e => e.Value.Status switch
        {
            "posted" => "",
            "handed" => $"With {Platforms.Scheduler(e.Key)}",
            _ => engine.WayOf(e.Key, e.Value) switch
            {
                Way.App => "Automatic",
                Way.HandOver or Way.HandSet when engine.ReachOf(e.Key, p.At) == Reach.Beyond => $"{Platforms.Name(e.Key)} from {Day(engine.OpensAt(e.Key, p.At))}",
                Way.HandOver => "Automatic",
                _ => "Reminder",
            },
        }).Where(s => s.Length > 0).Distinct());
    }

    public static string Tally(IReadOnlyCollection<Post> posts)
    {
        int done = posts.Count(p => p.IsDone), you = posts.Count(NeedsYou), rest = posts.Count - done - you;
        if (posts.Count > 1)
        {
            if (done == posts.Count) return "all posted";
            if (rest == posts.Count) return "all coming up";
            if (you == posts.Count) return "all waiting for you";
        }
        return string.Join(", ", new[] { done > 0 ? $"{done} posted" : "", rest > 0 ? $"{rest} coming up" : "", you > 0 ? $"{you} {(you == 1 ? "needs" : "need")} you" : "" }.Where(s => s.Length > 0));
    }
}
