namespace PostTimetable.Core;

/// <summary>Adds photos and videos, either in place or as a copy.</summary>
public static class Library
{
    public static MediaItem Link(Store store, string path, string type, double mtime, string sig, long size, int? w, int? h, double? duration)
    {
        var id = Store.NewId();
        return store.Db.Media[id] = new MediaItem
        {
            Id = id, File = $"{id}.{MediaTypes.ExtensionFor(type)}", Name = Path.GetFileName(path), Type = type, Kind = type.StartsWith("video/") ? "video" : "image",
            Size = size, W = w, H = h, Duration = duration, AddedAt = Clock.Now, Path = path, Mtime = mtime, Sig = sig,
        };
    }

    public static async Task<MediaItem> Copy(Store store, Stream from, string name, string type, int? w, int? h, double? duration, IProgress<long>? progress = null)
    {
        var id = Store.NewId();
        var m = new MediaItem { Id = id, File = $"{id}.{MediaTypes.ExtensionFor(type)}", Name = name, Type = type, Kind = type.StartsWith("video/") ? "video" : "image", W = w, H = h, Duration = duration, AddedAt = Clock.Now };
        var dest = Path.Combine(store.MediaFolder, m.File);
        try
        {
            await using var to = new FileStream(dest, FileMode.CreateNew, FileAccess.Write, FileShare.None, 1 << 20, FileOptions.Asynchronous);
            var buffer = new byte[1 << 20];
            for (int n; (n = await from.ReadAsync(buffer)) > 0;) { await to.WriteAsync(buffer.AsMemory(0, n)); m.Size += n; progress?.Report(m.Size); }
        }
        catch (IOException e)
        {
            try { File.Delete(dest); } catch (IOException) { }
            throw new UserError($"The file couldn't be copied: {e.Message}");
        }
        return store.Db.Media[id] = m;
    }
}
