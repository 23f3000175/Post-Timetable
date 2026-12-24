package posttimetable.app

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import java.time.LocalDate
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import posttimetable.core.Engine
import posttimetable.core.MetaPage
import posttimetable.core.Platform
import posttimetable.core.Post
import posttimetable.core.UserError

enum class Tab(val title: String, val icon: ImageVector) { Calendar("Calendar", Icons.calendar), List("List", Icons.list), Accounts("Accounts", Icons.person), Settings("Settings", Icons.sliders) }
class Question(val text: String, val yes: String, val run: () -> Unit)

/** What's open on screen. Survives turning the phone. */
class Screen : ViewModel() {
    var tab by mutableStateOf(Tab.Calendar)
    var mode by mutableStateOf("month")
    var day: LocalDate by mutableStateOf(LocalDate.now())
    var filter by mutableStateOf("coming")
    var picked by mutableStateOf(emptySet<String>())
    var editor by mutableStateOf<Editor?>(null)
    var question by mutableStateOf<Question?>(null)
    var toast by mutableStateOf<Pair<String, Boolean>?>(null)
    var putOff by mutableStateOf(emptySet<String>())
    var pages by mutableStateOf<List<MetaPage>?>(null)

    fun say(text: String, bad: Boolean = false) { toast = text to bad }
    fun ask(text: String, yes: String, run: () -> Unit) { question = Question(text, yes, run) }
}

/** Everything a screen needs to show posts and act on them. */
class Desk(val host: Host, val screen: Screen, val activity: Context) {
    val engine: Engine get() = host.engine
    val db get() = host.db
    val words = Words(activity, engine)

    /** Runs something the user asked for, and says what went wrong if it didn't work. */
    fun attempt(run: suspend () -> Unit) { host.scope.launch(start = CoroutineStart.UNDISPATCHED) { try { run() } catch (e: UserError) { screen.say(e.message, true) } } }

    fun open(id: String) { db.posts.find { it.id == id }?.let { screen.editor = Editor(this, it, false) } }
    fun new(day: LocalDate? = null, hour: Int? = null) { screen.editor = Editor(this, null, false, day, hour) }

    fun web(url: String) = try { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) } catch (_: ActivityNotFoundException) { screen.say("No browser is installed on this phone.", true) }
    fun copy(text: String) = activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Post", text))
    fun textOf(post: Post, p: Platform) = if (p == Platform.YouTube) "${post.targets[p.id]?.title.orEmpty()}\n\n${post.textFor(p)}".trim() else post.textFor(p)

    /** Hands the text and files to the platform's own app. */
    fun share(post: Post, p: Platform) {
        val text = textOf(post, p)
        copy(text)
        val items = post.media.mapNotNull { db.media[it] }.filter { it.gone == 0L }
        val app = when (p) { Platform.YouTube -> "com.google.android.youtube"; Platform.Instagram -> "com.instagram.android"; Platform.X -> "com.twitter.android"; Platform.Facebook -> "com.facebook.katana" }
        val uris = ArrayList(items.map { ShareProvider.uri(activity, it) })
        val i = Intent(if (uris.size > 1) Intent.ACTION_SEND_MULTIPLE else Intent.ACTION_SEND).setPackage(app).putExtra(Intent.EXTRA_TEXT, text).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        i.type = if (items.isEmpty()) "text/plain" else if (items.all { it.isVideo }) "video/*" else if (items.none { it.isVideo }) "image/*" else "*/*"
        if (uris.size > 1) i.putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris) else uris.firstOrNull()?.let { i.putExtra(Intent.EXTRA_STREAM, it) }
        if (uris.isNotEmpty()) i.clipData = ClipData.newRawUri("", uris[0]).also { c -> uris.drop(1).forEach { c.addItem(ClipData.Item(it)) } }
        try { activity.startActivity(i); screen.say("The text is copied, so you can paste it there.") }
        catch (_: ActivityNotFoundException) {
            web(when (p) { Platform.X -> "https://x.com/intent/post?text=" + Uri.encode(text); Platform.YouTube -> "https://studio.youtube.com/"; Platform.Instagram -> "https://www.instagram.com/"; Platform.Facebook -> "https://www.facebook.com/" })
            screen.say("The ${p.title} app isn't installed, so its website opens. The text is copied.")
        }
    }
}

