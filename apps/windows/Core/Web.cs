using System.Net.Http.Headers;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace PostTimetable.Core;

/// <summary>Where the platforms live. Tests point these at stand-ins.</summary>
public static class Endpoints
{
    public static string Google = "https://www.googleapis.com", GoogleToken = "https://oauth2.googleapis.com/token";
    public const string GoogleAuth = "https://accounts.google.com/o/oauth2/v2/auth", XAuth = "https://x.com/i/oauth2/authorize";
    public static string Graph = "https://graph.facebook.com/v25.0", GraphVideo = "https://graph-video.facebook.com/v25.0", Rupload = "https://rupload.facebook.com";
    public static string X = "https://api.x.com";
    public static string? Probe;
}

/// <summary>Every failure becomes a PublishError that says whether trying again is safe, so nothing is posted twice.</summary>
public static partial class Web
{
    private static HttpClient Make(bool reuse) => new(new SocketsHttpHandler
    {
        AllowAutoRedirect = false,
        ConnectTimeout = TimeSpan.FromSeconds(20),
        PooledConnectionIdleTimeout = TimeSpan.FromSeconds(4),
        // The request that publishes gets a fresh connection. .NET may quietly resend on a reused one.
        PooledConnectionLifetime = reuse ? TimeSpan.FromMinutes(5) : TimeSpan.Zero,
    }) { Timeout = Timeout.InfiniteTimeSpan, DefaultRequestHeaders = { { "User-Agent", "PostTimetable/1.0" } } };

    private static readonly HttpClient Normal = Make(true), Fresh = Make(false);

    [GeneratedRegex("<[^>]+>")] private static partial Regex Tags();

    public static FormUrlEncodedContent Form(params (string Key, string? Value)[] fields) =>
        new(fields.Where(f => !string.IsNullOrEmpty(f.Value)).Select(f => KeyValuePair.Create(f.Key, f.Value!)));

    public static HttpRequestMessage Request(HttpMethod method, string url, HttpContent? body = null, string? bearer = null)
    {
        var r = new HttpRequestMessage(method, url) { Content = body };
        if (bearer is not null) r.Headers.Authorization = new AuthenticationHeaderValue("Bearer", bearer);
        return r;
    }

    /// <param name="final">This request makes the post public. If the connection drops here, nobody can know whether it worked.</param>
    /// <param name="warn">What to say in that case.</param>
    public static async Task<HttpResponseMessage> Send(string platform, HttpRequestMessage request, bool final = false, string? warn = null)
    {
        var name = Platforms.Name(platform);
        try { return await (final ? Fresh : Normal).SendAsync(request, HttpCompletionOption.ResponseHeadersRead); }
        catch (Exception e) when (e is HttpRequestException or IOException or TaskCanceledException)
        {
            // The only timeout set is the one for connecting.
            var neverSent = e is TaskCanceledException || e is HttpRequestException { HttpRequestError: HttpRequestError.NameResolutionError or HttpRequestError.ConnectionError or HttpRequestError.SecureConnectionError or HttpRequestError.ProxyTunnelError };
            if (final && !neverSent) throw new PublishError(warn ?? Unsure(name));
            throw new PublishError($"Couldn't reach {name}. Check the internet connection.", retry: true);
        }
        // Closes any file being sent, so Windows doesn't keep it locked.
        finally { request.Dispose(); }
    }

    public static async Task<JsonNode> Call(string platform, HttpRequestMessage request, bool final = false, string? warn = null)
    {
        using var response = await Send(platform, request, final, warn);
        var body = await Read(response);
        if (response.IsSuccessStatusCode && body["error"] is null) return body;
        throw Explain(platform, (int)response.StatusCode, body, final, warn);
    }

    public static async Task<JsonNode> Read(HttpResponseMessage response)
    {
        string text;
        try { text = await response.Content.ReadAsStringAsync(); }
        catch (Exception e) when (e is HttpRequestException or IOException) { text = ""; }
        try { return JsonNode.Parse(text.Length == 0 ? "{}" : text) as JsonObject ?? new JsonObject(); }
        catch (JsonException) { return new JsonObject(); }
    }

    private static string Unsure(string name) => $"The connection dropped while {name} was publishing. Look on {name} first, and only try again if the post isn't there.";
    private static string? Text(JsonNode? n) => n is JsonValue v ? v.ToString() : null;

