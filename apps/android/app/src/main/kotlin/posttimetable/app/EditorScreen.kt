package posttimetable.app

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit
import kotlin.math.roundToInt
import posttimetable.core.Clock
import posttimetable.core.Platform
import posttimetable.core.Reach
import posttimetable.core.Rules
import posttimetable.core.Way

@Composable
private fun Part(title: String, content: @Composable () -> Unit) = Card(radius = 18.dp) { Bold(title, Modifier.padding(bottom = 8.dp), 17.sp); content() }

@Composable
fun EditorScreen(desk: Desk, e: Editor) {
    val k = colors
    val post = e.saved
    // Deleted or finished somewhere else.
    LaunchedEffect(e.id != null && post == null) { if (e.id != null && post == null) desk.screen.editor = null }
    BackHandler { e.leave() }
    val done = post?.isDone == true
    val scroll = rememberScrollState()
    LaunchedEffect(e.error) { if (e.error != null) scroll.animateScrollTo(scroll.maxValue) }
    Box(Modifier.fillMaxSize().background(k.ground).clickable(null, null) {}, Alignment.TopCenter) {
        Column(Modifier.fillMaxSize().widthIn(max = 720.dp).statusBarsPadding().imePadding()) {
            Row(Modifier.padding(start = 4.dp, end = 12.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconBtn(Icons.close, "Close") { e.leave() }
                Title(if (e.id == null) "New post" else if (e.draft) "Draft" else "Edit post", Modifier.weight(1f), 22.sp)
                if (e.id != null) { Btn("Duplicate", kind = Kind.Quiet, enabled = !e.busy) { e.duplicate() }; Btn("Delete", kind = Kind.Warn, enabled = !e.busy) { e.delete() } }
            }
            Column(Modifier.weight(1f).verticalScroll(scroll).padding(12.dp, 8.dp), Arrangement.spacedBy(12.dp)) {
                if (post != null && !post.draft && post.targets.values.any { it.status != "waiting" || it.error != null }) Part("How it's going") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        for ((p, t) in post.ordered()) Column {
                            Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) { Code(p); Small(desk.words.status(post, p, t), Modifier.weight(1f), if (t.status == "failed" || t.status == "missed") k.bad else if (t.isPosted) k.good else k.ink2) }
                            Wrap(Modifier.padding(top = 6.dp)) { Actions(desk, post, p, t) }
                        }
                    }
                }
                Part("Post to") { Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { for (p in Platform.entries) Place(desk, e, p) } }
                Part("Photos and video") { Shots(desk, e, done) }
                Part("Text") { Words(desk, e) }
                if (Platform.YouTube in e.targets && !e.postedOn(Platform.YouTube)) Part("YouTube details") { YouTubePart(e) }
                Part("When") { Times(desk, e) }
                Problems(desk, e)
            }
            Column(Modifier.fillMaxWidth().background(k.paper).navigationBarsPadding().padding(14.dp, 10.dp)) {
                e.error?.let { T(it, Modifier.padding(bottom = 8.dp), weight = FontWeight.Medium, color = k.bad) }
                if (done) Small("This post has gone out. Duplicate it to post it again.") else Wrap {
                    Btn(if (post?.draft == false) "Save changes" else "Schedule post", kind = Kind.Go, enabled = !e.busy) { e.save(false) }
                    if (post == null || post.draft) Btn("Save draft", enabled = !e.busy) { e.save(true) } else Btn("Post now", enabled = !e.busy) { e.postNow() }
                }
            }
        }
    }
}

