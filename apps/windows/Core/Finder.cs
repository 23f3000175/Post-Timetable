using System.Security.Cryptography;

namespace PostTimetable.Core;

public sealed record Found(string Path, double Mtime);

/// <summary>Finds a file again after it was moved or renamed, by its size and the first and last 64 KB.</summary>
public sealed class Finder(Store store)
{
    private const int Part = 65536;
    /// <summary>Where to look. Null means the user's own folders and other drives.</summary>
    public static string? OnlyIn;
    private bool _running;

    public static async Task<string> Fingerprint(string file, long size)
    {
        await using var f = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, 4096, FileOptions.Asynchronous);
        var n = (int)Math.Min(Part, size);
        byte[] both = new byte[n * 2];
        await f.ReadExactlyAsync(both.AsMemory(0, n));
        f.Position = size - n;
        await f.ReadExactlyAsync(both.AsMemory(n, n));
        return Convert.ToHexStringLower(SHA256.HashData(both));
    }

    public static double Modified(FileInfo f) => new DateTimeOffset(f.LastWriteTimeUtc).ToUnixTimeMilliseconds();

    private List<(string Dir, int Depth)> Places()
    {
        var recent = store.Db.Media.Values.Where(m => m.Path is not null).OrderByDescending(m => m.AddedAt).Select(m => Path.GetDirectoryName(m.Path)!);
        IEnumerable<string> common;
        if (OnlyIn is { } root) common = [.. new[] { "Videos", "Downloads", "Desktop", "Pictures", "Documents" }.Select(d => Path.Combine(root, d)), root];
        else
        {
            var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
            common = new[] { Environment.SpecialFolder.MyVideos, Environment.SpecialFolder.DesktopDirectory, Environment.SpecialFolder.MyPictures, Environment.SpecialFolder.MyDocuments }
                .Select(Environment.GetFolderPath).Append(Path.Combine(home, "Downloads")).Append(home)
                // Other drives, but not network ones or the rest of the system drive.
                .Concat(DriveInfo.GetDrives().Where(d => d.DriveType is DriveType.Fixed or DriveType.Removable && d.IsReady && !home.StartsWith(d.Name, StringComparison.OrdinalIgnoreCase)).Select(d => d.RootDirectory.FullName));
        }
        return [.. recent.Concat(common).Where(d => d.Length > 0).Distinct().Select(d => (d, 0))];
    }

    private static readonly HashSet<string> Skip = new(StringComparer.OrdinalIgnoreCase) { "node_modules", "AppData", "__pycache__", "$RECYCLE.BIN", "System Volume Information", "Windows" };

    public Task<Found?> Find(string name, long size, string sig, bool anyName, int limitMs)
    {
        var queue = new Queue<(string Dir, int Depth)>(Places());
        var own = store.Folder;
        return Task.Run(async () =>
        {
            var until = Environment.TickCount64 + limitMs;
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var ext = Path.GetExtension(name);
            while (queue.TryDequeue(out var next) && Environment.TickCount64 < until)
            {
                if (next.Depth > 12 || !seen.Add(next.Dir) || next.Dir.Equals(own, StringComparison.OrdinalIgnoreCase)) continue;
                try
                {
                    foreach (var e in new DirectoryInfo(next.Dir).EnumerateFileSystemInfos("*", new EnumerationOptions { AttributesToSkip = FileAttributes.Hidden | FileAttributes.System | FileAttributes.ReparsePoint, IgnoreInaccessible = true }))
                    {
                        if (e is DirectoryInfo) { if (e.Name[0] != '.' && !Skip.Contains(e.Name)) queue.Enqueue((e.FullName, next.Depth + 1)); continue; }
                        var f = (FileInfo)e;
                        if (anyName ? !f.Extension.Equals(ext, StringComparison.OrdinalIgnoreCase) : f.Name != name) continue;
                        if (f.Length == size && await Fingerprint(f.FullName, size) == sig) return new Found(f.FullName, Modified(f));
                    }
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            }
            return null;
        });
    }

    /// <summary>Is a linked file still there? Follows it if it was moved or renamed.</summary>
    public async Task<bool> Locate(MediaItem m, bool search = true)
    {
        var f = new FileInfo(m.Path!);
        try
        {
            if (f.Exists && f.Length > 0)
            {
                // Saved again under the same name: use the new version.
                if (f.Length != m.Size || Modified(f) != m.Mtime) (m.Sig, m.Size, m.Mtime) = (await Fingerprint(f.FullName, f.Length), f.Length, Modified(f));
                return true;
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
        if (!search || m.Sig is null) return false;
        if (await Find(m.Name, m.Size, m.Sig, anyName: true, 20000) is not { } hit) return false;
        (m.Path, m.Mtime, m.Name) = (hit.Path, hit.Mtime, Path.GetFileName(hit.Path));
        return true;
    }

    /// <summary>Once a minute, make sure files that are still needed haven't gone missing.</summary>
    public async Task CheckFiles()
    {
        if (_running) return;
        _running = true;
        try
        {
            var changed = false;
            foreach (var id in store.Db.Posts.Where(p => p.Draft || !p.IsDone).SelectMany(p => p.Media).Distinct().ToList())
            {
                if (!store.Db.Media.TryGetValue(id, out var m) || m.Path is null) continue;
                var was = (m.Path, m.Size, m.Mtime, m.Missing);
                // A full search takes a while, so do it when the file goes missing and then every half hour.
                var search = !m.Missing || Clock.Now - m.Searched > 30 * Clock.Minute * Clock.Scale;
                var ok = await Locate(m, search);
                if (!ok && search) m.Searched = Clock.Now;
                m.Missing = !ok;
                changed |= was != (m.Path, m.Size, m.Mtime, m.Missing);
            }
            if (changed) store.Save();
        }
        finally { _running = false; }
    }
}
