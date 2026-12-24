using System.Net.Http.Headers;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace PostTimetable.Core;

public sealed record MetaPage(string Id, string Name, string Token, string? InstagramId, string? InstagramName);

/// <summary>Facebook Pages and Instagram share one sign-in from Meta.</summary>
public sealed partial class Meta(Store store)
{
    private const string Fb = Platforms.Facebook, Ig = Platforms.Instagram;
    [GeneratedRegex(@"https?://\S+")] private static partial Regex FirstLink();

    private static string Query(params (string Key, string Value)[] q) => string.Join('&', q.Select(x => $"{x.Key}={Uri.EscapeDataString(x.Value)}"));
    private static Task<JsonNode> Get(string p, string path, params (string, string)[] q) => Web.Call(p, Web.Request(HttpMethod.Get, $"{Endpoints.Graph}/{path}?{Query(q)}"));
    private Account Page => store.Db.Accounts[Fb];

    private StreamContent FileOf(MediaItem m)
    {
        var c = new StreamContent(new FileStream(store.PathOf(m), FileMode.Open, FileAccess.Read, FileShare.Read, 1 << 16, FileOptions.Asynchronous), 1 << 16);
        c.Headers.ContentType = new MediaTypeHeaderValue(m.Type);
        c.Headers.ContentLength = m.Size;
        return c;
    }

    private static MultipartFormDataContent Parts(params (string Key, string Value)[] fields)
    {
        var f = new MultipartFormDataContent("PostTimetable" + Store.NewId());
        foreach (var (k, v) in fields) { var c = new StringContent(v); c.Headers.ContentType = null; f.Add(c, $"\"{k}\""); }
        return f;
    }

    /// <summary>Upload a photo to the Page without showing it. Facebook posts attach it, and Instagram uses its web address.</summary>
    private async Task<string> HiddenPhoto(string p, MediaItem m)
    {
        var f = Parts(("access_token", Page.Token!), ("published", "false"), ("temporary", "true"));
        f.Add(FileOf(m), "\"source\"", $"\"{m.File}\"");
        return (string)(await Web.Call(p, Web.Request(HttpMethod.Post, $"{Endpoints.Graph}/{Page.PageId}/photos", f)))["id"]!;
    }

    /// <param name="publishAt">Give the post to Facebook's own scheduler instead of publishing it now.</param>
    public async Task<Published> PublishFacebook(Post post, long? publishAt)
    {
        var message = post.TextFor(Fb);
        var items = post.Media.Select(id => store.Db.Media[id]).ToList();
        (string, string)[] later = publishAt is { } at ? [("published", "false"), ("scheduled_publish_time", (at / 1000).ToString())] : [];
        var warn = publishAt is null ? null : "The connection dropped while Facebook was taking this post. Look at the planner in Meta Business Suite first, and only try again if the post isn't there.";
        if (items.FirstOrDefault()?.Kind == "video")
        {
            var f = Parts([("access_token", Page.Token!), ("description", message), .. later]);
            f.Add(FileOf(items[0]), "\"source\"", $"\"{items[0].File}\"");
            var id = (string)(await Web.Call(Fb, Web.Request(HttpMethod.Post, $"{Endpoints.GraphVideo}/{Page.PageId}/videos", f), final: true, warn))["id"]!;
            return new Published(id, "https://www.facebook.com/" + id, Video: true);
        }
        List<(string, string?)> body = [("message", message), ("access_token", Page.Token), .. later.Select(l => (l.Item1, (string?)l.Item2))];
        for (var i = 0; i < items.Count; i++) body.Add(($"attached_media[{i}]", new JsonObject { ["media_fbid"] = await HiddenPhoto(Fb, items[i]) }.ToJsonString()));
        if (items.Count == 0 && FirstLink().Match(message) is { Success: true } link) body.Add(("link", link.Value));
        var post_ = (string)(await Web.Call(Fb, Web.Request(HttpMethod.Post, $"{Endpoints.Graph}/{Page.PageId}/feed", Web.Form([.. body])), final: true, warn))["id"]!;
        return new Published(post_, "https://www.facebook.com/" + post_);
    }

    // Posts that Facebook's scheduler is holding.
    public async Task<bool> IsLive(Target t)
    {
        var field = t.Video ? "published" : "is_published";
        return (bool?)(await Get(Fb, t.RemoteId!, ("fields", field), ("access_token", Page.Token!)))[field] ?? false;
    }

    public async Task MoveScheduled(Target t, long when) => await Web.Call(Fb, Web.Request(HttpMethod.Post, $"{Endpoints.Graph}/{t.RemoteId}",
        Web.Form(("scheduled_publish_time", (when / 1000).ToString()), ("access_token", Page.Token))));