class MainActivity : ComponentActivity() {
    private val screen by viewModels<Screen>()

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val desk = Desk(host, screen, this)
        // Android closed the app in the background: bring back what was being written.
        if (screen.editor == null) savedInstanceState?.getString("editor")?.let { screen.editor = Editor.restore(desk, it) }
        if (savedInstanceState == null) arrived(intent)
        setContent { Look(desk.db.settings.theme) { App(desk) } }
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                host.visible = true
                try {
                    host.wake()
                    var n = 0
                    while (true) { delay(5000); host.engine.tick(); if (++n % 12 == 0) host.engine.housekeeping() }
                } finally { host.visible = false }
            }
        }
    }

    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); arrived(intent) }
    private fun arrived(i: Intent) { if (i.getBooleanExtra("needs", false)) { screen.tab = Tab.List; screen.putOff = emptySet() } else if (i.data?.scheme == "posttimetable") screen.tab = Tab.Accounts }
    override fun onSaveInstanceState(outState: Bundle) { super.onSaveInstanceState(outState); screen.editor?.takeIf { it.changed }?.let { outState.putString("editor", it.save()) } }
}

@Composable
fun App(desk: Desk) {
    val k = colors
    val s = desk.screen
    val needs = desk.db.posts.count(Words::needsYou)
    Box(Modifier.fillMaxSize().background(k.ground), Alignment.TopCenter) {
        Column(Modifier.fillMaxSize().widthIn(max = 900.dp).statusBarsPadding()) {
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.TopCenter) {
                when (s.tab) { Tab.Calendar -> CalendarScreen(desk); Tab.List -> ListScreen(desk); Tab.Accounts -> AccountsScreen(desk); Tab.Settings -> SettingsScreen(desk) }
                if (s.tab == Tab.Calendar || (s.tab == Tab.List && s.picked.isEmpty()))
                    Row(Modifier.align(Alignment.BottomEnd).padding(16.dp).clip(RoundedCornerShape(18.dp)).background(k.new).clickable(role = Role.Button) { desk.new(if (s.tab == Tab.Calendar) s.day else null) }.padding(16.dp, 13.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                        Icon(Icons.plus, null, Modifier.size(22.dp), k.markInk); Bold("New post", color = k.markInk)
                    }
            }
            Row(Modifier.fillMaxWidth().background(k.paper).navigationBarsPadding().padding(6.dp, 6.dp)) {
                for (t in Tab.entries) {
                    val on = t == s.tab
                    Column(Modifier.weight(1f).clip(RoundedCornerShape(14.dp)).background(if (on) k.soft2 else k.paper).clickable(role = Role.Tab) { s.tab = t; s.picked = emptySet() }.padding(vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        BadgedBox({ if (t == Tab.List && needs > 0) Badge(containerColor = k.bad, contentColor = k.paper) { T("$needs", size = 11.sp, color = k.paper) } }) { Icon(t.icon, null, Modifier.size(24.dp), if (on) k.ink else k.ink2) }
                        T(t.title, Modifier.padding(top = 2.dp), 13.sp, if (on) androidx.compose.ui.text.font.FontWeight.SemiBold else null, if (on) k.ink else k.ink2, 1)
                    }
                }
            }
        }
        LateQuestion(desk)
        s.editor?.let { EditorScreen(desk, it) }
        s.question?.let { q ->
            AlertDialog({ s.question = null }, { Btn(q.yes, kind = Kind.Go) { s.question = null; q.run() } }, dismissButton = { Btn("Cancel", kind = Kind.Quiet) { s.question = null } }, text = { T(q.text, color = k.ink) }, containerColor = k.paper)
        }
        s.toast?.let { t ->
            LaunchedEffect(t) { delay(if (t.second) 6000 else 3500); if (s.toast === t) s.toast = null }
            Box(Modifier.align(Alignment.BottomCenter).imePadding().navigationBarsPadding().padding(16.dp, 0.dp, 16.dp, 84.dp).widthIn(max = 520.dp).clip(RoundedCornerShape(14.dp)).background(if (t.second) k.bad else k.ink).clickable { s.toast = null }.padding(18.dp, 13.dp).semantics { liveRegion = LiveRegionMode.Polite }) { T(t.first, color = k.paper) }
        }
    }
    BackHandler(s.editor == null && (s.picked.isNotEmpty() || s.tab != Tab.Calendar)) { if (s.picked.isNotEmpty()) s.picked = emptySet() else s.tab = Tab.Calendar }
}

/** Heading of a screen, with buttons at the right. */
@Composable
fun Head(title: String, buttons: @Composable () -> Unit = {}) =
    Row(Modifier.fillMaxWidth().padding(start = 18.dp, end = 10.dp, top = 6.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) { Title(title, Modifier.weight(1f)); buttons() }
