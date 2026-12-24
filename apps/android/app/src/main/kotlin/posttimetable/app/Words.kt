package posttimetable.app

import android.content.Context
import android.text.format.DateFormat
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.WeekFields
import java.util.Locale
import posttimetable.core.Alerts
import posttimetable.core.Clock
import posttimetable.core.Database
import posttimetable.core.Engine
import posttimetable.core.Platform
import posttimetable.core.Post
import posttimetable.core.Reach
import posttimetable.core.Target
import posttimetable.core.Way

fun local(ms: Long): LocalDateTime = LocalDateTime.ofInstant(Instant.ofEpochMilli(ms), ZoneId.systemDefault())
fun LocalDateTime.ms() = atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
fun plural(n: Int, one: String, many: String = one + "s") = if (n == 1) "1 $one" else "$n $many"
fun scheduler(p: Platform) = "${p.title}'s scheduler"
fun join(x: List<String>) = if (x.size < 2) x.joinToString() else x.dropLast(1).joinToString() + " and " + x.last()

/** How dates, posts and their state are described. */
class Words(c: Context, private val engine: Engine) {
    private val clock24 = DateFormat.is24HourFormat(c)
    private val timeForm = DateTimeFormatter.ofPattern(if (clock24) "HH:mm" else "h:mm a", Locale.getDefault())
    private val firstDay: DayOfWeek = WeekFields.of(Locale.getDefault()).firstDayOfWeek
    private fun form(p: String) = DateTimeFormatter.ofPattern(p, Locale.getDefault())
    val is24 get() = clock24

    fun time(t: LocalTime): String = timeForm.format(t)
    fun time(ms: Long) = time(local(ms).toLocalTime())
    fun day(d: LocalDate): String = form("EEE d MMM").format(d)
    fun day(ms: Long) = day(local(ms).toLocalDate())
    fun long(d: LocalDate): String = form("EEEE d MMMM").format(d)
    fun month(d: LocalDate): String = form("LLLL yyyy").format(d)
    fun short(d: DayOfWeek): String = d.getDisplayName(java.time.format.TextStyle.SHORT, Locale.getDefault())
    fun stamp(ms: Long) = "${day(ms)}, ${time(ms)}"
    fun hour(h: Int): String = form(if (clock24) "HH:00" else "h a").format(LocalTime.of(h, 0))
    fun weekStart(d: LocalDate): LocalDate = d.minusDays(((d.dayOfWeek.value - firstDay.value + 7) % 7).toLong())

    fun title(p: Post, db: Database) = Alerts.titleOf(p).let { t -> if (t == "Untitled post") p.media.firstOrNull()?.let { db.media[it]?.name }?.ifEmpty { null } ?: t else t }

    fun status(post: Post, p: Platform, t: Target): String {
        if (post.draft) return "Draft"
        val name = p.title
        val theirs = scheduler(p)
        val ahead = post.at > Clock.now()
        when (t.status) {
            "posted" -> return if (t.assumed) "Left to $theirs for ${stamp(post.at)}" else "Posted ${stamp(if (t.postedAt > 0) t.postedAt else post.at)}"
            "sending" -> return if (ahead) "Going to $theirs now" else "Being sent now"
            "handed" -> return when {
                t.manual -> "You scheduled it on $name for ${stamp(post.at)}"
                t.stale && ahead -> (if (engine.net.isOffline) "Offline, so your" else "Your") + " change hasn't reached $name yet"
                ahead -> "$theirs has it and will release it on time"
                else -> "With $name, checking that it went out"
            }
            "toset" -> return if (!t.moved) "Ready for you to schedule there" else if (engine.reachOf(p, post.at) == Reach.Beyond) "Delete the one you scheduled on $name, because the new time is too far ahead" else "Change it on $name too"
            "remind" -> return "Ready for you to post"
            "missed" -> return "Late. This phone was off or offline at the set time"
            "failed" -> return t.error ?: "Failed"
        }
        if (t.held) return if (ahead) "Waiting for the internet" else if (engine.db.settings.whenOffline == "ask" && !t.asap) "Waiting for the internet. You'll be asked when it's back" else "Waiting for the internet. Goes out when it's back"
        t.error?.let { return "$it Trying again at ${time(t.nextTry)}." }
        val far = engine.reachOf(p, post.at) == Reach.Beyond
        return when (engine.wayOf(p, t)) {
            Way.App -> "Post Timetable will post it"
            Way.HandOver -> if (far) "Kept here until ${day(engine.opensAt(p, post.at))}, then goes to $theirs" else if (engine.reachOf(p, post.at) == Reach.Soon) "Post Timetable will post it" else "Going to $theirs"
            Way.HandSet -> if (far) "Kept here until ${day(engine.opensAt(p, post.at))}, then you schedule it on $name" else "Will remind you to post"
            Way.Remind -> "Will remind you to post"
        }
    }

    fun summary(post: Post): String {
        val all = post.ordered()
        (all.firstOrNull { it.second.status == "failed" || it.second.status == "missed" } ?: all.firstOrNull { (_, t) -> t.error != null || t.held || t.status in setOf("remind", "toset", "sending") })
            ?.let { (p, t) -> return "${p.title}: ${status(post, p, t)}" }
        if (post.isDone) return "Posted"
        return all.mapNotNull { (p, t) ->
            when (t.status) {
                "posted" -> null
                "handed" -> "With ${scheduler(p)}"
                else -> {
                    val way = engine.wayOf(p, t)
                    if (way == Way.App) "Automatic"
                    else if (way != Way.Remind && engine.reachOf(p, post.at) == Reach.Beyond) "${p.title} from ${day(engine.opensAt(p, post.at))}"
                    else if (way == Way.HandOver) "Automatic" else "Reminder"
                }
            }
        }.distinct().joinToString()
    }

    companion object {
        fun isAlert(p: Post) = p.targets.values.any { it.status == "failed" || it.status == "missed" }
        fun needsYou(p: Post) = !p.draft && p.targets.values.any { it.status in setOf("failed", "missed", "remind", "toset") }
        fun movable(p: Post) = !p.draft && !p.isBusy && p.targets.values.any { !it.isPosted }
        fun size(b: Long) = if (b >= 1_000_000_000) "%.1f GB".format(b / 1e9) else if (b >= 1_000_000) "${Math.round(b / 1e6)} MB" else if (b > 0) "${maxOf(1, b / 1000)} KB" else "0 MB"
    }
}
