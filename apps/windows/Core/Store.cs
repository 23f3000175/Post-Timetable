using System.Text.Json;

namespace PostTimetable.Core;

/// <summary>Protects the sign-ins on disk.</summary>
public interface IVault { string Lock(string plain); string Unlock(string locked); }

/// <summary>Everything lives in one folder: a JSON file plus any copied media.</summary>
public sealed class Store
{
    private readonly string _file;
    private readonly IVault? _vault;
    public string Folder { get; }
    public string MediaFolder { get; }
    public Database Db { get; }
    public event Action? Changed;

    public Store(string folder, IVault? vault)
    {
        (Folder, _vault) = (Path.GetFullPath(folder), vault);
        MediaFolder = Path.Combine(Folder, "media");
        Directory.CreateDirectory(MediaFolder);
        _file = Path.Combine(Folder, "timetable.json");
        Db = Load();
    }

    private Database Load()
    {
        if (!File.Exists(_file)) return new Database();
        Database db;
        try { db = JsonSerializer.Deserialize<Database>(File.ReadAllBytes(_file), Json.Options) ?? throw new JsonException("empty"); }
        catch (JsonException)
        {
            // Stop rather than start blank, so nothing gets overwritten.
            throw new UserError($"{_file} can't be read. Restore it from {_file}.bak, then start again.");
        }
        if (_vault is not null && db.Vault is not null)
        {
            try { db.Accounts = JsonSerializer.Deserialize<Dictionary<string, Account>>(_vault.Unlock(db.Vault), Json.Options) ?? []; }
            catch (Exception e) when (e is System.Security.Cryptography.CryptographicException or JsonException or FormatException)
            {
                // The file came from another computer or Windows user. Posts are fine; accounts need a new sign-in.
                db.Accounts = [];
            }
        }
        return db;
    }

    public void Save()
    {
        var accounts = Db.Accounts;
        byte[] bytes;
        try
        {
            if (_vault is not null) { Db.Vault = accounts.Count > 0 ? _vault.Lock(JsonSerializer.Serialize(accounts, Json.Options)) : null; Db.Accounts = []; }
            bytes = JsonSerializer.SerializeToUtf8Bytes(Db, Json.Options);
        }
        finally { Db.Accounts = accounts; }
        var tmp = _file + ".tmp";
        using (var f = new FileStream(tmp, FileMode.Create, FileAccess.Write, FileShare.None)) { f.Write(bytes); f.Flush(true); }
        if (File.Exists(_file)) File.Replace(tmp, _file, _file + ".bak", true); else File.Move(tmp, _file);
        Poke();
    }

    public void Poke() => Changed?.Invoke();
    public string PathOf(MediaItem m) => m.Path ?? Path.Combine(MediaFolder, m.File);
    public string ThumbOf(string id) => Path.Combine(MediaFolder, id + ".thumb.jpg");
    public static string NewId() => Convert.ToHexStringLower(System.Security.Cryptography.RandomNumberGenerator.GetBytes(8));

    /// <summary>Delete the app's copies once their posts are out. Never touches an original.</summary>
    public int DeleteSpent(double? hours)
    {
        if (hours is null) return 0;
        var n = 0;
        foreach (var id in Rules.SpentMedia(Db.Posts, Db.Media, hours.Value, Clock.Now))
        {
            var m = Db.Media[id];
            if (m.Path is not null) continue;
            if (!TryDelete(Path.Combine(MediaFolder, m.File))) continue;
            m.Gone = Clock.Now;
            n++;
        }
        if (n > 0) Save();
        return n;
    }

    public void DropUnusedMedia(long olderThan)
    {
        var used = Db.Posts.SelectMany(p => p.Media).ToHashSet();
        foreach (var (id, m) in Db.Media.ToList())
        {
            if (used.Contains(id) || Clock.Now - m.AddedAt < olderThan) continue;
            if (m.Path is null && !TryDelete(Path.Combine(MediaFolder, m.File))) continue;
            TryDelete(ThumbOf(id));
            Db.Media.Remove(id);
        }
    }

    private static bool TryDelete(string file)
    {
        try { File.Delete(file); return true; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }
}
