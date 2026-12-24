package posttimetable.app

import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.YearMonth
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import posttimetable.core.Clock
import posttimetable.core.Post

/** Hold a post and drop it on another day or hour. */
class Drag(private val desk: Desk) {
    val zones = mutableStateMapOf<Any, Rect>()
    var post by mutableStateOf<Post?>(null)
    var at by mutableStateOf(Offset.Zero)
    var origin = Offset.Zero
    val over get() = if (post == null) null else zones.entries.firstOrNull { it.value.contains(at) }?.key

    fun drop() {
        val p = post ?: return
        val where = over
        post = null
        val old = local(p.at)
        val new = when (where) { is LocalDate -> LocalDateTime.of(where, old.toLocalTime()); is LocalDateTime -> where.withMinute(old.minute); else -> return }
        if (new == old.withSecond(0).withNano(0) || new == old) return
        desk.attempt { desk.engine.reschedule(listOf(p.id to new.ms())); desk.screen.say("Moved to ${desk.words.stamp(new.ms())}.") }
    }
}

@Composable
private fun Modifier.zone(drag: Drag, key: Any): Modifier {
    DisposableEffect(key) { onDispose { drag.zones.remove(key) } }
    return onGloballyPositioned { drag.zones[key] = it.boundsInRoot() }
}

@Composable
private fun Modifier.draggable(drag: Drag, post: Post): Modifier {
    if (!Words.movable(post)) return this
    val haptic = LocalHapticFeedback.current
    val now by rememberUpdatedState(post)
    var place: LayoutCoordinates? = remember { null }
    return onGloballyPositioned { place = it }.pointerInput(post.id) {
        detectDragGesturesAfterLongPress(
            { haptic.performHapticFeedback(HapticFeedbackType.LongPress); drag.at = (place?.positionInRoot() ?: Offset.Zero) + it; drag.post = now },
            { drag.drop() }, { drag.post = null }) { c, by -> c.consume(); drag.at += by }
    }.alpha(if (drag.post?.id == post.id) .4f else 1f)
}

