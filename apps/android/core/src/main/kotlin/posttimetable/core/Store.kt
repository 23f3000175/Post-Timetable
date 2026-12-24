package posttimetable.core

import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.SecureRandom
import kotlinx.serialization.SerializationException
import kotlinx.serialization.encodeToString

/** Protects the sign-ins on disk. */
interface Vault {
    fun lock(plain: String): String
    /** Returns null when it was locked on another device. */
    fun unlock(locked: String): String?
}

/** The user's own photos and videos, used where they are. */
interface Originals {
    fun open(path: String): InputStream
    suspend fun exists(path: String): Boolean
    /** Is it still there? May update the item when the file was changed or moved. */
    suspend fun locate(m: MediaItem, search: Boolean = true): Boolean
    /** The app no longer needs this file. */
    fun release(path: String) {}
}

/** Everything lives in one folder: a JSON file plus any copied media. */
class Store(val folder: File, private val vault: Vault, val originals: Originals) {
    private val file = File(folder, "timetable.json")
    val mediaFolder = File(folder, "media").apply { mkdirs() }
    val db: Database = load()
    var changed: () -> Unit = {}
    private var locked: String? = null // what the vault holds now

    private fun load(): Database {
        val backup = File(folder, "timetable.json.bak")
        if (!file.exists()) return Database()
        val db = read(file) ?: read(backup) ?: throw UserError("Your saved posts can't be read. Nothing has been deleted.")
        db.vault?.let(vault::unlock)?.let { plain ->
            try { db.accounts = json.decodeFromString(plain) } catch (_: SerializationException) { }
        }
        return db
    }

    private fun read(f: File): Database? = try { json.decodeFromString<Database>(f.readText()) } catch (_: SerializationException) { null } catch (_: IOException) { null }

    fun save() {
        val plain = if (db.accounts.isEmpty()) null else json.encodeToString(db.accounts)
        if (plain == null || plain != locked || db.vault == null) db.vault = plain?.let(vault::lock)
        locked = plain
        val tmp = File(folder, "timetable.json.tmp")
        FileOutputStream(tmp).use { it.write(json.encodeToString(db).toByteArray()); it.fd.sync() }
        if (file.exists()) Files.copy(file.toPath(), File(folder, "timetable.json.bak").toPath(), StandardCopyOption.REPLACE_EXISTING)
        Files.move(tmp.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
        changed()
    }

    fun copyOf(m: MediaItem) = File(mediaFolder, m.file)
    fun thumbOf(id: String) = File(mediaFolder, "$id.thumb.jpg")

    /** Opens a photo or video, starting [from] bytes in. */
    fun open(m: MediaItem, from: Long = 0): InputStream {
        val path = m.path ?: return FileInputStream(copyOf(m)).also { it.channel.position(from) }
        val s = originals.open(path)
        if (s is FileInputStream) try { s.channel.position(s.channel.position() + from); return s } catch (_: IOException) { }
        var left = from
        while (left > 0) { val n = s.skip(left); if (n <= 0) { if (s.read() < 0) throw IOException("The file is shorter than expected."); left-- } else left -= n }
        return s
    }

    /** Delete the app's copies once their posts are out. Never touches an original. */
    fun deleteSpent(hours: Double?): Int {
        if (hours == null) return 0
        var n = 0
        for ((id, at) in Rules.mediaDoneAt(db.posts, db.media)) {
            val m = db.media.getValue(id)
            if (at + hours * Clock.HOUR > Clock.now() || m.path != null || !drop(copyOf(m))) continue
            m.gone = Clock.now()
            n++
        }
        if (n > 0) save()
        return n
    }

    fun dropUnusedMedia(olderThan: Long) {
        val used = db.posts.flatMapTo(mutableSetOf()) { it.media }
        for ((id, m) in db.media.toMap()) {
            if (id in used || Clock.now() - m.addedAt < olderThan) continue
            val path = m.path
            if (path == null) { if (!drop(copyOf(m))) continue } else if (db.media.values.none { it !== m && it.path == path }) originals.release(path)
            drop(thumbOf(id))
            db.media -= id
        }
    }

    private fun drop(f: File) = !f.exists() || f.delete()

    companion object {
        private val random = SecureRandom()
        fun newId() = ByteArray(8).also(random::nextBytes).joinToString("") { "%02x".format(it) }
    }
}

/** Adds photos and videos, either in place or as a copy. */
object Library {
    fun extensionFor(type: String) = when (type) {
        "image/jpeg" -> "jpg"; "image/gif" -> "gif"; "video/mp4" -> "mp4"; "video/quicktime" -> "mov"; "video/webm" -> "webm"
        else -> throw UserError("Use a photo, a GIF, or an MP4, MOV or WebM video.")
    }

    fun link(store: Store, path: String, name: String, type: String, size: Long, mtime: Double, sig: String?, w: Int?, h: Int?, duration: Double?): MediaItem {
        val id = Store.newId()
        return MediaItem(id, "$id.${extensionFor(type)}", name, type, size = size, w = w, h = h, duration = duration, addedAt = Clock.now(), path = path, mtime = mtime, sig = sig).also { store.db.media += id to it }
    }

    /** Runs on a background thread. Add the result to the store on the engine's thread. */
    fun copy(store: Store, from: InputStream, name: String, type: String, w: Int?, h: Int?, duration: Double?, progress: (Long) -> Unit = {}): MediaItem {
        val id = Store.newId()
        val m = MediaItem(id, "$id.${extensionFor(type)}", name, type, w = w, h = h, duration = duration, addedAt = Clock.now())
        val dest = store.copyOf(m)
        try {
            FileOutputStream(dest).use { to ->
                val buffer = ByteArray(1 shl 18)
                while (true) { val n = from.read(buffer); if (n < 0) break; to.write(buffer, 0, n); m.size += n; progress(m.size) }
            }
        } catch (e: IOException) {
            dest.delete()
            throw UserError("The file couldn't be copied: ${e.message}")
        }
        return m
    }
}
