using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using PostTimetable.Core;

namespace PostTimetable;

/// <summary>Brings a photo or video into a post.</summary>
static class Adder
{
    const long PhotoLimit = 4_800_000; // X stops at 5 MB
    public const string Filter = "Photos and videos|*.jpg;*.jpeg;*.png;*.gif;*.webp;*.bmp;*.tif;*.tiff;*.heic;*.mp4;*.m4v;*.mov;*.webm|All files|*.*";

    public static async Task<MediaItem> Add(Store store, string path, IProgress<double> progress)
    {
        var info = new FileInfo(path);
        if (!info.Exists) throw new UserError($"{info.Name} can't be opened.");
        MediaTypes.ByExtension.TryGetValue(info.Extension, out var type);
        MediaItem m;
        BitmapSource? picture;
        if (type?.StartsWith("video/") == true)
        {
            var (seconds, w, h) = await Task.Run(() => Mp4.Read(path));
            picture = await Task.Run(() => Native.VideoPicture(path) is { } p && !Plain(p) ? p : null);
            m = await Original(type, w, h, seconds);
        }
        else
        {
            var photo = await Task.Run(() => Open(path, info.Name));
            picture = photo;
            // Instagram only takes JPEG and X stops at 5 MB, so other photos get a converted version.
            if (type == "image/gif" || (type == "image/jpeg" && info.Length <= PhotoLimit)) m = await Original(type, photo.PixelWidth, photo.PixelHeight, null);
            else
            {
                var (bytes, w, h) = await Task.Run(() => Convert(photo));
                m = await Library.Copy(store, new MemoryStream(bytes), info.Name, "image/jpeg", w, h, null);
            }
        }
        if (picture is not null)
            try { await File.WriteAllBytesAsync(store.ThumbOf(m.Id), await Task.Run(() => Encode(Fit(picture, 320), 80))); m.Thumb = true; }
            catch (Exception e) when (e is IOException or NotSupportedException or InvalidOperationException) { }
        store.Save();
        return m;

        async Task<MediaItem> Original(string t, int? w, int? h, double? seconds)
        {
            if (!store.Db.Settings.KeepCopies)
                return Library.Link(store, info.FullName, t, Finder.Modified(info), await Finder.Fingerprint(info.FullName, info.Length), info.Length, w, h, seconds);
            await using var from = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read, 1 << 20, FileOptions.Asynchronous);
            return await Library.Copy(store, from, info.Name, t, w, h, seconds, new Progress<long>(n => progress.Report((double)n / info.Length)));
        }
    }

    static BitmapSource Open(string path, string name)
    {
        try
        {
            using var f = File.OpenRead(path);
            var frame = BitmapDecoder.Create(f, BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad).Frames[0];
            BitmapSource b = frame;
            // Phones store photos sideways with a note saying which way is up.
            object? way = null;
            try { way = (frame.Metadata as BitmapMetadata)?.GetQuery("/app1/ifd/{ushort=274}"); } catch (Exception e) when (e is NotSupportedException or InvalidOperationException or ArgumentException) { }
            var turn = way is ushort o ? o : 1;
            if (turn is > 1 and <= 8)
            {
                var t = new TransformGroup();
                if (turn is 2 or 4 or 5 or 7) t.Children.Add(new ScaleTransform(turn == 4 ? 1 : -1, turn == 4 ? -1 : 1));
                if (turn is 3) t.Children.Add(new RotateTransform(180));
                if (turn is 6 or 7) t.Children.Add(new RotateTransform(90));
                if (turn is 5 or 8) t.Children.Add(new RotateTransform(270));
                b = new TransformedBitmap(b, t);
            }
            b.Freeze();
            return b;
        }
        catch (Exception e) when (e is NotSupportedException or IOException or FileFormatException or OverflowException or ArgumentException or UnauthorizedAccessException)
        {
            throw new UserError($"{name} can't be read. Save it as JPG or PNG and add it again.");
        }
    }

    /// <summary>One flat color means Windows had no real picture to give.</summary>
    static bool Plain(BitmapSource b)
    {
        var c = new FormatConvertedBitmap(b, PixelFormats.Bgr32, null, 0);
        var p = new int[c.PixelWidth * c.PixelHeight];
        c.CopyPixels(p, c.PixelWidth * 4, 0);
        return p.All(x => (x & 0xffffff) == (p[0] & 0xffffff));
    }

    static BitmapSource Fit(BitmapSource b, int max)
    {
        var s = Math.Min(1, (double)max / Math.Max(b.PixelWidth, b.PixelHeight));
        int w = Math.Max(1, (int)Math.Round(b.PixelWidth * s)), h = Math.Max(1, (int)Math.Round(b.PixelHeight * s));
        // Draw on white, because JPEG has no see-through parts.
        var v = new DrawingVisual();
        RenderOptions.SetBitmapScalingMode(v, BitmapScalingMode.HighQuality);
        using (var d = v.RenderOpen()) { d.DrawRectangle(Brushes.White, null, new Rect(0, 0, w, h)); d.DrawImage(b, new Rect(0, 0, w, h)); }
        var r = new RenderTargetBitmap(w, h, 96, 96, PixelFormats.Pbgra32);
        r.Render(v);
        r.Freeze();
        return r;
    }

    static byte[] Encode(BitmapSource b, int quality)
    {
        var e = new JpegBitmapEncoder { QualityLevel = quality };
        e.Frames.Add(BitmapFrame.Create(b));
        using var s = new MemoryStream();
        e.Save(s);
        return s.ToArray();
    }

    static (byte[] Bytes, int W, int H) Convert(BitmapSource photo)
    {
        (byte[], int, int) last = default;
        foreach (var (max, quality) in new[] { (4096, 92), (3000, 88), (2048, 85) })
        {
            var b = Fit(photo, max);
            last = (Encode(b, quality), b.PixelWidth, b.PixelHeight);
            if (last.Item1.Length < PhotoLimit) break;
        }
        return last;
    }
}