    public static PublishError Explain(string platform, int status, JsonNode body, bool final = false, string? warn = null)
    {
        var name = Platforms.Name(platform);
        var error = body["error"];
        var detail = error as JsonObject;
        if (platform is Platforms.Instagram or Platforms.Facebook)
        {
            int.TryParse(Text(detail?["code"]), out var code);
            if (code == 190) return new($"{name} no longer accepts the saved sign-in. Reconnect it in Accounts.", reconnect: true);
            if (code is 4 or 17 or 32 or 613) return new($"{name} says you've hit its posting limit for now.", retry: true);
            if (code is 10 or 200) return new($"{name} refused permission: {Text(detail?["message"])}. Make a new token with every permission ticked, then reconnect.", reconnect: true);
            if (final && status >= 500) return new(warn ?? Unsure(name));
            var said = Text(detail?["error_user_msg"]) ?? Text(detail?["message"]) ?? Text(body["debug_info"]?["message"]) ?? $"error {status}";
            return new($"{name} said: {said}", retry: Text(detail?["is_transient"]) == "true" || status >= 500);
        }
        if (platform == Platforms.YouTube)
        {
            if (Text(error) == "invalid_grant") return new("The Google sign-in has expired. Reconnect YouTube in Accounts. If this happens every week, your Google project is still in \"Testing\".", reconnect: true);
            var reason = Text((detail?["errors"] as JsonArray)?.FirstOrDefault()?["reason"]);
            if (reason is "quotaExceeded" or "uploadLimitExceeded") return new("YouTube's daily upload limit is used up. Move this post to tomorrow.");
            var said = Text(detail?["message"]) ?? Text(body["error_description"]) ?? $"error {status}";
            return new($"YouTube said: {Tags().Replace(said, "")}", retry: status is >= 500 or 429, reconnect: status == 401);
        }
        if (status == 402) return new("Your X developer account is out of credits. Add credits at console.x.com, then try again.");
        if (status == 401 || Text(error) is "invalid_request" or "invalid_grant") return new("X no longer accepts the saved sign-in. Reconnect it in Accounts.", reconnect: true);
        if (final && status >= 500) return new(warn ?? Unsure(name));
        var message = Text(body["detail"]) ?? Text((body["errors"] as JsonArray)?.FirstOrDefault()?["message"]) ?? Text(body["title"]) ?? Text(body["error_description"]) ?? $"error {status}";
        return new($"X said: {message}", retry: status is >= 500 or 429);
    }

    public static Task<HttpResponseMessage> Raw(string url, CancellationToken stop) => Normal.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, stop);
}

/// <summary>Is this computer online? Only asked when a post needs sending.</summary>
public sealed class Connectivity(Action changed)
{
    private bool? _last;
    private long _at;
    private Task<bool>? _checking;
    public bool IsOffline => _last == false;

    private static async Task<bool> Try(string url, Func<int, bool> ok)
    {
        using var stop = new CancellationTokenSource(6000);
        using var r = await Web.Raw(url, stop.Token);
        return ok((int)r.StatusCode) ? true : throw new HttpRequestException("no");
    }

    private static async Task<bool> Probe()
    {
        // Wi-Fi sign-in pages answer too, so the first test looks for one exact reply.
        List<Task<bool>> tests = Endpoints.Probe is { } url ? [Try(url, s => s < 300)]
            : [Try("https://www.gstatic.com/generate_204", s => s == 204), Try("https://graph.facebook.com/", _ => true), Try("https://api.x.com/", _ => true)];
        while (tests.Count > 0)
        {
            var done = await Task.WhenAny(tests);
            tests.Remove(done);
            if (done.IsCompletedSuccessfully)
            {
                foreach (var t in tests) _ = t.ContinueWith(x => _ = x.Exception, TaskScheduler.Default);
                return true;
            }
            _ = done.Exception;
        }
        return false;
    }

    public Task<bool> Check()
    {
        return _checking ??= Run();
        async Task<bool> Run()
        {
            await Task.Yield();
            var ok = await Probe();
            var different = _last != ok;
            (_last, _at, _checking) = (ok, Clock.Now, null);
            if (different) changed();
            return ok;
        }
    }

    /// <summary>True or false when known, null while finding out. onAnswer runs once it is known.</summary>
    public bool? Online(Action onAnswer)
    {
        if (_last is { } known && Clock.Now - _at < (known ? 30000 : 10000) * Clock.Scale) return known;
        if (_checking is null) _ = Then();
        return _last == false ? false : null;
        async Task Then() { await Check(); onAnswer(); }
    }

    public async Task UntilOnline()
    {
        while (!await Check()) await Task.Delay((int)Math.Max(1, 10000 * Clock.Scale));
    }
}
