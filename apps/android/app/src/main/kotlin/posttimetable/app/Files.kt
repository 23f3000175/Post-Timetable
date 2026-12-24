package posttimetable.app

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.database.MatrixCursor
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageDecoder
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Binder
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import posttimetable.core.Library
import posttimetable.core.MediaItem
import posttimetable.core.Originals
import posttimetable.core.UserError

/** The user's own photos and videos. Android gives this app lasting permission to read just the ones that were picked. */
class UriFiles(private val c: Context) : Originals {
    private fun descriptor(path: String): ParcelFileDescriptor = try { c.contentResolver.openFileDescriptor(Uri.parse(path), "r") ?: throw FileNotFoundException("it isn't there any more") }
        catch (_: SecurityException) { throw FileNotFoundException("Android no longer lets the app read it") }
        catch (e: IllegalArgumentException) { throw FileNotFoundException(e.message) }

    override fun open(path: String): InputStream = ParcelFileDescriptor.AutoCloseInputStream(descriptor(path))
    override suspend fun exists(path: String) = size(path) != null

    /** Null when it can't be opened, -1 when the size isn't known. */
    private suspend fun size(path: String) = withContext(Dispatchers.IO) { try { descriptor(path).use { it.statSize } } catch (_: IOException) { null } }

    // Moving or renaming a file on the phone doesn't change its address, so there's nothing to search for.
    override suspend fun locate(m: MediaItem, search: Boolean): Boolean {
        val size = size(m.path ?: return true) ?: return false
        if (size > 0) m.size = size
        return size != 0L
    }

    override fun release(path: String) { try { c.contentResolver.releasePersistableUriPermission(Uri.parse(path), Intent.FLAG_GRANT_READ_URI_PERMISSION) } catch (_: SecurityException) { } }
}

/** Brings a photo or video into a post. */
class Adder(private val host: Host) {
    private val resolver = host.app.contentResolver
    private val store = host.engine.store

    suspend fun add(uri: Uri, progress: (Float) -> Unit): MediaItem {
        val io = Dispatchers.IO
        val (name, size) = withContext(io) { about(uri) }
        val type = when (val t = withContext(io) { resolver.getType(uri) }.orEmpty().lowercase()) { "video/x-m4v", "video/m4v" -> "video/mp4"; "image/jpg" -> "image/jpeg"; else -> t }
        val picture: Bitmap?
        val m: MediaItem
        if (type.startsWith("video/")) {
            Library.extensionFor(type)
            val v = withContext(io) { video(uri) }
            picture = v.frame
            m = original(uri, name, type, size, v.w, v.h, v.seconds, progress)
        } else if (type.startsWith("image/")) {
            val p = withContext(io) { photo(uri, name) }
            picture = p.small
            // Instagram only takes JPEG and X stops at 5 MB, so other photos get a converted version.
            m = if (type == "image/gif" || (type == "image/jpeg" && size in 1..PHOTO_LIMIT)) original(uri, name, type, size, p.w, p.h, null, progress)
            else withContext(io) {
                val (bytes, w, h) = convert(uri, name)
                Library.copy(store, ByteArrayInputStream(bytes), name, "image/jpeg", w, h, null)
            }.also { store.db.media += it.id to it }
        } else throw UserError("$name isn't a photo or video.")
        if (picture != null) m.thumb = withContext(io) { try { store.thumbOf(m.id).outputStream().use { fit(picture, 480).compress(Bitmap.CompressFormat.JPEG, 82, it) } } catch (_: IOException) { false } }
        store.save()
        return m
    }

    private suspend fun original(uri: Uri, name: String, type: String, size: Long, w: Int?, h: Int?, seconds: Double?, progress: (Float) -> Unit): MediaItem {
        // Files that only exist online, or that Android won't keep open for the app, have to be copied.
        if (!store.db.settings.keepCopies && size > 0 && keep(uri)) return Library.link(store, uri.toString(), name, type, size, 0.0, null, w, h, seconds)
        return withContext(Dispatchers.IO) {
            val from = try { resolver.openInputStream(uri) } catch (_: SecurityException) { null } catch (_: IOException) { null } ?: throw UserError("$name can't be opened.")
            from.use { Library.copy(store, it, name, type, w, h, seconds) { n -> if (size > 0) progress(n.toFloat() / size) } }
        }.also { store.db.media += it.id to it }
    }

