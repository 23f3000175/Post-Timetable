using System.Text.Json;
using System.Text.Json.Serialization;

namespace PostTimetable.Core;

/// <summary>A post's state on one platform.</summary>
/// <remarks>
/// waiting: not sent yet. sending: going out now. handed: the platform's own scheduler has it.
/// toset: the user must put it in the platform's scheduler. remind: time to post it by hand.
/// missed: the computer was off or offline and the settings say to ask. failed, posted: finished.
/// </remarks>
public sealed class Target
{
    public string Status { get; set; } = "waiting";
    public string? Text { get; set; }
    public bool ByHand { get; set; }
    public string? Via { get; set; }
    public string? Beyond { get; set; }
    public string? BeyondPick { get; set; }

    // YouTube only
    public string? Title { get; set; }
    public string? Tags { get; set; }
    public string? Category { get; set; }
    public string? Privacy { get; set; }
    public bool Kids { get; set; }

    public int Attempts { get; set; }
    public long NextTry { get; set; }
    public string? Error { get; set; }
    public bool Asap { get; set; }
    public bool Held { get; set; }
    public bool Manual { get; set; }
    public bool Moved { get; set; }
    public bool Quiet { get; set; }
    public bool Assumed { get; set; }
    public bool Stale { get; set; }
    public bool Redo { get; set; }
    public bool Video { get; set; }
    public long EditedAt { get; set; }
    public long PostedAt { get; set; }
    public string? RemoteId { get; set; }
    public string? Url { get; set; }

    [JsonIgnore] public string Visibility => Privacy ?? "public";
    [JsonIgnore] public bool IsPosted => Status == "posted";
    /// <summary>The platform holds a copy that this app put there.</summary>
    [JsonIgnore] public bool IsHeld => !string.IsNullOrEmpty(RemoteId) && Status != "posted";

    public Target Clone() => (Target)MemberwiseClone();
}

public sealed class Post
{
    public string Id { get; set; } = "";
    public long CreatedAt { get; set; }
    public string Caption { get; set; } = "";
    public List<string> Media { get; set; } = [];
    public Dictionary<string, Target> Targets { get; set; } = [];
    public long? When { get; set; }
    public bool Draft { get; set; }

    [JsonIgnore] public long At => When ?? 0;
    [JsonIgnore] public bool IsDone => Targets.Count > 0 && Targets.Values.All(t => t.IsPosted);
    [JsonIgnore] public bool IsBusy => Targets.Values.Any(t => t.Status == "sending");

    /// <summary>Platforms on this post, always in the same order.</summary>
    public IEnumerable<KeyValuePair<string, Target>> Ordered() =>
        Platforms.Order.Where(Targets.ContainsKey).Select(p => KeyValuePair.Create(p, Targets[p]));

    public string TextFor(string platform) => Targets.TryGetValue(platform, out var t) && t.Text is not null ? t.Text : Caption;
}

public sealed class MediaItem
{
    public string Id { get; set; } = "";
    public string File { get; set; } = "";
    public string Name { get; set; } = "";
    public string Type { get; set; } = "";
    public string Kind { get; set; } = "image";
    public long Size { get; set; }
    public int? W { get; set; }
    public int? H { get; set; }
    public double? Duration { get; set; }
    public long AddedAt { get; set; }
    public bool Thumb { get; set; }

    /// <summary>The user's own file, used where it is. Without one, the app has a copy.</summary>
    public string? Path { get; set; }
    public double Mtime { get; set; }
    public string? Sig { get; set; }
    public bool Missing { get; set; }
    public long Searched { get; set; }
    public long Gone { get; set; }
}

public sealed class Account
{
    public string Label { get; set; } = "";
    public string? Problem { get; set; }
    public long ConnectedAt { get; set; }
    public string? ClientId { get; set; }
    public string? ClientSecret { get; set; }
    public string? AccessToken { get; set; }
    public string? RefreshToken { get; set; }
    public long ExpiresAt { get; set; }
    public string? Username { get; set; }
    public string? PageId { get; set; }
    public string? IgId { get; set; }
    public string? Token { get; set; }
}

public sealed class Settings
{
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public string WhenOffline { get; set; } = "send";
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public int GraceMinutes { get; set; } = 120;
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public bool XLong { get; set; }
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public Dictionary<string, string> Via { get; set; } = [];
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public Dictionary<string, int> Days { get; set; } = [];
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public string Beyond { get; set; } = "platform";
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public double? DeleteAfterHours { get; set; }
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public bool KeepCopies { get; set; }
    [JsonIgnore(Condition = JsonIgnoreCondition.Never)] public string Theme { get; set; } = "blossom";
}

public sealed class Database
{
    public List<Post> Posts { get; set; } = [];
    public Dictionary<string, MediaItem> Media { get; set; } = [];
    public Dictionary<string, Account> Accounts { get; set; } = [];
    /// <summary>The accounts, encrypted for this Windows user.</summary>
    public string? Vault { get; set; }
    public Settings Settings { get; set; } = new();
}

public static class Json
{
    public static readonly JsonSerializerOptions Options = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingDefault,
        WriteIndented = true,
        Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
    };
}

/// <summary>Something the user can fix. The message is shown as it is.</summary>
public class UserError(string message, bool busy = false) : Exception(message)
{
    public bool Busy { get; } = busy;
}

/// <summary>A platform refused or couldn't be reached. Says whether trying again is safe.</summary>
public sealed class PublishError(string message, bool retry = false, bool reconnect = false, bool live = false) : UserError(message)
{
    public bool Retry { get; } = retry;
    public bool Reconnect { get; } = reconnect;
    public bool Live { get; } = live;
}

public static class Clock
{
    /// <summary>Shortens waiting times in tests. Always 1 in the app.</summary>
    public static double Scale { get; set; } = 1;
    public static int Poll { get; set; } = 5000;
    public const long Minute = 60_000, Hour = 3_600_000, Day = 86_400_000;
    public static long Now => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
    public static DateTime Local(long ms) => DateTimeOffset.FromUnixTimeMilliseconds(ms).LocalDateTime;
    public static long From(DateTime local) => new DateTimeOffset(DateTime.SpecifyKind(local, DateTimeKind.Local)).ToUnixTimeMilliseconds();
}