/** One platform, and who publishes this post there. */
@Composable
private fun Place(desk: Desk, e: Editor, p: Platform) {
    val k = colors
    val on = p in e.targets
    val posted = e.postedOn(p)
    Card(color = if (on) k.soft else k.paper, border = if (on) k.go else k.line, pad = androidx.compose.foundation.layout.PaddingValues(12.dp, 6.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Tick(on, p.title, Modifier.weight(1f), !posted) { if (it) e.targets[p] = posttimetable.core.Target() else { e.targets.remove(p); if (e.tab == p) e.tab = null }; e.error = null }
            Code(p)
        }
        if (posted) { Small("Already posted", Modifier.padding(bottom = 6.dp)); return@Card }
        val t = e.targets[p] ?: return@Card
        val linked = desk.engine.connected(p)
        val s = desk.db.settings
        val live = e.saved?.takeIf { !it.draft }?.targets?.get(p.id)
        if (live?.status == "handed") Small(if (live.manual) "You scheduled it on ${p.title}" else "${scheduler(p)} has it", Modifier.padding(bottom = 6.dp))
        else {
            val pick = Rules.pickFor(p, t, s, linked)
            val now = if (t.byHand) "hand" else if (pick == "platform") "platform" else if (linked) "app" else "hand"
            val options = buildList {
                if (linked) add("app" to "Post Timetable posts it")
                if (!(p == Platform.YouTube && linked && t.visibility != "public")) add("platform" to if (linked && p.api) scheduler(p) else "${scheduler(p)}, set by me")
                add("hand" to "Remind me to post")
            }
            Choose(options, now, "Who posts it on ${p.title}", Modifier.padding(bottom = 8.dp), 15.sp) { v ->
                // Keep following Settings unless this post really differs from them.
                e.change(p) { old ->
                    val base = old.copy(byHand = false, via = null)
                    if (v != "hand" || !linked) { val want = if (v == "platform") "platform" else "app"; if (Rules.pickFor(p, base, s, linked) != want) base.copy(via = want) else base } else base.copy(byHand = true)
                }
            }
        }
        // The platform's scheduler can't reach that far: say so and let the user decide.
        val at = e.time.ms()
        if (!t.byHand && Rules.pickFor(p, t, s, linked) == "platform" && desk.engine.reachOf(p, at) == Reach.Beyond) {
            val from = desk.words.day(desk.engine.opensAt(p, at))
            val beyond = t.beyondPick ?: s.beyond
            val back = if (live?.status != "handed") "" else if (live.manual) " You'll need to delete the one you scheduled there." else " It is taken back from ${p.title} for now."
            Card(Modifier.padding(bottom = 8.dp), k.mark2) {
                Rich("*${p.title} takes posts up to ${Rules.daysFor(p, s, linked)} days ahead.* This one is ${((at - Clock.now()) / Clock.DAY.toDouble()).roundToInt()} days away, so the app keeps it until then.$back", size = 15.sp)
                Pick(beyond != "app", { e.change(p) { it.copy(beyondPick = "platform") } }) { T(if (linked && p.api) "On $from, hand it to ${scheduler(p)}" else "On $from, ask me to schedule it on ${p.title}", size = 15.sp) }
                Pick(beyond == "app", { e.change(p) { it.copy(beyondPick = "app") } }) { T(if (linked) "Keep it here, and Post Timetable posts it at the set time" else "Keep it here, and remind me at the set time", size = 15.sp) }
            }
        }
    }
}

