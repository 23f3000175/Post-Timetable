using System.Buffers.Binary;

namespace PostTimetable.Core;

public static class MediaTypes
{
    public static readonly IReadOnlyDictionary<string, string> ByExtension = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
    { [".jpg"] = "image/jpeg", [".jpeg"] = "image/jpeg", [".gif"] = "image/gif", [".mp4"] = "video/mp4", [".m4v"] = "video/mp4", [".mov"] = "video/quicktime", [".webm"] = "video/webm" };
    public static string ExtensionFor(string type) => type switch { "image/jpeg" => "jpg", "image/gif" => "gif", "video/mp4" => "mp4", "video/quicktime" => "mov", "video/webm" => "webm", _ => throw new UserError("Use a photo, a GIF, or an MP4, MOV or WebM video.") };
}

/// <summary>Reads the length and picture size of an MP4 or MOV from its header, without any codecs.</summary>
public static class Mp4
{
    public static (double? Seconds, int? W, int? H) Read(string file)
    {
        double? seconds = null; int? w = null, h = null;
        try
        {
            using var f = File.OpenRead(file);
            Walk(f, 0, f.Length, 0);
            return (seconds, w, h);

            void Walk(FileStream s, long at, long end, int depth)
            {
                Span<byte> head = stackalloc byte[16];
                while (at + 8 <= end)
                {
                    s.Position = at;
                    s.ReadExactly(head[..8]);
                    long size = BinaryPrimitives.ReadUInt32BigEndian(head);
                    var type = System.Text.Encoding.Latin1.GetString(head[4..8]);
                    long body = at + 8;
                    if (size == 1) { s.ReadExactly(head[..8]); size = BinaryPrimitives.ReadInt64BigEndian(head); body += 8; }
                    else if (size == 0) size = end - at;
                    if (size < 8 || at + size > end) return;
                    if (type is "moov" or "trak" && depth < 3) Walk(s, body, at + size, depth + 1);
                    else if (type == "mvhd")
                    {
                        var b = new byte[32]; s.Position = body; s.ReadExactly(b);
                        var (scale, length) = b[0] == 1 ? (BinaryPrimitives.ReadUInt32BigEndian(b.AsSpan(20)), BinaryPrimitives.ReadInt64BigEndian(b.AsSpan(24))) : (BinaryPrimitives.ReadUInt32BigEndian(b.AsSpan(12)), BinaryPrimitives.ReadUInt32BigEndian(b.AsSpan(16)));
                        if (scale > 0) seconds = (double)length / scale;
                    }
                    else if (type == "tkhd")
                    {
                        var b = new byte[Math.Min(104, size - (body - at))]; s.Position = body; s.ReadExactly(b);
                        var m = b[0] == 1 ? 52 : 40; // the turn matrix, then width and height as 16.16 numbers
                        if (b.Length >= m + 44)
                        {
                            int tw = BinaryPrimitives.ReadUInt16BigEndian(b.AsSpan(m + 36)), th = BinaryPrimitives.ReadUInt16BigEndian(b.AsSpan(m + 40));
                            var turned = BinaryPrimitives.ReadInt32BigEndian(b.AsSpan(m)) == 0;
                            if (tw > 0 && th > 0) (w, h) = turned ? (th, tw) : (tw, th);
                        }
                    }
                    at += size;
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return (seconds, w, h); }
    }
}
