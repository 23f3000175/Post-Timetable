namespace PostTimetable.Core;

/// <summary>What the user entered in the editor.</summary>
public sealed class PostEdit
{
    public string Caption { get; set; } = "";
    public List<string> Media { get; set; } = [];
    public Dictionary<string, Target> Targets { get; set; } = [];
    public long? When { get; set; }
    public bool Draft { get; set; }
}

/// <summary>
/// Checks the timetable every few seconds and sends whatever is due.
/// Everything here runs on one thread (the window's); only network and disk work happen elsewhere.
/// </summary>
public sealed class Engine
{
    private static readonly long[] RetryAfter = [60_000, 300_000, 900_000];
    private static long Late => (long)(120_000 * Clock.Scale); // anything sooner counts as on time
    private readonly HashSet<string> _active = [];
    private readonly Dictionary<string, Func<Post, long?, Task<Published>>> _publishers;

    public Store Store { get; }
    public Connectivity Net { get; }
    public Finder Finder { get; }
    public YouTube YouTube { get; }
    public Meta Meta { get; }
    public XApi X { get; }
    public Database Db => Store.Db;
    /// <summary>Raised after each check, so alerts can be updated.</summary>
    public event Action? Ticked;

    public Engine(Store store)
    {
        Store = store;
        Net = new Connectivity(store.Poke);
        Finder = new Finder(store);
        (YouTube, Meta, X) = (new YouTube(store, Net), new Meta(store), new XApi(store));
        _publishers = new() { [Platforms.YouTube] = YouTube.Publish, [Platforms.Instagram] = Meta.PublishInstagram, [Platforms.Facebook] = Meta.PublishFacebook, [Platforms.X] = X.Publish };
    }

    public bool Connected(string p) => Db.Accounts.ContainsKey(p);
    public Way WayOf(string p, Target t) => Rules.WayOf(p, t, Db.Settings, Connected(p));
    public Reach ReachOf(string p, long when) => Rules.ReachOf(p, when, Db.Settings, Connected(p));
    public long OpensAt(string p, long when) => Rules.OpensAt(p, when, Db.Settings, Connected(p));

    public void Start()
    {
        foreach (var t in Db.Posts.SelectMany(p => p.Targets.Values).Where(t => t.Status == "sending"))
            (t.Status, t.Error) = ("failed", "The app closed while this was being sent. Look on the platform first, and only try again if the post isn't there.");
        Store.DropUnusedMedia(Clock.Day);
        Store.Save();
        Tick();
        Housekeeping();
    }

    /// <summary>Once a minute.</summary>
    public void Housekeeping()
    {
        _ = Finder.CheckFiles();
        Store.DeleteSpent(Db.Settings.DeleteAfterHours);
        Store.DropUnusedMedia(Clock.Day);
    }

    private bool MustAsk(long late) => late > Late && (Db.Settings.WhenOffline == "ask" || (Db.Settings.GraceMinutes > 0 && late > Db.Settings.GraceMinutes * Clock.Minute));

    // ---------- the clock ----------
    public void Tick()
    {
        var now = Clock.Now;
        var changed = false;
        foreach (var post in Db.Posts.ToList())
        {
            if (post.Draft || post.When is not { } when) continue;
            foreach (var (p, t) in post.Targets.ToList())
            {
                var key = post.Id + p;
                if (_active.Contains(key)) continue;
                var way = WayOf(p, t);
                var auto = way is Way.App or Way.HandOver;

                if (t.Status == "handed" && t.Manual)
                {
                    if (when <= now) { (t.Status, t.PostedAt, t.Assumed) = ("posted", when, true); changed = true; }
                    continue;
                }
                if (t.Status == "toset")
                {
                    if (when <= now) { t.Status = "remind"; changed = true; }
                    else if (!t.Moved && way != Way.HandSet) { t.Status = "waiting"; changed = true; }
                    continue;
                }
                if (t.Status == "handed")
                {
                    if (t.NextTry > now || !(t.Stale || now > when) || Net.Online(Tick) != true) continue;
                    if (t.Stale) _ = Run(key, p, t, () => Amend(post, p, t));
                    else if (now > when + 60_000 * Clock.Scale || t.Asap) _ = Run(key, p, t, () => Confirm(post, p, t));
                    continue;
                }
                if (t.Status != "waiting" || t.NextTry > now) continue;

                if (when <= now)
                {
                    if (!auto) { t.Status = "remind"; changed = true; continue; }
                    var ask = !t.Asap && MustAsk(now - when);
                    // The computer was off or asleep: ask straight away.
                    if (ask && !t.Held && t.Attempts == 0) { t.Status = "missed"; changed = true; continue; }
                    var up = Net.Online(Tick);
                    if (up is null) continue;
                    if (up == false) { if (!t.Held) { t.Held = true; changed = true; } continue; }
                    // The internet was down while the app was running: ask now that it's back.
                    if (ask && t.Held) { (t.Status, t.Held) = ("missed", false); changed = true; continue; }
                    _ = Run(key, p, t, () => Send(post, p, t, null));
                }
                else if (way is Way.HandOver or Way.HandSet)
                {
                    // Too far ahead stays here until the platform's scheduler can take it.
                    if (Rules.ReachOf(p, when, Db.Settings, Connected(p), now) != Reach.In) continue;
                    if (way == Way.HandSet) { (t.Status, t.Quiet) = ("toset", now - t.EditedAt < 15_000); changed = true; }
                    else if (Net.Online(Tick) == true) _ = Run(key, p, t, () => Send(post, p, t, when));
                }
            }
        }
        if (changed) Store.Save();
        Ticked?.Invoke();
    }

