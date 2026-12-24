using System.Net.Http.Headers;
using System.Text;
using System.Text.Json.Nodes;

namespace PostTimetable.Core;

public sealed class XApi(Store store)
{
    private const string P = Platforms.X;
    private Task? _refreshing;

    public static HttpRequestMessage WithClient(HttpRequestMessage r, string clientId, string? secret)
    {
        if (!string.IsNullOrEmpty(secret))
            r.Headers.Authorization = new AuthenticationHeaderValue("Basic", Convert.ToBase64String(Encoding.UTF8.GetBytes($"{Uri.EscapeDataString(clientId)}:{Uri.EscapeDataString(secret)}")));
        return r;
    }

    /// <summary>X swaps the refresh token each time, so only one refresh may run at once.</summary>
    public async Task<string> Token()
    {
        var a = store.Db.Accounts[P];
        if (a.AccessToken is not null && a.ExpiresAt > Clock.Now + 120_000) return a.AccessToken;
        _refreshing ??= Refresh();
        try { await _refreshing; } finally { _refreshing = null; }
        return a.AccessToken!;

        async Task Refresh()
        {
            var r = await Web.Call(P, WithClient(Web.Request(HttpMethod.Post, $"{Endpoints.X}/2/oauth2/token",
                Web.Form(("grant_type", "refresh_token"), ("refresh_token", a.RefreshToken), ("client_id", a.ClientId))), a.ClientId!, a.ClientSecret));
            (a.AccessToken, a.RefreshToken, a.ExpiresAt) = ((string)r["access_token"]!, (string?)r["refresh_token"] ?? a.RefreshToken, Clock.Now + (long)r["expires_in"]! * 1000);
            store.Save();
        }
    }

    private static StringContent Body(JsonNode n) => new(n.ToJsonString(), Encoding.UTF8, "application/json");

    private async Task<string> Upload(MediaItem m)
    {
        var category = m.Kind == "video" ? "tweet_video" : m.Type == "image/gif" ? "tweet_gif" : "tweet_image";
        var start = await Web.Call(P, Web.Request(HttpMethod.Post, $"{Endpoints.X}/2/media/upload/initialize",
            Body(new JsonObject { ["media_type"] = m.Type, ["total_bytes"] = m.Size, ["media_category"] = category }), await Token()));
        var id = (string)start["data"]!["id"]!;

        const int Chunk = 4 * 1024 * 1024;
        var buffer = new byte[(int)Math.Min(Chunk, m.Size)];
        await using (var file = new FileStream(store.PathOf(m), FileMode.Open, FileAccess.Read, FileShare.Read, 1 << 16, FileOptions.Asynchronous))
        {
            for (long i = 0, at = 0; at < m.Size; i++, at += Chunk)
            {
                var n = (int)Math.Min(Chunk, m.Size - at);
                await file.ReadExactlyAsync(buffer.AsMemory(0, n));
                var f = new MultipartFormDataContent { { new StringContent(i.ToString()), "\"segment_index\"" }, { new ByteArrayContent(buffer, 0, n), "\"media\"", "\"chunk\"" } };
                await Web.Call(P, Web.Request(HttpMethod.Post, $"{Endpoints.X}/2/media/upload/{id}/append", f, await Token()));
            }
        }

        var info = (await Web.Call(P, Web.Request(HttpMethod.Post, $"{Endpoints.X}/2/media/upload/{id}/finalize", null, await Token())))["data"]?["processing_info"];
        var until = Clock.Now + 15 * Clock.Minute;
        while (info is not null && (string?)info["state"] != "succeeded")
        {
            if ((string?)info["state"] == "failed") throw new PublishError($"X couldn't process the file. {(string?)info["error"]?["message"]}".Trim());
            if (Clock.Now > until) throw new PublishError("X is taking too long to process the video.", retry: true);
            await Task.Delay(Math.Min(Clock.Poll, ((int?)info["check_after_secs"] ?? 5) * 1000));
            info = (await Web.Call(P, Web.Request(HttpMethod.Get, $"{Endpoints.X}/2/media/upload?command=STATUS&media_id={id}", null, await Token())))["data"]?["processing_info"];
        }
        return id;
    }

    public async Task<Published> Publish(Post post, long? _)
    {
        var ids = new JsonArray();
        foreach (var id in post.Media) ids.Add(await Upload(store.Db.Media[id]));
        var body = new JsonObject { ["text"] = post.TextFor(P) };
        if (ids.Count > 0) body["media"] = new JsonObject { ["media_ids"] = ids };
        var r = await Web.Call(P, Web.Request(HttpMethod.Post, $"{Endpoints.X}/2/tweets", Body(body), await Token()), final: true);
        var posted = (string)r["data"]!["id"]!;
        return new Published(posted, $"https://x.com/{store.Db.Accounts[P].Username ?? "i/web"}/status/{posted}");
    }

    public static async Task<string> Username(string accessToken) =>
        (string)(await Web.Call(P, Web.Request(HttpMethod.Get, $"{Endpoints.X}/2/users/me", null, accessToken)))["data"]!["username"]!;
}