    public async Task Unschedule(Target t)
    {
        // Never delete something people can already see.
        if (await IsLive(t)) throw new PublishError("Facebook has already published this post.", live: true);
        await Web.Call(Fb, Web.Request(HttpMethod.Delete, $"{Endpoints.Graph}/{t.RemoteId}?{Query(("access_token", Page.Token!))}"));
    }

    public async Task<Published> PublishInstagram(Post post, long? _)
    {
        var account = store.Db.Accounts[Ig];
        var token = account.Token!;
        var caption = post.TextFor(Ig);
        var items = post.Media.Select(id => store.Db.Media[id]).ToList();

        Task<JsonNode> Make(params (string, string?)[] f) => Web.Call(Ig, Web.Request(HttpMethod.Post, $"{Endpoints.Graph}/{account.IgId}/media", Web.Form([.. f, ("access_token", token)])));

        async Task<string> Container(MediaItem m, bool child)
        {
            (string, string?) extra = child ? ("is_carousel_item", "true") : ("caption", caption);
            if (m.Kind == "image")
            {
                var photo = await HiddenPhoto(Ig, m);
                var images = (await Get(Ig, photo, ("fields", "images"), ("access_token", token)))["images"] as JsonArray ?? [];
                var best = images.MaxBy(i => (int?)i?["width"] ?? 0) ?? throw new PublishError("Instagram couldn't load the photo.", retry: true);
                return (string)(await Make(("image_url", (string)best["source"]!), extra))["id"]!;
            }
            var c = await Make(("media_type", child ? "VIDEO" : "REELS"), ("upload_type", "resumable"), ("share_to_feed", child ? null : "true"), extra);
            var id = (string)c["id"]!;
            var up = Web.Request(HttpMethod.Post, (string?)c["uri"] ?? $"{Endpoints.Rupload}/ig-api-upload/v25.0/{id}", FileOf(m));
            up.Headers.TryAddWithoutValidation("Authorization", "OAuth " + token);
            up.Headers.Add("offset", "0");
            up.Headers.Add("file_size", m.Size.ToString());
            await Web.Call(Ig, up);
            return id;
        }

        async Task Ready(string id)
        {
            var until = Clock.Now + 15 * Clock.Minute;
            while (Clock.Now < until)
            {
                var s = await Get(Ig, id, ("fields", "status_code,status"), ("access_token", token));
                switch ((string?)s["status_code"])
                {
                    case "FINISHED": return;
                    case "ERROR" or "EXPIRED": throw new PublishError($"Instagram couldn't process the file. {(string?)s["status"]}".Trim());
                }
                await Task.Delay(Clock.Poll);
            }
            throw new PublishError("Instagram is taking too long to process the file.", retry: true);
        }

        string creation;
        if (items.Count == 1) creation = await Container(items[0], false);
        else
        {
            List<string> children = [];
            foreach (var m in items) children.Add(await Container(m, true));
            foreach (var id in children) await Ready(id);
            creation = (string)(await Make(("media_type", "CAROUSEL"), ("caption", caption), ("children", string.Join(',', children))))["id"]!;
        }
        await Ready(creation);
        var published = (string)(await Web.Call(Ig, Web.Request(HttpMethod.Post, $"{Endpoints.Graph}/{account.IgId}/media_publish", Web.Form(("creation_id", creation), ("access_token", token))), final: true))["id"]!;
        string? link = null;
        try { link = (string?)(await Get(Ig, published, ("fields", "permalink"), ("access_token", token)))["permalink"]; } catch (PublishError) { }
        return new Published(published, link ?? "https://www.instagram.com/");
    }

    /// <summary>Swap the short token for a long one, then list the Pages it can post to. The app secret is used once and never saved.</summary>
    public static async Task<List<MetaPage>> PagesFor(string appId, string appSecret, string token)
    {
        var longer = await Get(Fb, "oauth/access_token", ("grant_type", "fb_exchange_token"), ("client_id", appId), ("client_secret", appSecret), ("fb_exchange_token", token));
        var r = await Get(Fb, "me/accounts", ("fields", "id,name,access_token,instagram_business_account{id,username}"), ("limit", "100"), ("access_token", (string)longer["access_token"]!));
        var pages = (r["data"] as JsonArray ?? []).Select(g => new MetaPage((string)g!["id"]!, (string)g["name"]!, (string)g["access_token"]!,
            (string?)g["instagram_business_account"]?["id"], (string?)g["instagram_business_account"]?["username"])).ToList();
        return pages.Count > 0 ? pages : throw new PublishError("That token has no Facebook Pages. When you generate it, tick your Page in the Facebook window.");
    }
}
