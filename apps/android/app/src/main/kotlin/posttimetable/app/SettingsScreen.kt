package posttimetable.app

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings as Phone
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import posttimetable.core.Clock
import posttimetable.core.Platform
import posttimetable.core.Rules
import posttimetable.core.Settings
import posttimetable.core.Target

/** What Android lets the app do while it's closed. */
class PhoneState(val notifications: Boolean, val battery: Boolean, val exact: Boolean)
@Composable
fun phoneState(desk: Desk): PhoneState {
    val c = desk.activity
    return remember(desk.host.ticks) {
        val n = c.getSystemService(NotificationManager::class.java)
        PhoneState(n.areNotificationsEnabled() && n.getNotificationChannel(Notices.ALERTS)?.importance != NotificationManager.IMPORTANCE_NONE, c.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(c.packageName), Wake.exact(c))
    }
}
private fun go(c: Context, vararg to: Intent) { for (i in to) try { c.startActivity(i); return } catch (_: ActivityNotFoundException) { } catch (_: SecurityException) { } }
private fun ours(c: Context) = Uri.fromParts("package", c.packageName, null)
fun openNotificationSettings(c: Context) = go(c, Intent(Phone.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Phone.EXTRA_APP_PACKAGE, c.packageName), Intent(Phone.ACTION_APPLICATION_DETAILS_SETTINGS, ours(c)))
private fun openAppInfo(c: Context) = go(c, Intent(Phone.ACTION_APPLICATION_DETAILS_SETTINGS, ours(c)))
@SuppressLint("InlinedApi")
private fun openAlarmSettings(c: Context) = go(c, Intent(Phone.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, ours(c)), Intent(Phone.ACTION_APPLICATION_DETAILS_SETTINGS, ours(c)))

@Composable
fun Section(title: String, content: @Composable () -> Unit) = Card(radius = 20.dp, pad = androidx.compose.foundation.layout.PaddingValues(16.dp, 14.dp)) { Title(title, Modifier.padding(bottom = 8.dp), 20.sp); content() }

@Composable
fun SettingsScreen(desk: Desk) {
    val s = desk.db.settings
    fun set(said: String = "Saved.", f: (Settings) -> Unit) = desk.attempt { desk.engine.changeSettings(f); desk.screen.say(said) }
    Column(Modifier.fillMaxSize()) {
        Head("Settings")
        Column(Modifier.verticalScroll(rememberScrollState()).padding(12.dp, 4.dp, 12.dp, 24.dp), Arrangement.spacedBy(12.dp)) {
            Background(desk)
            Section("Colors") { Themes(s.theme) { id -> desk.engine.changeSettings { it.theme = id } } }
            Section("Who publishes your posts") { Publishers(desk, ::set) }
            Section("If this phone is off or offline when a post is due") {
                Option(s.whenOffline != "ask", "Post it as soon as I'm back online", { set { it.whenOffline = "send" } }) {
                    T("If it's later than this, ask me instead:")
                    Choose(listOf(15 to "15 minutes", 60 to "1 hour", 120 to "2 hours", 360 to "6 hours", 1440 to "1 day", 0 to "never ask, always post"), s.graceMinutes, "How late a post may be", Modifier.padding(top = 6.dp)) { v -> set { it.graceMinutes = v; it.whenOffline = "send" } }
                }
                Gap(8.dp)
                Option(s.whenOffline == "ask", "Ask me first", { set { it.whenOffline = "ask" } }) { T("You get a notification when the phone starts or reconnects. Post it now, or pick a new time.") }
                Small("This is for automatic posts. Reminders always show up. Posts that a platform's own scheduler already has go out on time, even when this phone is off.", Modifier.padding(top = 10.dp))
            }
            Section("Where your photos and videos are kept") {
                Option(!s.keepCopies, "Use my original files", { set("Saved. New files are used where they are.") { it.keepCopies = false } }) { T("Saves space. The app posts each file from where it already is, so don't delete it before the post has gone out. The app tells you if a file disappears.") }
                Gap(8.dp)
                Option(s.keepCopies, "Make a copy in the app", { set("Saved. New files are copied into the app.") { it.keepCopies = true } }) { T("Safer, but takes up space twice. You can delete the original as soon as you've added it.") }
                Small("This applies to files you add from now on. PNG and HEIC photos and photos over 4.8 MB always get a JPG version, because Instagram and X need one. Files that are only online are copied too.", Modifier.padding(top = 10.dp))
            }
            Section("Delete copies after posting") { Deleting(desk, ::set) }
        }
    }
}

@Composable
private fun Option(on: Boolean, title: String, pick: () -> Unit, more: @Composable () -> Unit) = Card(color = if (on) colors.soft else colors.paper, border = if (on) colors.go else colors.line) {
    Pick(on, pick) { Bold(title) }
    Column(Modifier.padding(start = 30.dp)) { more() }
}

