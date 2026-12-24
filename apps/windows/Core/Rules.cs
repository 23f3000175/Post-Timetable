using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;

namespace PostTimetable.Core;

/// <summary>What a platform is called and what its own scheduler can do.</summary>
/// <param name="Api">Apps can fill the scheduler. The others are filled in by hand.</param>
/// <param name="SoonMinutes">Closer than this, the scheduler doesn't take a post.</param>
/// <param name="Days">How far ahead the scheduler goes. Can be changed in Settings.</param>
/// <param name="HardDays">A limit of the connection itself.</param>
public sealed record PlatformInfo(string Id, string Name, string Code, bool Api, int SoonMinutes, int Days, int? HardDays, string Site, string Url, int TextLimit);

public static class Platforms
{
    public const string YouTube = "youtube", Instagram = "instagram", X = "x", Facebook = "facebook";
    public static readonly string[] Order = [YouTube, Instagram, X, Facebook];
    public static readonly IReadOnlyDictionary<string, PlatformInfo> All = new[]
    {
        new PlatformInfo(YouTube, "YouTube", "YT", true, 5, 730, null, "YouTube Studio", "https://studio.youtube.com/", 5000),
        new PlatformInfo(Instagram, "Instagram", "IG", false, 30, 30, null, "Meta Business Suite", "https://business.facebook.com/latest/content_calendar", 2200),
        new PlatformInfo(X, "X", "X", false, 30, 540, null, "X", "https://x.com/compose/post", 280),
        new PlatformInfo(Facebook, "Facebook", "FB", true, 30, 30, 30, "Meta Business Suite", "https://business.facebook.com/latest/content_calendar", 63206),
    }.ToDictionary(p => p.Id);

    public static string Name(string p) => All[p].Name;
    public static string Scheduler(string p) => Name(p) + "'s scheduler";
}

public sealed record Findings(List<string> Errors, List<string> Notes);
public enum Reach { Soon, In, Beyond }
/// <summary>App: this app posts it. Remind: the user posts it. HandOver: this app fills the platform's scheduler. HandSet: the user fills it.</summary>
public enum Way { App, Remind, HandOver, HandSet }