    private fun keep(uri: Uri) = try { resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION); true } catch (_: SecurityException) { false }

    private fun about(uri: Uri): Pair<String, Long> {
        var name = uri.lastPathSegment ?: "File"
        var size = 0L
        try {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use {
                if (it.moveToFirst()) { if (!it.isNull(0)) name = it.getString(0); if (!it.isNull(1)) size = it.getLong(1) }
            }
        } catch (_: RuntimeException) { }
        return name to size
    }

    private class Video(val seconds: Double?, val w: Int?, val h: Int?, val frame: Bitmap?)
    private fun video(uri: Uri): Video {
        val r = MediaMetadataRetriever()
        return try {
            r.setDataSource(host.app, uri)
            fun n(key: Int) = r.extractMetadata(key)?.toIntOrNull()
            val turned = n(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION).let { it == 90 || it == 270 }
            val w = n(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)
            val h = n(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)
            val seconds = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()?.let { it / 1000.0 }
            val at = min(1.0, (seconds ?: 0.0) / 2).times(1_000_000).toLong()
            Video(seconds, if (turned) h else w, if (turned) w else h, r.getScaledFrameAtTime(at, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 480, 480))
        } catch (_: RuntimeException) { Video(null, null, null, null) } catch (_: IOException) { Video(null, null, null, null) }
        finally { r.release() }
    }

    private class Photo(val w: Int, val h: Int, val small: Bitmap)
    private fun photo(uri: Uri, name: String): Photo {
        var full = 0 to 0
        val small = decode(uri, name, 480) { w, h -> full = w to h }
        return Photo(full.first, full.second, small)
    }

    /** Opens a photo the right way up, at most [side] pixels on its longer side. */
    private fun decode(uri: Uri, name: String, side: Int, size: (Int, Int) -> Unit = { _, _ -> }): Bitmap = try {
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(resolver, uri)) { d, info, _ ->
            size(info.size.width, info.size.height)
            val s = min(1.0, side.toDouble() / max(info.size.width, info.size.height))
            d.setTargetSize(max(1, (info.size.width * s).roundToInt()), max(1, (info.size.height * s).roundToInt()))
            d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
    } catch (_: IOException) { throw UserError("$name can't be read. Save it as JPG or PNG and add it again.") }
    catch (_: SecurityException) { throw UserError("$name can't be opened.") }
    catch (_: OutOfMemoryError) { throw UserError("$name is too large to open on this phone.") }

    /** A smaller picture on white, because JPEG has no see-through parts. */
    private fun fit(b: Bitmap, side: Int): Bitmap {
        val s = min(1f, side.toFloat() / max(b.width, b.height))
        if (s == 1f && !b.hasAlpha()) return b
        val out = Bitmap.createBitmap(max(1, (b.width * s).roundToInt()), max(1, (b.height * s).roundToInt()), Bitmap.Config.ARGB_8888)
        Canvas(out).apply { drawColor(Color.WHITE); scale(out.width.toFloat() / b.width, out.height.toFloat() / b.height); drawBitmap(b, 0f, 0f, android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG)) }
        return out
    }

    private fun convert(uri: Uri, name: String): Triple<ByteArray, Int, Int> {
        var side = 4096
        while (true) {
            val b = fit(decode(uri, name, side), side)
            for (quality in intArrayOf(92, 85, 75)) {
                val out = ByteArrayOutputStream()
                b.compress(Bitmap.CompressFormat.JPEG, quality, out)
                if (out.size() <= PHOTO_LIMIT) return Triple(out.toByteArray(), b.width, b.height)
            }
            side = side * 3 / 4
        }
    }

    private companion object { const val PHOTO_LIMIT = 4_800_000 } // X stops at 5 MB
}

/** Lets one other app read one file, when the user posts by hand. */
class ShareProvider : ContentProvider() {
    private fun item(uri: Uri): MediaItem? = context?.host?.db?.media?.get(uri.pathSegments.firstOrNull())?.takeIf { it.gone == 0L }
    override fun onCreate() = true
    override fun getType(uri: Uri) = item(uri)?.type
    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor {
        val m = item(uri)
        val columns = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        return MatrixCursor(columns).apply { if (m != null) addRow(columns.map { when (it) { OpenableColumns.DISPLAY_NAME -> m.name; OpenableColumns.SIZE -> m.size; else -> null } }) }
    }
    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw SecurityException("Read only")
        val m = item(uri) ?: throw FileNotFoundException()
        val me = Binder.clearCallingIdentity()
        try {
            val path = m.path ?: return ParcelFileDescriptor.open(context!!.host.engine.store.copyOf(m), ParcelFileDescriptor.MODE_READ_ONLY)
            return context!!.contentResolver.openFileDescriptor(Uri.parse(path), "r") ?: throw FileNotFoundException()
        } finally { Binder.restoreCallingIdentity(me) }
    }
    override fun insert(uri: Uri, values: ContentValues?) = null
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0

    companion object { fun uri(c: Context, m: MediaItem): Uri = Uri.Builder().scheme("content").authority(c.packageName + ".files").appendPath(m.id).appendPath(m.name).build() }
}
