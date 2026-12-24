using System.Net.Http.Headers;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace PostTimetable.Core;

public sealed record Published(string RemoteId, string Url, bool Video = false);

public sealed partial class YouTube(Store store, Connectivity net)
{
    [GeneratedRegex(@"-(\d+)$")] private static partial Regex RangeEnd();
    private const string P = Platforms.YouTube;

    public async Task<string> Token()
    {
        var a = store.Db.Accounts[P];
        if (a.AccessToken is not null && a.ExpiresAt > Clock.Now + 120_000) return a.AccessToken;
        var r = await Web.Call(P, Web.Request(HttpMethod.Post, Endpoints.GoogleToken,
            Web.Form(("client_id", a.ClientId), ("client_secret", a.ClientSecret), ("refresh_token", a.RefreshToken), ("grant_type", "refresh_token"))));
        a.AccessToken = (string)r["access_token"]!;
        a.ExpiresAt = Clock.Now + (long)r["expires_in"]! * 1000;
        store.Save();
        return a.AccessToken;
    }

    private static JsonObject Resource(Post post, long? publishAt)
    {
        var t = post.Targets[P];
        var status = new JsonObject { ["privacyStatus"] = publishAt is null ? t.Visibility : "private", ["selfDeclaredMadeForKids"] = t.Kids };
        if (publishAt is { } at) status["publishAt"] = DateTimeOffset.FromUnixTimeMilliseconds(at).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'");
        var tags = (t.Tags ?? "").Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries).Select(x => (JsonNode)x).ToArray();
        return new JsonObject
        {
            ["snippet"] = new JsonObject { ["title"] = (t.Title ?? "").Trim(), ["description"] = post.TextFor(P), ["tags"] = new JsonArray(tags), ["categoryId"] = t.Category ?? "22" },
            ["status"] = status,
        };
    }

    private static StringContent Body(JsonNode n) => new(n.ToJsonString(), System.Text.Encoding.UTF8, "application/json");

    /// <param name="publishAt">Upload now as private and let YouTube make it public at that time.</param>
    public async Task<Published> Publish(Post post, long? publishAt)
    {
        var m = store.Db.Media[post.Media[0]];
        var start = Web.Request(HttpMethod.Post, $"{Endpoints.Google}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status", Body(Resource(post, publishAt)), await Token());
        start.Headers.Add("X-Upload-Content-Length", m.Size.ToString());
        start.Headers.Add("X-Upload-Content-Type", m.Type);
        string session;
        using (var r = await Web.Send(P, start))
        {
            if (!r.IsSuccessStatusCode) throw Web.Explain(P, (int)r.StatusCode, await Web.Read(r));
            session = r.Headers.Location!.ToString();
        }

        const int Chunk = 16 * 1024 * 1024;
        await using var file = new FileStream(store.PathOf(m), FileMode.Open, FileAccess.Read, FileShare.Read, 1 << 16, FileOptions.Asynchronous);
        var buffer = new byte[(int)Math.Min(Chunk, m.Size)];
        long sent = 0;
        int stumbles = 0;
        string? id = null;
        while (id is null)
        {
            try
            {
                var n = (int)Math.Min(buffer.Length, m.Size - sent);
                file.Position = sent;
                await file.ReadExactlyAsync(buffer.AsMemory(0, n));
                using var r = await Put(session, new ByteArrayContent(buffer, 0, n), n > 0 ? new ContentRangeHeaderValue(sent, sent + n - 1, m.Size) : new ContentRangeHeaderValue(m.Size));
                if ((int)r.StatusCode == 308) { sent = ResumeAt(r); stumbles = 0; }
                else if (r.IsSuccessStatusCode) id = (string)(await Web.Read(r))["id"]!;
                else if ((int)r.StatusCode >= 500) throw new PublishError($"YouTube had a problem (error {(int)r.StatusCode}).", retry: true);
                else throw Web.Explain(P, (int)r.StatusCode, await Web.Read(r));
            }
            catch (PublishError e)
            {
                // The upload session remembers its place, so ask it where to carry on from.
                if (e.Retry && !await net.Check()) await net.UntilOnline();
                else if (!e.Retry) throw;
                else if (++stumbles > 5) throw new PublishError("The upload to YouTube kept dropping. Check YouTube Studio before trying again.");
                await Task.Delay(Clock.Poll * stumbles);
                try
                {
                    using var r = await Put(session, new ByteArrayContent([]), new ContentRangeHeaderValue(m.Size));
                    if ((int)r.StatusCode == 308) sent = ResumeAt(r);
                    else if (r.IsSuccessStatusCode) id = (string)(await Web.Read(r))["id"]!;
                }
                catch (PublishError) { }
            }
        }
        return new Published(id, "https://youtu.be/" + id);
    }

    private async Task<HttpResponseMessage> Put(string url, ByteArrayContent body, ContentRangeHeaderValue range)
    {
        body.Headers.ContentRange = range;
        return await Web.Send(P, Web.Request(HttpMethod.Put, url, body, await Token()));
    }

    private static long ResumeAt(HttpResponseMessage r) =>
        r.Headers.TryGetValues("Range", out var v) && RangeEnd().Match(v.First()) is { Success: true } m ? long.Parse(m.Groups[1].Value) + 1 : 0;

    public async Task<string?> Privacy(string id)
    {
        var r = await Web.Call(P, Web.Request(HttpMethod.Get, $"{Endpoints.Google}/youtube/v3/videos?part=status&id={Uri.EscapeDataString(id)}", null, await Token()));
        return (string?)(r["items"] as JsonArray)?.FirstOrDefault()?["status"]?["privacyStatus"];
    }

    /// <summary>Change the time or text of a video that YouTube already has.</summary>
    public async Task Update(Post post, long? publishAt)
    {
        var body = Resource(post, publishAt);
        body["id"] = post.Targets[P].RemoteId;
        await Web.Call(P, Web.Request(HttpMethod.Put, $"{Endpoints.Google}/youtube/v3/videos?part=snippet,status", Body(body), await Token()));
    }

    /// <summary>Cancel the release. The video stays on the channel as private.</summary>
    public async Task Hold(string id) => await Web.Call(P, Web.Request(HttpMethod.Put, $"{Endpoints.Google}/youtube/v3/videos?part=status",
        Body(new JsonObject { ["id"] = id, ["status"] = new JsonObject { ["privacyStatus"] = "private" } }), await Token()));

    public static async Task<string> Channel(string accessToken)
    {
        var r = await Web.Call(P, Web.Request(HttpMethod.Get, $"{Endpoints.Google}/youtube/v3/channels?part=snippet&mine=true", null, accessToken));
        return (string?)(r["items"] as JsonArray)?.FirstOrDefault()?["snippet"]?["title"] ?? throw new PublishError("That Google account doesn't have a YouTube channel.");
    }
}