    private async Task Run(string key, string p, Target t, Func<Task> job)
    {
        _active.Add(key);
        try { await job(); }
        catch (Exception e)
        {
            var known = e as PublishError;
            // No internet isn't a failed try. Hold the post until the connection is back.
            if (known is { Retry: true } && !await Net.Check())
            {
                (t.Held, t.Error, t.NextTry) = (true, null, 0);
                if (t.Status == "sending") t.Status = "waiting";
                return;
            }
            t.Attempts++;
            t.Error = known?.Message ?? $"Something went wrong: {e.Message}";
            var again = known is { Retry: true } && t.Attempts <= RetryAfter.Length;
            if (known is { Reconnect: true } && Db.Accounts.TryGetValue(p, out var a)) a.Problem = known.Message;
            if (again) t.NextTry = Clock.Now + (long)(RetryAfter[t.Attempts - 1] * Clock.Scale);
            if (t.Status == "sending") t.Status = again ? "waiting" : "failed";
            else if (!again) t.Status = "failed";
        }
        finally
        {
            _active.Remove(key);
            Store.Save();
            Ticked?.Invoke();
        }
    }

    private async Task Send(Post post, string p, Target t, long? publishAt)
    {
        (t.Status, t.Held, t.Error) = ("sending", false, null);
        Store.Save();
        foreach (var m in post.Media.Select(id => Db.Media[id]).Where(m => m.Path is not null))
        {
            m.Missing = !await Finder.Locate(m);
            if (m.Missing) throw new PublishError($"\"{m.Name}\" isn't on this computer any more. It was at {m.Path}. Put it back and try again, or add the file again.");
        }
        Published r;
        try { r = await _publishers[p](post, publishAt); }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException or UnauthorizedAccessException) { throw new PublishError($"A file in this post can't be opened: {e.Message}"); }
        (t.RemoteId, t.Url, t.Video, t.Attempts, t.NextTry) = (r.RemoteId, r.Url, r.Video, 0, 0);
        if (Db.Accounts.TryGetValue(p, out var a)) a.Problem = null;
        if (publishAt is not null)
        {
            t.Status = "handed";
            // The time may have been changed during the upload.
            if (post.When != publishAt) t.Stale = true;
            return;
        }
        if (p == Platforms.YouTube && t.Visibility != "private")
        {
            // Look again shortly: YouTube locks uploads from unaudited projects to private.
            (t.Status, t.NextTry) = ("handed", Clock.Now + (long)(90_000 * Clock.Scale));
            return;
        }
        (t.Status, t.PostedAt) = ("posted", Clock.Now);
    }

    private void Needs(string p)
    {
        if (!Connected(p)) throw new PublishError($"Reconnect {Platforms.Name(p)} in Accounts, so the app can check on this post.");
    }

    /// <summary>Pass a new time or new text on to a platform that already holds the post.</summary>
    private async Task Amend(Post post, string p, Target t)
    {
        Needs(p);
        var (redo, when) = (t.Redo, post.At);
        t.Stale = false;
        try
        {
            if (p == Platforms.YouTube)
            {
                var later = when > Clock.Now + 60_000;
                await YouTube.Update(post, later ? when : null);
                if (!later) (t.Status, t.PostedAt) = ("posted", Clock.Now);
            }
            else if (!redo && Rules.ReachOf(p, when, Db.Settings, true) == Reach.In) await Meta.MoveScheduled(t, when);
            else
            {
                // Take it back. It is handed over again, or posted from here, when it's time.
                await Meta.Unschedule(t);
                (t.Status, t.RemoteId, t.Url, t.Redo, t.Stale) = ("waiting", null, null, false, false);
                SetBeyond(post);
            }
            (t.Error, t.Attempts) = (null, 0);
        }
        catch (PublishError e) when (e.Live) { (t.Status, t.PostedAt, t.Error) = ("posted", Clock.Now, null); }
        catch { t.Stale = true; throw; }
    }

    private async Task Confirm(Post post, string p, Target t)
    {
        Needs(p);
        var privacy = p == Platforms.YouTube ? await YouTube.Privacy(t.RemoteId!) : null;
        if (p == Platforms.YouTube ? privacy == t.Visibility : await Meta.IsLive(t)) { (t.Status, t.PostedAt, t.Error) = ("posted", Clock.Now, null); return; }
        // Platforms can be a few minutes late.
        if (!t.Asap && Clock.Now < post.At + 15 * Clock.Minute * Clock.Scale) { t.NextTry = Clock.Now + (long)(120_000 * Clock.Scale); return; }
        t.Status = "failed";
        t.Error = p == Platforms.Facebook ? "Facebook has this post but hasn't published it. Open Meta Business Suite to see why."
            : privacy is not null ? "YouTube has the video but kept it private. That happens until Google has audited your API project. Open it in YouTube Studio and change it there."
            : "The video is no longer on YouTube.";
    }

    private async Task TakeBack(string p, Target t)
    {
        Needs(p);
        if (p == Platforms.YouTube) await YouTube.Hold(t.RemoteId!); else await Meta.Unschedule(t);
    }

    // ---------- what the user does ----------
    private Post Get(string id) => Db.Posts.Find(p => p.Id == id) ?? throw new UserError("That post no longer exists.");

    private static void Free(Post post)
    {
        if (post.IsBusy) throw new UserError("This post is being sent right now. Try again in a moment.", busy: true);
        // The platform is releasing it about now, so changes would come too late.
        if (post.Targets.Values.Any(t => t is { Status: "handed", Manual: false }) && post.At <= Clock.Now + 60_000)
            throw new UserError("This post is going out right now. Try again in a few minutes.", busy: true);
    }

    public async Task<Post> Create(PostEdit edit)
    {
        var post = new Post { Id = Store.NewId(), CreatedAt = Clock.Now, Draft = true };
        await Apply(post, edit);
        Db.Posts.Add(post);
        Store.Save(); Tick();
        return post;
    }

    public async Task Update(string id, PostEdit edit)
    {
        await Apply(Get(id), edit);
        Store.DropUnusedMedia(Clock.Hour);
        Store.Save(); Tick();
    }

    private async Task Apply(Post post, PostEdit edit)
    {
        Free(post);
        if (edit.Media.Any(m => !Db.Media.TryGetValue(m, out var x) || x.Gone > 0)) throw new UserError("A photo or video in this post has been deleted from the app. Remove it here and add it again.");
        // Platforms that already have the file don't need it again. Facebook does, if the post changes.
        bool Uses(string p) => edit.Targets.ContainsKey(p) && !(post.Targets.TryGetValue(p, out var old) && (old.IsPosted || old.Manual || (p == Platforms.YouTube && old.IsHeld)));
        if (!edit.Draft && Platforms.Order.Any(Uses) && edit.Media.Select(m => Db.Media[m]).FirstOrDefault(m => m.Path is not null && !File.Exists(m.Path)) is { } lost)
            throw new UserError($"\"{lost.Name}\" isn't at {lost.Path} any more. Put it back, or remove it here and add it again.");
        var swapped = !edit.Media.SequenceEqual(post.Media);
        if (swapped && edit.Targets.ContainsKey(Platforms.YouTube) && post.Targets.GetValueOrDefault(Platforms.YouTube)?.IsHeld == true)
            throw new UserError("YouTube already has this video, so the file can't be swapped. Turn off YouTube for this post, or make a new post.");

        Post Build()
        {
            var targets = new Dictionary<string, Target>();
            foreach (var p in Platforms.Order)
            {
                post.Targets.TryGetValue(p, out var old);
                if (old is { IsPosted: true }) { targets[p] = old; continue; }
                if (!edit.Targets.TryGetValue(p, out var want)) continue;
                var t = old?.Clone() ?? new Target();
                t.Text = want.Text;
                static string? Choice(string? v) => v is "app" or "platform" ? v : null;
                if (old is null || (!old.IsHeld && !old.Manual)) (t.ByHand, t.Via) = (want.ByHand, Choice(want.Via));
                t.BeyondPick = Choice(want.BeyondPick);
                if (p == Platforms.YouTube)
                    (t.Title, t.Tags, t.Category, t.Privacy, t.Kids) = (want.Title ?? "", want.Tags ?? "", int.TryParse(want.Category, out _) ? want.Category : "22", want.Privacy is "unlisted" or "private" ? want.Privacy : "public", want.Kids);
                targets[p] = t;
            }
            return new Post { Id = post.Id, CreatedAt = post.CreatedAt, Caption = edit.Caption, Media = [.. edit.Media], Targets = targets, Draft = edit.Draft, When = edit.When };
        }

        var next = Build();
        if (!next.Draft)
        {
            if (next.Targets.Count == 0) throw new UserError("Pick at least one place to post.");
            if (next.When is not { } when) throw new UserError("Pick a date and time.");
            var open = new Post { Caption = next.Caption, Media = next.Media, Targets = next.Targets.Where(t => !t.Value.IsPosted).ToDictionary() };
            if (open.Targets.Count > 0 && when < Clock.Now - 60_000) throw new UserError("That time has already passed.");
            foreach (var (p, f) in Rules.Check(open, Db.Media, Db.Settings)) if (f.Errors.Count > 0) throw new UserError($"{Platforms.Name(p)}: {f.Errors[0]}");
        }
        else if (Platforms.Order.FirstOrDefault(k => next.Targets.ContainsKey(k) && post.Targets.TryGetValue(k, out var o) && (o.IsHeld || o.Manual)) is { } has)
            throw new UserError($"{Platforms.Name(has)} already has this post, so it can't go back to being a draft. Turn off {Platforms.Name(has)} first.");

        // Take it off platforms that were turned off, before anything changes here.
        var drop = Platforms.Order.Where(p => post.Targets.TryGetValue(p, out var o) && o.IsHeld && !next.Targets.ContainsKey(p)).ToList();
        if (drop.Count > 0)
        {
            foreach (var p in drop) { await TakeBack(p, post.Targets[p]); post.Targets.Remove(p); Store.Save(); }
            Free(post);
            next = Build();
        }
        var before = post.Targets.Keys.ToDictionary(p => p, post.TextFor);
        var moved = post.When != next.When;
        (post.Caption, post.Media, post.Targets, post.Draft, post.When) = (next.Caption, next.Media, next.Targets, next.Draft, next.When);
        Rearm(post, moved, p => swapped || (before.TryGetValue(p, out var text) && text != post.TextFor(p)));
    }

    /// <summary>Posts further ahead than the platform allows: remember who should publish them.</summary>
    private void SetBeyond(Post post)
    {
        foreach (var (p, t) in post.Targets)
        {
            if (t.Status != "waiting") continue;
            var far = post.When is { } when && !t.ByHand && Rules.PickFor(p, t, Db.Settings, Connected(p)) == "platform" && ReachOf(p, when) == Reach.Beyond;
            t.Beyond = far ? t.BeyondPick ?? Db.Settings.Beyond : null;
        }
    }

    /// <summary>After an edit or a new time, everything that hasn't gone out gets a fresh start.</summary>
    private void Rearm(Post post, bool moved, Func<string, bool>? rewritten = null)
    {
        foreach (var (p, t) in post.Targets)
        {
            if (t.IsPosted || t.Status == "sending") continue;
            var rewrote = rewritten?.Invoke(p) ?? false;
            (t.Attempts, t.NextTry, t.Error, t.Asap, t.Held, t.EditedAt) = (0, 0, null, false, false, Clock.Now);
            if (!string.IsNullOrEmpty(t.RemoteId))
            {
                // YouTube takes every change. Facebook takes a new time, but other changes mean handing it over again.
                t.Status = "handed";
                t.Stale |= p == Platforms.YouTube || moved || rewrote;
                t.Redo |= p == Platforms.Facebook && rewrote;
            }
            else if (t.Manual || t.Moved)
            {
                if (moved || rewrote) (t.Status, t.Manual, t.Moved, t.Quiet) = ("toset", false, true, true);
            }
            else t.Status = "waiting";
        }
        SetBeyond(post);
    }

    public async Task Delete(string id)
    {
        var post = Get(id);
        Free(post);
        foreach (var (p, t) in post.Targets.ToList())
            if (t.IsHeld && t.Status == "handed") { await TakeBack(p, t); post.Targets.Remove(p); Store.Save(); }
        Db.Posts.Remove(post);
        Store.DropUnusedMedia(Clock.Hour);
        Store.Save(); Tick();
    }

    public void Reschedule(IReadOnlyCollection<(string Id, long When)> moves)
    {
        if (moves.Count == 0) throw new UserError("Nothing to move.");
        var todo = moves.Select(m => (Post: Get(m.Id), m.When)).ToList();
        foreach (var (post, when) in todo)
        {
            if (when < Clock.Now - 60_000) throw new UserError("That time has already passed.");
            if (post.Draft) throw new UserError("Open the draft to schedule it.");
            if (post.Targets.Values.All(t => t.IsPosted)) throw new UserError("That post has already gone out. Duplicate it to post it again.");
            // Before its time, only an early hand-over can be running, and that copes with a new time.
            if (post.At <= Clock.Now || !post.IsBusy) Free(post);
        }
        foreach (var (post, when) in todo) { var moved = post.When != when; post.When = when; Rearm(post, moved); }
        Store.Save(); Tick();
    }

    public void PostNow(string id)
    {
        var post = Get(id);
        if (post.Draft) throw new UserError("Schedule the draft first.");
        Free(post);
        post.When = Clock.Now;
        Rearm(post, true);
        foreach (var t in post.Targets.Values) t.Asap = true;
        Store.Save(); Tick();
    }

    private Target On(string id, string p, params string[] allowed)
    {
        var t = Get(id).Targets.GetValueOrDefault(p);
        return t is not null && allowed.Contains(t.Status) ? t : throw new UserError("That has changed in the meantime.");
    }

    public void TryAgain(string id, string p)
    {
        var t = On(id, p, "failed", "missed", "remind");
        (t.Status, t.Attempts, t.NextTry, t.Error, t.Asap, t.Held) = (string.IsNullOrEmpty(t.RemoteId) ? "waiting" : "handed", 0, 0, null, Get(id).At <= Clock.Now, false);
        Store.Save(); Tick();
    }

    public void MarkPosted(string id, string p)
    {
        var t = On(id, p, "waiting", "handed", "toset", "remind", "missed", "failed");
        (t.Status, t.PostedAt, t.Error) = ("posted", Clock.Now, null);
        Store.Save(); Tick();
    }

    /// <summary>"I've scheduled it": it now sits in the platform's own scheduler.</summary>
    public void MarkPlaced(string id, string p)
    {
        var t = On(id, p, "toset");
        var post = Get(id);
        // Moved too far ahead: it was removed from there, so keep it here for now.
        if (t.Moved && ReachOf(p, post.At) == Reach.Beyond) { (t.Status, t.Moved) = ("waiting", false); SetBeyond(post); }
        else (t.Status, t.Manual, t.Moved) = ("handed", true, false);
        Store.Save(); Tick();
    }

    public void MarkNotPlaced(string id, string p)
    {
        var t = On(id, p, "handed");
        if (!t.Manual) throw new UserError("Nothing to change.");
        (t.Status, t.Manual, t.Quiet) = ("toset", false, true);
        Store.Save(); Tick();
    }

    /// <summary>The answer to "post it now?". Only touches posts that are still waiting for one.</summary>
    public void PostLate(IReadOnlyCollection<string> ids)
    {
        foreach (var t in Db.Posts.Where(p => ids.Contains(p.Id)).SelectMany(p => p.Targets.Values).Where(t => t.Status == "missed"))
            (t.Status, t.Asap, t.Held, t.Attempts, t.NextTry, t.Error) = ("waiting", true, false, 0, 0, null);
        Store.Save(); Tick();
    }

    public void ChangeSettings(Action<Settings> change)
    {
        change(Db.Settings);
        foreach (var post in Db.Posts.Where(p => !p.Draft)) SetBeyond(post);
        Store.Save(); Tick();
        Store.DeleteSpent(Db.Settings.DeleteAfterHours);
    }

    public void Connect(string p, Account a) { Db.Accounts[p] = a; Store.Save(); Tick(); }
    public void Disconnect(string p) { Db.Accounts.Remove(p); Store.Save(); Tick(); }

    public void UsePage(MetaPage g)
    {
        Db.Accounts[Platforms.Facebook] = new Account { Label = g.Name, PageId = g.Id, Token = g.Token, ConnectedAt = Clock.Now };
        if (g.InstagramId is not null) Db.Accounts[Platforms.Instagram] = new Account { Label = "@" + g.InstagramName, IgId = g.InstagramId, Token = g.Token, ConnectedAt = Clock.Now };
        else Db.Accounts.Remove(Platforms.Instagram);
        Store.Save(); Tick();
    }
}
