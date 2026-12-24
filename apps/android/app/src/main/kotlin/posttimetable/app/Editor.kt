package posttimetable.app

import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.temporal.ChronoUnit
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import posttimetable.core.Findings
import posttimetable.core.Platform
import posttimetable.core.Post
import posttimetable.core.PostEdit
import posttimetable.core.Rules
import posttimetable.core.Target
import posttimetable.core.UserError
import posttimetable.core.json

/** One post being written or changed. Nothing reaches the timetable until it's saved. */
class Editor(private val desk: Desk, post: Post?, copy: Boolean, day: LocalDate? = null, hour: Int? = null) {
    val id = if (copy) null else post?.id
    val draft = post == null || copy || post.draft
    var caption by mutableStateOf(post?.caption.orEmpty())
    val media = mutableStateListOf<String>().apply { post?.media?.let { all -> addAll(all.filter { !copy || desk.db.media[it]?.gone == 0L }) } }
    val targets = mutableStateMapOf<Platform, Target>()
    var time: LocalDateTime by mutableStateOf(post?.time?.takeIf { !copy }?.let(::local) ?: sensible(day, hour))
    var tab by mutableStateOf<Platform?>(null)
    var tried by mutableStateOf(false)
    var busy by mutableStateOf(false)
    var error by mutableStateOf<String?>(null)
    val adding = mutableStateMapOf<Uri, Float>()
    private var start = ""

    init {
        if (post != null) for ((p, t) in post.ordered()) targets[p] = Target(text = t.text, byHand = t.byHand, via = t.via, beyondPick = t.beyondPick.takeIf { !copy }, title = t.title, tags = t.tags, category = t.category, privacy = t.privacy, kids = t.kids)
        else for (p in desk.db.posts.lastOrNull()?.ordered()?.map { it.first } ?: Platform.entries.filter(desk.engine::connected)) targets[p] = Target()
        start = save()
    }

    @Serializable private class Saved(val id: String?, val draft: Boolean, val caption: String, val media: List<String>, val targets: Map<String, Target>, val time: String)
    fun save() = json.encodeToString(Saved(id, draft, caption, media.toList(), Platform.entries.mapNotNull { p -> targets[p]?.let { p.id to it } }.toMap(), time.toString()))
    val changed get() = adding.isNotEmpty() || save() != start

    val saved get() = id?.let { i -> desk.db.posts.find { it.id == i } }
    fun postedOn(p: Platform) = saved?.targets?.get(p.id)?.isPosted == true
    fun change(p: Platform, f: (Target) -> Target) { targets[p] = f(targets[p] ?: return); error = null }
    fun asPost() = Post("", caption = caption, media = media.toList(), targets = Platform.entries.filter { it in targets && !postedOn(it) }.associate { it.id to targets.getValue(it) }, time = time.ms())
    fun check(): Map<Platform, Findings> = Rules.check(asPost(), desk.db.media, desk.db.settings)

    fun add(uris: List<Uri>) {
        error = null
        for (u in uris) desk.attempt {
            adding[u] = 0f
            try { media += Adder(desk.host).add(u) { adding[u] = it }.id } finally { adding.remove(u) }
        }
    }

    fun save(asDraft: Boolean) {
        tried = true
        error = when {
            adding.isNotEmpty() -> "Wait for the files to finish loading."
            asDraft -> null
            targets.isEmpty() -> "Pick at least one place to post."
            check().values.any { it.errors.isNotEmpty() } -> "Fix the points marked in red first."
            else -> null
        }
        if (error != null) return
        val was = saved
        val at = time.ms()
        work {
            val edit = PostEdit(caption, media.toList(), targets.entries.associate { it.key.id to it.value }, at, asDraft)
            val post = if (id == null) desk.engine.create(edit) else { desk.engine.update(id, edit); desk.engine.db.posts.first { it.id == id } }
            close()
            val mine = if (asDraft) emptyList() else post.ordered().filter { it.second.status == "toset" }.map { it.first.title }
            desk.screen.say(if (mine.isNotEmpty()) "Saved. Now schedule it on ${join(mine)}: see Needs you in List." else if (asDraft) "Draft saved." else if (was?.draft == false) "Saved. Goes out ${desk.words.stamp(at)}." else "Scheduled for ${desk.words.stamp(at)}.")
        }
    }

    fun postNow() {
        if (changed) { error = "Save your changes first, then post."; return }
        desk.screen.ask("Post this now instead of ${desk.words.stamp(time.ms())}?", "Post now") { work { desk.engine.postNow(id!!); close(); desk.screen.say("Sending it now.") } }
    }

    fun duplicate() = leave {
        val post = saved ?: return@leave
        val lost = post.media.any { (desk.db.media[it]?.gone ?: 0L) > 0 }
        desk.screen.editor = Editor(desk, post, true)
        desk.screen.say(if (lost) "This is a copy, but its photos or videos were deleted after posting. Add them again." else "This is a copy. Pick a new time for it.", lost)
    }

    fun delete() = desk.screen.ask("Delete this post?", "Delete") {
        val live = saved?.ordered().orEmpty().filter { it.second.status == "handed" }
        val own = live.filter { it.second.manual }.map { it.first.title }
        work {
            desk.engine.delete(id!!)
            close()
            desk.screen.say(if (own.isNotEmpty()) "Deleted here. Delete it on ${join(own)} too, or it will still go out." else if (live.any { it.first == Platform.YouTube }) "Deleted here. The video stays on YouTube as private." else "Post deleted.", own.isNotEmpty())
        }
    }

    /** Closes the editor, after asking when something would be lost. */
    fun leave(then: () -> Unit = {}) { if (changed) desk.screen.ask("Close without saving your changes?", "Close") { close(); then() } else { close(); then() } }
    private fun close() { if (desk.screen.editor === this) desk.screen.editor = null }
    private fun work(run: suspend () -> Unit) { busy = true; desk.attempt { try { run() } catch (e: UserError) { error = e.message } finally { busy = false } } }

    companion object {
        /** At least an hour from now and not in the night, or the day and hour the user pressed. */
        private fun sensible(day: LocalDate?, hour: Int?): LocalDateTime {
            val now = LocalDateTime.now()
            var t = now.truncatedTo(ChronoUnit.HOURS).plusHours(2)
            if (t.hour >= 22) t = t.toLocalDate().plusDays(1).atTime(9, 0)
            if (t.hour < 9) t = t.toLocalDate().atTime(9, 0)
            if (day == null) return t
            val wish = LocalDateTime.of(day, LocalTime.of(hour ?: 18, 0))
            if (wish > (if (hour == null) t else now)) return wish
            return if (hour == null) t else now.plusMinutes(9).truncatedTo(ChronoUnit.MINUTES).let { it.withMinute(it.minute / 5 * 5) }
        }

        fun restore(desk: Desk, text: String): Editor? = try {
            val s = json.decodeFromString<Saved>(text)
            Editor(desk, s.id?.let { i -> desk.db.posts.find { it.id == i } ?: return null }, false).apply {
                caption = s.caption
                media.clear(); media += s.media.filter { it in desk.db.media }
                targets.clear(); for ((p, t) in s.targets) targets[Platform.of(p)] = t
                time = LocalDateTime.parse(s.time)
            }
        } catch (_: RuntimeException) { null }
    }
}