public static partial class Rules
{
    [GeneratedRegex(@"\bhttps?://\S+|\b(?:[a-z0-9-]+\.)+(?:com|org|net|in|io|co|gg|tv|me|app|dev|ly|be|ai|xyz|info|store|shop)\b(?:/\S*)?", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Links();
    [GeneratedRegex(@"#[\p{L}\p{N}_]+")]
    private static partial Regex Hashtags();

    public static bool HasLink(string text) => Links().IsMatch(text);

    /// <summary>X counts links as 23, and emoji and most non-Latin letters as 2.</summary>
    public static int XLength(string text)
    {
        var n = Links().Count(text) * 23;
        var rest = StringInfo.GetTextElementEnumerator(Links().Replace(text.Normalize(NormalizationForm.FormC), ""));
        while (rest.MoveNext())
        {
            var g = rest.GetTextElement();
            if (g.EnumerateRunes().Any(IsPictograph)) { n += 2; continue; }
            foreach (var r in g.EnumerateRunes())
            {
                var c = r.Value;
                n += c <= 4351 || c is >= 8192 and <= 8205 or >= 8208 and <= 8223 or >= 8242 and <= 8247 ? 1 : 2;
            }
        }
        return n;
    }

    private static bool IsPictograph(Rune r) => r.Value is >= 0x1F000 and <= 0x1FAFF or >= 0x2600 and <= 0x27BF or >= 0x2300 and <= 0x23FF
        or >= 0x2B00 and <= 0x2BFF or >= 0x2190 and <= 0x21FF or 0x3030 or 0x303D or 0x3297 or 0x3299 or 0x203C or 0x2049 or 0x2122 or 0x2139 or 0x20E3;

    public static int LengthOf(string platform, string text) => platform == Platforms.X ? XLength(text) : text.EnumerateRunes().Count();
    public static int LimitOf(string platform, Settings s) => platform == Platforms.X && s.XLong ? 25000 : Platforms.All[platform].TextLimit;

    /// <summary>What each platform would refuse (errors) and what is worth knowing (notes).</summary>
    public static Dictionary<string, Findings> Check(Post post, IReadOnlyDictionary<string, MediaItem> media, Settings settings)
    {
        var result = new Dictionary<string, Findings>();
        var items = post.Media.Where(media.ContainsKey).Select(id => media[id]).ToList();
        var videos = items.Where(m => m.Kind == "video").ToList();
        var gifs = items.Count(m => m.Type == "image/gif");
        var photos = items.Count - videos.Count;
        foreach (var (p, t) in post.Ordered())
        {
            List<string> errors = [], notes = [];
            var text = post.TextFor(p);
            int limit = LimitOf(p, settings), length = LengthOf(p, text);
            if (length > limit) errors.Add($"The text is {length - limit:N0} over the {limit:N0} limit.");
            switch (p)
            {
                case Platforms.YouTube:
                    var title = (t.Title ?? "").Trim();
                    if (videos.Count != 1 || items.Count != 1) errors.Add("YouTube needs exactly one video and nothing else.");
                    if (title.Length == 0) errors.Add("Add a video title.");
                    if (title.EnumerateRunes().Count() > 100) errors.Add("The title can be 100 characters at most.");
                    if ((title + text).AsSpan().IndexOfAny('<', '>') >= 0) errors.Add("YouTube doesn't allow < or > in the title or description.");
                    if ((t.Tags ?? "").Length > 500) errors.Add("Tags can be 500 characters in total.");
                    break;
                case Platforms.Instagram:
                    if (items.Count == 0) errors.Add("Instagram needs a photo or video.");
                    if (items.Count > 10) errors.Add("Instagram takes 10 photos or videos at most.");
                    if (gifs > 0) errors.Add("Instagram doesn't accept GIFs. Use a video or photo.");
                    if (Hashtags().Count(text) > 30) errors.Add("Instagram allows 30 hashtags at most.");
                    if (items.Any(m => m is { Kind: "image", W: > 0, H: > 0 } && ((double)m.W!.Value / m.H!.Value is < 0.795 or > 1.92)))
                        errors.Add("One photo is too tall or too wide. Crop it to between 4:5 and 1.91:1.");
                    if (items.Count == 1 && videos.Count == 1 && videos[0].Duration is > 0 and (< 3 or > 900)) errors.Add("Reels must be between 3 seconds and 15 minutes.");
                    break;
                case Platforms.X:
                    if (string.IsNullOrWhiteSpace(text) && items.Count == 0) errors.Add("Write something or add a photo or video.");
                    var moving = videos.Count + gifs;
                    if (moving > 1 || (moving == 1 && items.Count > 1)) errors.Add("X takes up to 4 photos, or one video, or one GIF.");
                    else if (photos > 4) errors.Add("X takes 4 photos at most.");
                    if (HasLink(text)) notes.Add("X charges about $0.20 for a post with a link, and about $0.015 without one.");
                    break;
                case Platforms.Facebook:
                    if (string.IsNullOrWhiteSpace(text) && items.Count == 0) errors.Add("Write something or add a photo or video.");
                    if (videos.Count > 0 && items.Count > 1) errors.Add("Facebook takes several photos, or one video, but not both.");
                    break;
            }
            result[p] = new Findings(errors, notes);
        }
        return result;
    }

    // ---------- who publishes ----------
    public static int DaysFor(string p, Settings s, bool connected)
    {
        var days = s.Days.TryGetValue(p, out var d) && d > 0 ? d : Platforms.All[p].Days;
        return connected && Platforms.All[p].HardDays is { } hard ? Math.Min(days, hard) : days;
    }

    public static string PickFor(string p, Target t, Settings s, bool connected)
    {
        // YouTube's scheduler can only release a video to everyone.
        if (p == Platforms.YouTube && connected && t.Visibility != "public") return "app";
        return t.Via ?? (s.Via.TryGetValue(p, out var v) ? v : p == Platforms.YouTube && connected ? "platform" : "app");
    }

    public static Way WayOf(string p, Target t, Settings s, bool connected)
    {
        if (t.ByHand) return Way.Remind;
        if (t.Beyond != "app" && PickFor(p, t, s, connected) == "platform") return connected && Platforms.All[p].Api ? Way.HandOver : Way.HandSet;
        return connected ? Way.App : Way.Remind;
    }

    private static long OpensAfter(string p, Settings s, bool connected) => DaysFor(p, s, connected) * Clock.Day - Clock.Hour;
    /// <summary>Can the platform's scheduler take this time?</summary>
    public static Reach ReachOf(string p, long when, Settings s, bool connected, long? now = null)
    {
        var lead = when - (now ?? Clock.Now);
        if (lead < Platforms.All[p].SoonMinutes * Clock.Minute) return Reach.Soon;
        return lead > OpensAfter(p, s, connected) ? Reach.Beyond : Reach.In;
    }
    public static long OpensAt(string p, long when, Settings s, bool connected) => when - OpensAfter(p, s, connected);

    /// <summary>The app's copies whose posts have all gone out everywhere, at least this many hours ago.</summary>
    public static List<string> SpentMedia(IEnumerable<Post> posts, IReadOnlyDictionary<string, MediaItem> media, double hours, long now)
    {
        var last = new Dictionary<string, double>();
        foreach (var p in posts)
        {
            var done = !p.Draft && p.IsDone ? p.Targets.Values.Max(t => t.PostedAt > 0 ? t.PostedAt : p.At) : double.PositiveInfinity;
            foreach (var id in p.Media) last[id] = Math.Max(last.GetValueOrDefault(id), done);
        }
        return [.. last.Where(e => media.TryGetValue(e.Key, out var m) && m.Gone == 0 && m.Path is null && e.Value + hours * Clock.Hour <= now).Select(e => e.Key)];
    }
}
