namespace PostTimetable.Core;

public enum AlertKind { Missed, ToSet, Lost, Remind }
public sealed record Alert(AlertKind Kind, string Title, string Body, IReadOnlyList<(string Key, string Label)> Buttons, IReadOnlyList<string> PostIds);

public interface IAlertView
{
    void Show(Alert alert);
    void Close(AlertKind kind);
}

/// <summary>Decides when to alert. Each kind alerts once for every new set of posts, and closes when nothing is left.</summary>
public sealed class Alerts(Engine engine, IAlertView view)
{
    private readonly Dictionary<AlertKind, HashSet<string>> _known = [];

    public static string TitleOf(Post p)
    {
        var t = p.Targets.GetValueOrDefault(Platforms.YouTube)?.Title is { Length: > 0 } y ? y : p.Caption.Length > 0 ? p.Caption : p.Targets.Values.Select(x => x.Text).FirstOrDefault(x => !string.IsNullOrEmpty(x)) ?? "";
        t = t.Trim().Split('\n')[0].Trim();
        return t.Length > 0 ? t : "Untitled post";
    }

    public static bool IsLost(Post p, Database db) => p.Media.Any(m => db.Media.TryGetValue(m, out var x) && x.Missing) && p.Targets.Values.Any(t => t.Status is not ("posted" or "failed" or "handed"));

    private bool Counts(Post p, AlertKind kind) => kind switch
    {
        AlertKind.Lost => IsLost(p, engine.Db),
        AlertKind.Missed => p.Targets.Values.Any(t => t.Status == "missed"),
        AlertKind.ToSet => p.Targets.Values.Any(t => t is { Status: "toset", Quiet: false }),
        _ => p.Targets.Values.Any(t => t.Status == "remind"),
    };

    public void Update()
    {
        foreach (var kind in Enum.GetValues<AlertKind>())
        {
            var posts = engine.Db.Posts.Where(p => !p.Draft && Counts(p, kind)).ToList();
            var known = _known.GetValueOrDefault(kind) ?? [];
            var fresh = posts.Any(p => !known.Contains(p.Id));
            var gone = known.Count > 0 && posts.Count == 0;
            _known[kind] = posts.Select(p => p.Id).ToHashSet();
            if (gone) view.Close(kind);
            if (fresh) view.Show(Make(kind, posts));
        }
    }

    private static Alert Make(AlertKind kind, List<Post> posts)
    {
        var n = posts.Count;
        var body = string.Join('\n', posts.Take(4).Select(TitleOf)) + (n > 4 ? $"\nand {n - 4} more" : "");
        string Where(string status) => string.Join(", ", posts[0].Ordered().Where(t => t.Value.Status == status).Select(t => Platforms.Name(t.Key)));
        (string, string) open = ("open", "Open");
        var ids = posts.Select(p => p.Id).ToList();
        return kind switch
        {
            AlertKind.Missed => new(kind, n == 1 ? "A post is late. Post it now?" : $"{n} posts are late. Post them now?", body, [("post", n == 1 ? "Post now" : "Post all now"), ("open", "Choose")], ids),
            AlertKind.Lost => new(kind, n == 1 ? "A scheduled post's file is missing" : $"{n} scheduled posts have missing files", body, [open], ids),
            AlertKind.ToSet => new(kind, n == 1 ? $"Schedule a post on {Where("toset")}" : $"{n} posts are ready to schedule", body, [open], ids),
            _ => new(kind, n == 1 ? $"Time to post on {Where("remind")}" : $"{n} posts are ready for you to post", body, [open], ids),
        };
    }
}