@Composable
fun CalendarScreen(desk: Desk) {
    val k = colors
    val s = desk.screen
    val w = desk.words
    val drag = remember(desk) { Drag(desk) }
    val scroll = rememberScrollState()
    Box(Modifier.onGloballyPositioned { drag.origin = it.positionInRoot() }) {
        Column(Modifier.verticalScroll(scroll).padding(12.dp, 8.dp, 12.dp, 96.dp), Arrangement.spacedBy(12.dp)) {
            Rail(desk)
            Card(radius = 20.dp, pad = PaddingValues(0.dp, 8.dp)) {
                Row(Modifier.padding(12.dp, 4.dp).clip(RoundedCornerShape(12.dp)).background(k.soft).padding(3.dp)) {
                    for ((id, name) in listOf("month" to "Month", "week" to "Week", "day" to "Day")) {
                        val on = s.mode == id
                        Box(Modifier.weight(1f).clip(RoundedCornerShape(10.dp)).background(if (on) k.go else k.soft).clickable { s.mode = id }.heightIn(min = 40.dp), Alignment.Center) { T(name, weight = FontWeight.Medium, color = if (on) k.goInk else k.ink2) }
                    }
                }
                val step = { n: Long -> s.day = when (s.mode) { "month" -> s.day.plusMonths(n).let { d -> if (YearMonth.from(d) == YearMonth.now()) LocalDate.now() else d.withDayOfMonth(1) }; "week" -> s.day.plusWeeks(n); else -> s.day.plusDays(n) } }
                Row(Modifier.padding(start = 16.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    val start = w.weekStart(s.day)
                    Title(when (s.mode) { "month" -> w.month(s.day); "week" -> "${start.dayOfMonth} to ${w.day(start.plusDays(6)).substringAfter(' ')}"; else -> if (s.day == LocalDate.now()) "Today, ${w.day(s.day)}" else w.long(s.day) }, Modifier.weight(1f), 21.sp)
                    if (s.day != LocalDate.now()) Btn("Today", kind = Kind.Quiet) { s.day = LocalDate.now() }
                    IconBtn(Icons.left, "Earlier") { step(-1) }
                    IconBtn(Icons.right, "Later") { step(1) }
                }
                val posts = desk.db.posts.filter { !it.draft && it.time != null }.sortedBy { it.at }.groupBy { local(it.at).toLocalDate() }
                when (s.mode) { "month" -> Month(desk, drag, posts); "week" -> Week(desk, drag, posts); else -> DayHours(desk, drag, posts) }
            }
        }
        drag.post?.let { p ->
            Row(Modifier.offset { IntOffset((drag.at.x - drag.origin.x - 60.dp.toPx()).roundToInt(), (drag.at.y - drag.origin.y - 64.dp.toPx()).roundToInt()) }.widthIn(max = 240.dp).clip(RoundedCornerShape(12.dp)).background(k.go).padding(12.dp, 9.dp)) {
                val to = when (val z = drag.over) { is LocalDate -> w.day(z); is LocalDateTime -> w.hour(z.hour); else -> null }
                Bold(if (to == null) w.title(p, desk.db) else "Move to $to", color = k.goInk, lines = 1)
            }
        }
    }
}

/** The next post, and whether anything waits for the user. */
@Composable
private fun Rail(desk: Desk) {
    val k = colors
    val db = desk.db
    var now by remember { mutableLongStateOf(Clock.now()) }
    LaunchedEffect(Unit) { while (true) { now = Clock.now(); delay(1000 - now % 1000) } }
    val next = db.posts.filter { !it.draft && it.at > now && !it.isDone }.minByOrNull { it.at }
    val needs = db.posts.count(Words::needsYou)
    val held = db.posts.count { p -> !p.draft && p.targets.values.any { it.status == "waiting" && it.held } }
    Card(color = k.rail, radius = 20.dp, pad = PaddingValues(16.dp, 13.dp)) {
        Bold("Next out")
        if (next == null) T("Nothing is scheduled.", Modifier.padding(top = 2.dp)) else {
            val left = (next.at - now).coerceAtLeast(0) / 1000
            val days = left / 86400
            Column(Modifier.clip(RoundedCornerShape(10.dp)).clickable { desk.open(next.id) }.fillMaxWidth()) {
                androidx.compose.material3.Text(if (days > 0) "${plural(days.toInt(), "day")} ${left % 86400 / 3600} h" else "%02d:%02d:%02d".format(left / 3600, left % 3600 / 60, left % 60), fontSize = 40.sp, lineHeight = 46.sp, fontWeight = FontWeight.Bold, style = androidx.compose.ui.text.TextStyle(fontFamily = barlow, fontFeatureSettings = "tnum"))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { Bold(desk.words.stamp(next.at), size = 15.sp); Codes(next.ordered()) }
                T(desk.words.title(next, db), lines = 1)
            }
        }
        if (needs > 0 || held > 0) Row(Modifier.padding(top = 10.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(k.paper).clickable { desk.screen.tab = Tab.List }.padding(14.dp, 11.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) { if (needs > 0) Bold(if (needs == 1) "1 post needs you" else "$needs posts need you"); if (held > 0) T("${plural(held, "post")} waiting for the internet") }
            androidx.compose.material3.Icon(Icons.right, null, Modifier.size(22.dp))
        }
        Notify(desk)
    }
}

/** Without notifications the user would miss reminders, so offer to turn them on once something is planned. */
@Composable
private fun Notify(desk: Desk) {
    val state = phoneState(desk)
    if (state.notifications || desk.db.posts.none { !it.draft && !it.isDone }) return
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok -> if (!ok) openNotificationSettings(desk.activity) }
    Card(Modifier.padding(top = 10.dp), colors.mark2) {
        T("Notifications are off, so you'd miss reminders and late posts.")
        Btn("Turn on", Modifier.padding(top = 8.dp), Kind.Go) { if (Build.VERSION.SDK_INT >= 33) ask.launch(Manifest.permission.POST_NOTIFICATIONS) else openNotificationSettings(desk.activity) }
    }
}

@Composable
private fun Month(desk: Desk, drag: Drag, posts: Map<LocalDate, List<Post>>) {
    val k = colors
    val s = desk.screen
    val w = desk.words
    val first = s.day.withDayOfMonth(1)
    val start = w.weekStart(first)
    val weeks = if (start.plusDays(35).month == first.month) 6 else 5
    Column(Modifier.padding(horizontal = 6.dp)) {
        Row { for (i in 0L..6L) Box(Modifier.weight(1f).padding(vertical = 4.dp), Alignment.Center) { Small(w.short(start.plusDays(i).dayOfWeek)) } }
        for (week in 0 until weeks) Row {
            for (i in 0L..6L) {
                val d = start.plusDays(week * 7 + i)
                val here = posts[d].orEmpty()
                val chosen = d == s.day
                val hot = drag.over == d
                Column(Modifier.weight(1f).height(58.dp).padding(1.5.dp).zone(drag, d).clip(RoundedCornerShape(11.dp)).background(if (hot) k.mark2 else if (chosen) k.soft2 else k.paper).clickable { s.day = d }.semantics { contentDescription = "${w.long(d)}, ${plural(here.size, "post")}" }.padding(top = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    val today = d == LocalDate.now()
                    Box(Modifier.size(28.dp, 24.dp).clip(RoundedCornerShape(8.dp)).background(if (today) k.mark else androidx.compose.ui.graphics.Color.Transparent), Alignment.Center) {
                        T("${d.dayOfMonth}", size = 15.sp, weight = if (today || here.isNotEmpty()) FontWeight.SemiBold else null, color = if (today) k.markInk else if (d.month != first.month || d < LocalDate.now()) k.ink2 else k.ink)
                    }
                    Row(Modifier.padding(top = 5.dp), Arrangement.spacedBy(3.dp), Alignment.CenterVertically) {
                        for (p in here.take(if (here.size > 4) 3 else 4)) Box(Modifier.size(7.dp).clip(CircleShape).then(if (p.isDone) Modifier.border(1.5.dp, k.good, CircleShape) else Modifier.background(if (Words.needsYou(p)) k.bad else p.ordered().firstOrNull()?.let { k.dot(it.first) } ?: k.ink2)))
                        if (here.size > 4) T("+${here.size - 3}", size = 10.sp, color = k.ink2)
                    }
                }
            }
        }
    }
    Column(Modifier.padding(16.dp, 10.dp, 16.dp, 6.dp)) {
        val here = posts[s.day].orEmpty()
        Line()
        Row(Modifier.padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) { Bold(w.long(s.day), Modifier.weight(1f), 17.sp); if (here.isNotEmpty()) Btn("Hour by hour", kind = Kind.Quiet) { s.mode = "day" } }
        if (here.isEmpty()) T("Nothing on this day.", Modifier.padding(vertical = 8.dp), color = k.ink2)
        for (p in here) PostLine(desk, p, Modifier.draggable(drag, p))
        if (here.any(Words::movable)) Small("Hold a post to drag it to another day.", Modifier.padding(top = 4.dp))
    }
}

@Composable
private fun Week(desk: Desk, drag: Drag, posts: Map<LocalDate, List<Post>>) {
    val k = colors
    val start = desk.words.weekStart(desk.screen.day)
    Column(Modifier.padding(horizontal = 12.dp)) {
        for (i in 0L..6L) {
            val d = start.plusDays(i)
            val here = posts[d].orEmpty()
            val today = d == LocalDate.now()
            Line()
            Row(Modifier.fillMaxWidth().zone(drag, d).background(if (drag.over == d) k.mark2 else k.paper).padding(vertical = 4.dp)) {
                Column(Modifier.width(58.dp).clip(RoundedCornerShape(12.dp)).background(if (today) k.mark else androidx.compose.ui.graphics.Color.Transparent).clickable { desk.screen.day = d; desk.screen.mode = "day" }.padding(vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Small(desk.words.short(d.dayOfWeek), color = if (today) k.markInk else k.ink2)
                    Bold("${d.dayOfMonth}", size = 20.sp, color = if (today) k.markInk else k.ink)
                }
                Column(Modifier.weight(1f).padding(start = 10.dp)) {
                    if (here.isEmpty()) Box(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClickLabel = "New post") { desk.new(d) }, Alignment.CenterStart) { Small("No posts") }
                    for (p in here) PostLine(desk, p, Modifier.draggable(drag, p), false)
                }
            }
        }
    }
}

/** One day hour by hour, with the number of posts in each hour and on each day of that week. */
@Composable
private fun DayHours(desk: Desk, drag: Drag, posts: Map<LocalDate, List<Post>>) {
    val k = colors
    val s = desk.screen
    val w = desk.words
    val start = w.weekStart(s.day)
    Row(Modifier.padding(horizontal = 8.dp)) {
        for (i in 0L..6L) {
            val d = start.plusDays(i)
            val on = d == s.day
            val n = posts[d]?.size ?: 0
            Column(Modifier.weight(1f).padding(2.dp).zone(drag, d).clip(RoundedCornerShape(11.dp)).background(if (drag.over == d) k.mark2 else if (on) k.go else k.soft).clickable { s.day = d }.padding(vertical = 6.dp).semantics { contentDescription = "${w.long(d)}, ${plural(n, "post")}" }, horizontalAlignment = Alignment.CenterHorizontally) {
                T(w.short(d.dayOfWeek), size = 13.sp, color = if (on) k.goInk else k.ink2, lines = 1)
                Bold("${d.dayOfMonth}", size = 17.sp, color = if (on) k.goInk else k.ink)
                T(if (n == 0) "" else "$n", size = 13.sp, color = if (on) k.goInk else k.ink2)
            }
        }
    }
    val here = posts[s.day].orEmpty()
    T(if (here.isEmpty()) "Nothing on this day. Tap an hour to add a post." else "${plural(here.size, "post")}. ${tally(here)}", Modifier.padding(18.dp, 8.dp), color = k.ink2)
    val now = LocalDateTime.now()
    // The night is folded into one line while it's empty.
    var night by remember(s.day) { mutableStateOf(false) }
    val from = if (night || here.any { local(it.at).hour < 6 } || (s.day == now.toLocalDate() && now.hour < 6)) 0 else 6
    Column(Modifier.padding(horizontal = 12.dp)) {
        if (from > 0) { Line(); Row(Modifier.fillMaxWidth().clickable(onClickLabel = "Show the night") { night = true }.padding(5.dp, 11.dp)) { T("${w.hour(0)} to ${w.hour(6)}", size = 14.sp, color = k.ink2) } }
        for (h in from..23) {
            val mine = here.filter { local(it.at).hour == h }
            val key = LocalDateTime.of(s.day, LocalTime.of(h, 0))
            val current = s.day == now.toLocalDate() && now.hour == h
            Line()
            Row(Modifier.fillMaxWidth().zone(drag, key).background(if (drag.over == key) k.mark2 else k.paper).clickable(onClickLabel = "New post at ${w.hour(h)}") { desk.new(s.day, h) }) {
                Column(Modifier.width(62.dp).padding(vertical = 10.dp)) {
                    Box(Modifier.clip(RoundedCornerShape(7.dp)).background(if (current) k.mark else androidx.compose.ui.graphics.Color.Transparent).padding(horizontal = 5.dp)) { T(w.hour(h), size = 14.sp, weight = if (current || mine.isNotEmpty()) FontWeight.SemiBold else null, color = if (current) k.markInk else if (mine.isEmpty()) k.ink2 else k.ink) }
                    if (mine.size > 1) Small("${mine.size}", Modifier.padding(start = 5.dp))
                }
                Column(Modifier.weight(1f).heightIn(min = 40.dp)) { for (p in mine) PostLine(desk, p, Modifier.draggable(drag, p)) }
            }
        }
    }
}

private fun tally(posts: List<Post>): String {
    val done = posts.count { it.isDone }
    val you = posts.count(Words::needsYou)
    val rest = posts.size - done - you
    return listOfNotNull(if (done > 0) "$done posted" else null, if (rest > 0) "$rest coming up" else null, if (you > 0) "$you ${if (you == 1) "needs" else "need"} you" else null).joinToString()
}