@Composable
private fun Shots(desk: Desk, e: Editor, done: Boolean) {
    val k = colors
    val gallery = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(10)) { e.add(it) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { e.add(it) }
    if (e.media.isNotEmpty() || e.adding.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()).padding(bottom = 10.dp), Arrangement.spacedBy(10.dp)) {
        e.media.forEachIndexed { i, id ->
            val m = desk.db.media[id] ?: return@forEachIndexed
            Column(Modifier.width(104.dp)) {
                if (m.thumb) Picture(desk.engine.store.thumbOf(id), 104.dp, 12.dp, m.name) else Box(Modifier.size(104.dp).clip(RoundedCornerShape(12.dp)).background(k.soft).padding(6.dp), Alignment.Center) { Small(m.name, lines = 4) }
                val state = if (m.gone > 0) "Deleted after posting" else if (m.missing) "File not found" else if (m.path != null) "Your original" else ""
                if (state.isNotEmpty()) Small(state, color = if (m.missing) k.bad else k.ink2)
                if (!done) Row { Btn("Remove", kind = Kind.Quiet) { e.media.removeAt(i); e.error = null } }
                if (!done && i > 0) Btn("Move first", kind = Kind.Quiet) { e.media.removeAt(i); e.media.add(0, id) }
            }
        }
        for ((_, d) in e.adding) Column(Modifier.width(104.dp)) {
            Box(Modifier.size(104.dp).clip(RoundedCornerShape(12.dp)).background(k.soft), Alignment.Center) { Small("Adding") }
            if (d > 0) LinearProgressIndicator({ d }, Modifier.fillMaxWidth().padding(top = 6.dp)) else LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 6.dp))
        }
    }
    if (!done) Wrap {
        Btn("Add from gallery") { gallery.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
        Btn("Add from files") { files.launch(arrayOf("image/*", "video/*")) }
    }
}

@Composable
private fun Words(desk: Desk, e: Editor) {
    val k = colors
    val open = Platform.entries.filter { it in e.targets && !e.postedOn(it) }
    val tab = e.tab?.takeIf { it in open }
    Row(Modifier.horizontalScroll(rememberScrollState()).padding(bottom = 8.dp), Arrangement.spacedBy(4.dp)) {
        for (p in listOf<Platform?>(null) + open) {
            val on = p == tab
            Box(Modifier.clip(RoundedCornerShape(10.dp)).background(if (on) k.soft2 else k.paper).clickable(role = Role.Tab) { e.tab = p }.padding(12.dp, 9.dp)) { T((p?.title ?: "Everywhere") + if (p != null && e.targets[p]?.text != null) " *" else "", weight = if (on) FontWeight.SemiBold else null, color = if (on) k.ink else k.ink2) }
        }
    }
    val value = tab?.let { e.targets[it]?.text } ?: e.caption
    Field(value, if (tab == null) "Text" else "Text for ${tab.title}", Modifier.fillMaxWidth(), lines = 5, keyboard = KeyboardOptions(KeyboardCapitalization.Sentences)) { v -> if (tab == null) { e.caption = v; e.error = null } else e.change(tab) { it.copy(text = v) } }
    val post = e.asPost()
    Wrap(Modifier.padding(top = 6.dp), 14.dp) {
        for (p in open) {
            val n = Rules.lengthOf(p, post.textFor(p))
            val limit = Rules.limitOf(p, desk.db.settings)
            T("${p.code} %,d / %,d".format(n, limit), size = 14.5.sp, weight = if (n > limit) FontWeight.SemiBold else null, color = if (n > limit) k.bad else k.ink2)
        }
    }
    if (tab != null) { if (e.targets[tab]?.text != null) Btn("Use the shared text", Modifier.padding(top = 6.dp)) { e.change(tab) { it.copy(text = null) } } else Small("Typing here changes ${tab.title} only.", Modifier.padding(top = 4.dp)) }
}