/** Android and phone makers stop apps to save battery. Shows what still stands in the way of posting on time. */
@Composable
private fun Background(desk: Desk) {
    val c = desk.activity
    val state = phoneState(desk)
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok -> if (!ok) openNotificationSettings(c) }
    Section("Posting on time") {
        T("You can close the app. Android wakes it when a post is due, and it stays awake until the post is out.")
        Column(Modifier.padding(top = 10.dp), Arrangement.spacedBy(8.dp)) {
            if (!state.notifications) Fix("Notifications are off, so you'd miss reminders and late posts.", "Turn on") { if (Build.VERSION.SDK_INT >= 33) ask.launch(Manifest.permission.POST_NOTIFICATIONS) else openNotificationSettings(c) }
            if (!state.exact) Fix("Android may start this app up to an hour late. Allow alarms so posts go out at the set minute.", "Allow alarms") { openAlarmSettings(c) }
            if (!state.battery) Fix("Battery saving is on for this app. If posts go out late, open Battery there and choose Unrestricted. On Xiaomi, Oppo, Vivo, Realme and OnePlus, also turn on Autostart.", "Open app settings", false) { openAppInfo(c) }
            if (state.notifications && state.exact && state.battery) T("Everything is set up.", color = colors.good, weight = FontWeight.Medium)
            Wrap { Btn("Show a test notification") { if (state.notifications) Notices(c).test() else desk.screen.say("Turn on notifications first.", true) } }
        }
    }
}
@Composable
private fun Fix(text: String, button: String, urgent: Boolean = true, go: () -> Unit) = Card(color = if (urgent) colors.mark2 else colors.soft) { T(text); Btn(button, Modifier.padding(top = 8.dp), if (urgent) Kind.Go else Kind.Plain, onClick = go) }

@Composable
private fun Themes(now: String, pick: (String) -> Unit) = Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
    for (t in themes) {
        val on = t.id == now
        val shape = RoundedCornerShape(14.dp)
        Column(Modifier.weight(1f).clip(shape).background(t.paper).border(if (on) 3.dp else 1.5.dp, if (on) colors.go else colors.edge, shape).clickable(role = Role.RadioButton) { pick(t.id) }.semantics { selected = on }) {
            Row(Modifier.height(62.dp).background(t.ground).padding(9.dp), Arrangement.spacedBy(5.dp)) {
                @Composable fun Swatch(c: Color, w: Float) = Box(Modifier.weight(w).fillMaxHeight().clip(RoundedCornerShape(6.dp)).background(c))
                Swatch(t.rail, 2f); Swatch(t.paper, 3f); Swatch(t.new, 1f)
            }
            T(t.name, Modifier.padding(11.dp, 9.dp), 15.sp, if (on) FontWeight.Bold else FontWeight.Medium, t.ink, 1)
        }
    }
}

@Composable
private fun Publishers(desk: Desk, set: (String, (Settings) -> Unit) -> Unit) {
    val s = desk.db.settings
    T("The app can post at the set time, or use the platform's own scheduler. With the platform's scheduler, posts go out even when this phone is off. You can choose differently for a single post.")
    Column(Modifier.padding(top = 12.dp), Arrangement.spacedBy(8.dp)) {
        for (p in Platform.entries) {
            val on = desk.engine.connected(p)
            val pick = Rules.pickFor(p, Target(), s, on)
            Card(color = colors.soft) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { Code(p); Bold(p.title) }
                Choose(listOf("app" to if (on) "Post Timetable" else "Me, with a reminder", "platform" to scheduler(p)), pick, "Who publishes on ${p.title}", Modifier.padding(top = 8.dp)) { v ->
                    // This also changes posts that are waiting, unless they have their own choice.
                    val n = desk.db.posts.count { post -> !post.draft && post.targets[p.id].let { it != null && it.status == "waiting" && !it.byHand && it.via == null } }
                    val go = { set("Saved.") { it.via += p.id to v } }
                    if (n > 0) desk.screen.ask("This also applies to ${plural(n, "post")} waiting for ${p.title}.${if (v == "platform") " Those close enough go to ${scheduler(p)} now." else ""} Continue?", "Continue", go) else go()
                }
                if (pick == "platform") Small(if (on && p.api) "The app fills in the scheduler for you." else if (p.api) "You fill in the scheduler, and the app gives you the text, file and time. Connect ${p.title} and the app does it for you." else "${p.title} doesn't let apps fill in its scheduler. The app gives you the text, file and time, and you set it there.", Modifier.padding(top = 6.dp))
                val days = Rules.daysFor(p, s, on)
                var text by remember(days) { mutableStateOf("$days") }
                Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    T("Takes posts"); Field(text, "Days ahead for ${p.title}", Modifier.width(78.dp), keyboard = KeyboardOptions(keyboardType = KeyboardType.Number)) { text = it.filter(Char::isDigit).take(3) }; T("days ahead")
                    if (text != "$days") Btn("Save", kind = Kind.Go) { val n = text.toIntOrNull() ?: 0; if (n in 1..730) { set("Saved.") { it.days += p.id to n }; if (on && p.hardDays != null && n > p.hardDays!!) text = "${p.hardDays}" } else desk.screen.say("Enter a number of days from 1 to 730.", true) }
                }
            }
        }
    }
    Rich("*If a post is further ahead than the platform allows*, the app keeps it until it's close enough. Then:", Modifier.padding(top = 14.dp))
    Pick(s.beyond != "app", { set("Saved.") { it.beyond = "platform" } }) { T("Use the platform's scheduler as soon as it accepts the date") }
    Pick(s.beyond == "app", { set("Saved.") { it.beyond = "app" } }) { T("Leave it with Post Timetable until the set time") }
}

