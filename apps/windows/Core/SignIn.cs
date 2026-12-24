using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;

namespace PostTimetable.Core;

/// <summary>Signs in to Google or X in the user's own browser. The browser comes back to a page this app serves for a moment.</summary>
public sealed class SignIn : IDisposable
{
    public const int Port = 4680;
    public static string Callback(string p) => $"http://127.0.0.1:{Port}/auth/{p}/callback";
    private readonly CancellationTokenSource _stop = new(TimeSpan.FromMinutes(15));

    private static string Url64(byte[] b) => Convert.ToBase64String(b).TrimEnd('=').Replace('+', '-').Replace('/', '_');

    private bool _done;
    /// <summary>Stops a sign-in that is still waiting. Safe to call more than once.</summary>
    public void Dispose() { if (_done) return; _done = true; _stop.Cancel(); _stop.Dispose(); }

    /// <param name="open">Opens a web address in the browser.</param>
    public async Task<Account> Run(string p, string clientId, string clientSecret, Action<string> open)
    {
        var verifier = Url64(RandomNumberGenerator.GetBytes(32));
        var state = Url64(RandomNumberGenerator.GetBytes(24));
        var q = new List<(string, string)>
        {
            ("response_type", "code"), ("client_id", clientId), ("redirect_uri", Callback(p)), ("state", state),
            ("code_challenge", Url64(SHA256.HashData(Encoding.ASCII.GetBytes(verifier)))), ("code_challenge_method", "S256"),
            ("scope", p == Platforms.X ? "tweet.read tweet.write users.read media.write offline.access" : "https://www.googleapis.com/auth/youtube"),
        };
        if (p == Platforms.YouTube) q.AddRange([("access_type", "offline"), ("prompt", "consent")]);

        var listener = new TcpListener(IPAddress.Loopback, Port);
        // A sign-in that was just replaced may need a moment to let go of the port.
        for (var i = 0; ; i++)
            try { listener.Start(); break; }
            catch (SocketException) when (i < 10) { await Task.Delay(150, _stop.Token); }
            catch (SocketException) { throw new UserError($"Another program is using port {Port}, which the sign-in needs. Close it and try again."); }
        string code;
        try
        {
            open((p == Platforms.X ? Endpoints.XAuth : Endpoints.GoogleAuth) + "?" + string.Join('&', q.Select(x => $"{x.Item1}={Uri.EscapeDataString(x.Item2)}")));
            code = await WaitForCode(listener, p, state);
        }
        catch (OperationCanceledException) { throw new UserError("That sign-in was stopped or ran out of time. Start it again."); }
        finally { listener.Stop(); }

        List<(string, string?)> form = [("grant_type", "authorization_code"), ("code", code), ("redirect_uri", Callback(p)), ("code_verifier", verifier), ("client_id", clientId)];
        if (p == Platforms.YouTube) form.Add(("client_secret", clientSecret));
        var request = Web.Request(HttpMethod.Post, p == Platforms.X ? $"{Endpoints.X}/2/oauth2/token" : Endpoints.GoogleToken, Web.Form([.. form]));
        var r = await Web.Call(p, p == Platforms.X ? XApi.WithClient(request, clientId, clientSecret) : request);
        var a = new Account { ClientId = clientId, ClientSecret = clientSecret, AccessToken = (string)r["access_token"]!, RefreshToken = (string?)r["refresh_token"], ExpiresAt = Clock.Now + (long)r["expires_in"]! * 1000, ConnectedAt = Clock.Now };
        if (p == Platforms.YouTube) a.Label = await YouTube.Channel(a.AccessToken);
        else { a.Username = await XApi.Username(a.AccessToken); a.Label = "@" + a.Username; }
        return a;
    }

    private async Task<string> WaitForCode(TcpListener listener, string p, string state)
    {
        while (true)
        {
            using var client = await listener.AcceptTcpClientAsync(_stop.Token);
            try
            {
                using var slow = CancellationTokenSource.CreateLinkedTokenSource(_stop.Token);
                slow.CancelAfter(5000);
                var stream = client.GetStream();
                var line = await ReadLine(stream, slow.Token);
                var parts = line.Split(' ');
                if (parts.Length < 2 || parts[0] != "GET" || !Uri.TryCreate("http://127.0.0.1" + parts[1], UriKind.Absolute, out var uri) || uri.AbsolutePath != $"/auth/{p}/callback") { await Reply(stream, "404 Not Found", "Nothing here."); continue; }
                var query = uri.Query.TrimStart('?').Split('&').Select(x => x.Split('=', 2)).Where(x => x.Length == 2).GroupBy(x => x[0]).ToDictionary(g => g.Key, g => WebUtility.UrlDecode(g.First()[1]));
                // Only the answer to this sign-in counts.
                if (!CryptographicOperations.FixedTimeEquals(Encoding.UTF8.GetBytes(query.GetValueOrDefault("state") ?? ""), Encoding.UTF8.GetBytes(state))) { await Reply(stream, "400 Bad Request", "This sign-in has expired. Start it again in Post Timetable."); continue; }
                if (query.GetValueOrDefault("code") is { Length: > 0 } code) { await Reply(stream, "200 OK", "You're signed in. You can close this tab and go back to Post Timetable."); return code; }
                await Reply(stream, "200 OK", "The sign-in was cancelled. You can close this tab.");
                throw new UserError($"{Platforms.Name(p)} sign-in was cancelled.");
            }
            catch (Exception e) when (e is IOException or SocketException || (e is OperationCanceledException && !_stop.IsCancellationRequested)) { }
        }
    }

    private static async Task<string> ReadLine(NetworkStream s, CancellationToken stop)
    {
        var b = new byte[1];
        var line = new StringBuilder();
        while (line.Length < 8192 && await s.ReadAsync(b, stop) == 1 && b[0] != '\n') line.Append((char)b[0]);
        return line.ToString().TrimEnd('\r');
    }

    private static async Task Reply(NetworkStream s, string status, string text)
    {
        var body = Encoding.UTF8.GetBytes($"<!doctype html><meta charset=utf-8><title>Post Timetable</title><body style=\"font:18px system-ui;margin:15vh auto;max-width:30em;padding:0 1em\">{WebUtility.HtmlEncode(text)}");
        await s.WriteAsync(Encoding.ASCII.GetBytes($"HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {body.Length}\r\nConnection: close\r\n\r\n"));
        await s.WriteAsync(body);
        await s.FlushAsync();
        // Let the browser finish reading before the connection closes.
        s.Socket.Shutdown(SocketShutdown.Send);
        try { using var t = new CancellationTokenSource(500); while (await s.ReadAsync(new byte[1024], t.Token) > 0) { } } catch (Exception e) when (e is IOException or OperationCanceledException) { }
    }
}