@Composable
private fun YouTubePart(e: Editor) {
    val p = Platform.YouTube
    val t = e.targets[p] ?: return
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        T("Title", weight = FontWeight.Medium); Field(t.title.orEmpty(), "YouTube title", Modifier.fillMaxWidth(), keyboard = KeyboardOptions(KeyboardCapitalization.Sentences)) { v -> e.change(p) { it.copy(title = v) } }
        T("Tags, separated by commas", weight = FontWeight.Medium); Field(t.tags.orEmpty(), "YouTube tags", Modifier.fillMaxWidth()) { v -> e.change(p) { it.copy(tags = v) } }
        T("Who can see it", weight = FontWeight.Medium); Choose(listOf("public" to "Everyone", "unlisted" to "Anyone with the link", "private" to "Only me"), t.visibility, "Who can see it") { v -> e.change(p) { it.copy(privacy = v) } }
        T("Category", weight = FontWeight.Medium); Choose(categories, t.category ?: "22", "Category") { v -> e.change(p) { it.copy(category = v) } }
        Tick(t.kids, "This video is made for kids") { v -> e.change(p) { it.copy(kids = v) } }
    }
}
private val categories = listOf("22" to "People and blogs", "1" to "Film and animation", "20" to "Gaming", "24" to "Entertainment", "23" to "Comedy", "27" to "Education", "28" to "Science and technology", "26" to "How-to and style", "10" to "Music", "17" to "Sports", "19" to "Travel", "25" to "News")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Times(desk: Desk, e: Editor) {
    var picking by remember { mutableStateOf("") }
    fun set(t: LocalDateTime) { e.time = t.truncatedTo(ChronoUnit.MINUTES); e.error = null }
    Wrap { Btn(desk.words.day(e.time.toLocalDate()) + if (e.time.year != LocalDate.now().year) " ${e.time.year}" else "") { picking = "date" }; Btn(desk.words.time(e.time.toLocalTime())) { picking = "time" } }
    Wrap(Modifier.padding(top = 8.dp)) {
        val from = maxOf(e.time, LocalDateTime.now())
        Btn("1 hour later", kind = Kind.Quiet) { set(from.plusHours(1)) }; Btn("1 day later", kind = Kind.Quiet) { set(from.plusDays(1)) }; Btn("1 week later", kind = Kind.Quiet) { set(from.plusWeeks(1)) }
    }
    if (e.time.ms() < Clock.now() - 60_000 && e.saved?.isDone != true) Small("That time has already passed.", Modifier.padding(top = 4.dp), colors.bad)
    if (picking == "date") {
        val today = remember { LocalDate.now() }
        val state = rememberDatePickerState(e.time.toLocalDate().atStartOfDay().toInstant(ZoneOffset.UTC).toEpochMilli(), yearRange = today.year..today.year + 2, selectableDates = object : SelectableDates { override fun isSelectableDate(utcTimeMillis: Long) = !Instant.ofEpochMilli(utcTimeMillis).atZone(ZoneOffset.UTC).toLocalDate().isBefore(today) })
        DatePickerDialog({ picking = "" }, { Btn("OK", kind = Kind.Go) { state.selectedDateMillis?.let { set(LocalDateTime.of(Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate(), e.time.toLocalTime())) }; picking = "" } }, dismissButton = { Btn("Cancel", kind = Kind.Quiet) { picking = "" } }, colors = DatePickerDefaults.colors(containerColor = colors.paper)) { DatePicker(state, colors = DatePickerDefaults.colors(containerColor = colors.paper)) }
    }
    if (picking == "time") {
        val state = rememberTimePickerState(e.time.hour, e.time.minute, desk.words.is24)
        AlertDialog({ picking = "" }, { Btn("OK", kind = Kind.Go) { set(LocalDateTime.of(e.time.toLocalDate(), LocalTime.of(state.hour, state.minute))); picking = "" } }, dismissButton = { Btn("Cancel", kind = Kind.Quiet) { picking = "" } }, text = { TimePicker(state) }, containerColor = colors.paper)
    }
}

/** What the platforms would refuse. Held back until something has been entered. */
@Composable
private fun Problems(desk: Desk, e: Editor) {
    if (!e.tried && e.caption.isEmpty() && e.media.isEmpty() && e.id == null) return
    for ((p, f) in e.check()) {
        for (x in f.errors) Card(color = colors.bad2) { T(if (Platform.entries.any { x.startsWith(it.title + " ") }) x else "${p.title}: $x") }
        if (desk.engine.wayOf(p, e.targets.getValue(p)) == Way.App) for (x in f.notes) Card(color = colors.mark2) { T(x) }
    }
}