private val deleteTimes = listOf(null to "Never, keep them", 0.0 to "Right after posting", 1.0 to "1 hour after posting", 6.0 to "6 hours after posting", 24.0 to "1 day after posting", 72.0 to "3 days after posting", 168.0 to "1 week after posting", 720.0 to "30 days after posting")
private fun after(h: Double) = if (h == 0.0) "right after posting" else if (h % 24 != 0.0) "${plural(h.toInt(), "hour")} after posting" else "${plural((h / 24).toInt(), "day")} after posting"

@Composable
private fun Deleting(desk: Desk, set: (String, (Settings) -> Unit) -> Unit) {
    val db = desk.db
    val now = db.settings.deleteAfterHours
    val preset = deleteTimes.any { it.first == now }
    var custom by remember { mutableStateOf(false) }
    val finished = Rules.mediaDoneAt(db.posts, db.media)
    fun weigh(ids: Collection<String>) = Words.size(ids.sumOf { db.media[it]?.size ?: 0 })
    fun save(hours: Double?) {
        // A short time can apply to posts that went out long ago, so say so before anything is deleted.
        val gone = if (hours == null) emptySet() else finished.filterValues { it + hours * Clock.HOUR <= Clock.now() }.keys
        val go = { custom = false; set(if (hours == null) "Saved. Files are kept." else "Saved. Copies are deleted ${after(hours)}.") { it.deleteAfterHours = hours } }
        if (gone.isNotEmpty()) desk.screen.ask("This also deletes ${plural(gone.size, "file")} (${weigh(gone)}) right now, from posts that already went out. Your original files stay. Continue?", "Delete them", go) else go()
    }
    T("This is only for copies that the app made. It never deletes your original files.", Modifier.padding(bottom = 10.dp))
    Choose(deleteTimes.map { it.first to it.second } + (-1.0 to if (preset) "Choose my own time" else "My own time: ${after(now!!)}"), if (custom || !preset) -1.0 else now, "When to delete copies") { v -> if (v == -1.0) custom = true else save(v) }
    if (custom || !preset) {
        var n by remember { mutableStateOf(if (preset) "2" else if (now!! % 24 == 0.0) "${(now / 24).toInt()}" else "${now.toInt()}") }
        var unit by remember { mutableIntStateOf(if (!preset && now!! % 24 == 0.0) 24 else 1) }
        Row(Modifier.padding(top = 10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Field(n, "Amount", Modifier.width(78.dp), keyboard = KeyboardOptions(keyboardType = KeyboardType.Number)) { n = it.filter(Char::isDigit).take(3) }
            Choose(listOf(1 to "hours", 24 to "days"), unit, "Unit") { unit = it }
            Btn("Save", kind = Kind.Go) { val x = n.toIntOrNull() ?: 0; if (x in 1..365) save(x.toDouble() * unit) else desk.screen.say("Enter a number from 1 to 365.", true) }
        }
    }
    Small("A copy is deleted only after its post has gone out everywhere you picked. Files in drafts and in waiting, late or failed posts are kept. The post itself stays in your history with a small preview.", Modifier.padding(top = 10.dp))
    val kept = db.media.values.filter { it.gone == 0L && it.path == null }.map { it.id }
    Rich("*${weigh(kept)}* used by ${plural(kept.size, "copy", "copies")}${if (finished.isNotEmpty()) ", of which *${weigh(finished.keys)}* belongs to posts that are finished" else ""}.", Modifier.padding(top = 10.dp))
    if (finished.isNotEmpty()) Btn("Delete finished posts' files now", Modifier.padding(top = 10.dp), Kind.Warn) {
        desk.screen.ask("Delete ${plural(finished.size, "file")} (${weigh(finished.keys)}) from posts that already went out? Your original files stay.", "Delete") { desk.attempt { desk.screen.say("Deleted ${plural(desk.engine.store.deleteSpent(0.0), "file")}.") } }
    }
}
