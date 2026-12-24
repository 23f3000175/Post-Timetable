package posttimetable.app

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import posttimetable.core.Account
import posttimetable.core.MetaApi
import posttimetable.core.MetaPage
import posttimetable.core.Platform
import posttimetable.core.SignIn
import posttimetable.core.UserError

private var current: SignIn? = null

private suspend fun browser(desk: Desk, p: Platform, id: String, secret: String) {
    if (id.isEmpty() || (p == Platform.YouTube && secret.isEmpty())) throw UserError("Paste both the client ID and the client secret.")
    current?.close()
    val signIn = SignIn("posttimetable://open")
    current = signIn
    desk.host.signingIn = true
    // Android may stop an app that's behind the browser, so this keeps it running.
    SendService.start(desk.activity)
    try {
        desk.engine.connect(p, signIn.run(p, id, secret, desk::web))
        desk.screen.say("${p.title} is connected. Its waiting posts will now go out by themselves.")
    } catch (e: UserError) { if (current === signIn) throw e } // otherwise replaced by a newer one
    finally { signIn.close(); if (current === signIn) { current = null; desk.host.signingIn = false } }
}

@Composable
fun AccountsScreen(desk: Desk) {
    val a = desk.db.accounts
    val s = desk.screen
    val fb = a[Platform.Facebook.id]
    val ig = a[Platform.Instagram.id]
    fun use(g: MetaPage) { s.pages = null; desk.engine.usePage(g); s.say(if (g.instagramName == null) "Connected ${g.name}. No Instagram account is linked to it." else "Connected ${g.name} and @${g.instagramName}. Waiting posts will now go out by themselves.") }

    Column(Modifier.fillMaxSize()) {
        Head("Accounts")
        Column(Modifier.verticalScroll(rememberScrollState()).padding(12.dp, 4.dp, 12.dp, 24.dp), Arrangement.spacedBy(12.dp)) {
            T("You can use Post Timetable without connecting anything: at the set time it reminds you, and opens the platform's app with your text and files. Connect an account and its posts go out by themselves. Each platform needs a one-time setup on its own developer site, which is easier on a computer.", Modifier.padding(horizontal = 6.dp))

            Service("Facebook and Instagram", Platform.Facebook, Platform.Instagram) {
                if (fb != null || ig != null) {
                    Rich("Facebook Page: *${fb?.label ?: "not connected"}*")
                    Rich("Instagram: *${ig?.label ?: "no professional account is linked to this Page"}*")
                    (fb?.problem ?: ig?.problem)?.let { Card(Modifier.padding(top = 8.dp), colors.bad2) { T(it) } }
                    Btn("Disconnect", Modifier.padding(top = 10.dp), Kind.Warn) { disconnect(desk, "Facebook and Instagram", Platform.Facebook, Platform.Instagram) }
                }
                s.pages?.let { pages -> Bold("Which Page should posts go to?", Modifier.padding(top = 12.dp, bottom = 8.dp)); Wrap { for (g in pages) Btn(if (g.instagramName == null) g.name else "${g.name} and @${g.instagramName}") { desk.attempt { use(g) } } } }
                HowTo(fb?.connectedAt) {
                    Card(color = colors.mark2) { T("Posts go to a Facebook Page, not a personal profile. Instagram must be a professional account (creator or business) that is linked to that Page.") }
                    Steps(
                        "Go to [Meta for Developers](https://developers.facebook.com/apps/) and create an app. Pick the use cases for managing a Page and for managing Instagram content.",
                        "In the app, open App settings, then Basic. Copy the App ID and App secret into the boxes below.",
                        "Open the [Graph API Explorer](https://developers.facebook.com/tools/explorer/) and pick your app. Add these permissions: pages_show_list, pages_read_engagement, pages_manage_posts, instagram_basic, instagram_content_publish, business_management.",
                        "Press Generate Access Token, tick your Page and Instagram account, then paste the token below.",
                        "Switch the app from Development to Live in its dashboard. Meta asks for a link to a privacy policy first. Until the app is Live, only you can see what it posts.")
                    Form(desk, "Connect Facebook and Instagram", "App ID" to false, "App secret" to true, "Access token" to true) { f ->
                        if (f.any { it.isEmpty() }) throw UserError("Fill in all three boxes.")
                        val pages = MetaApi.pagesFor(f[0], f[1], f[2])
                        if (pages.size == 1) use(pages[0]) else s.pages = pages
                    }
                }
            }
            Service("YouTube", Platform.YouTube) {
                Connected(desk, Platform.YouTube, a[Platform.YouTube.id])
                HowTo(a[Platform.YouTube.id]?.connectedAt) {
                    Card(color = colors.mark2) { Rich("Google keeps videos from new API projects private until it has audited the project. The [audit form](https://support.google.com/youtube/contact/yt_api_form) is free, but approval takes time. Until then, YouTube works best as a reminder.") }
                    Steps(
                        "In [Google Cloud](https://console.cloud.google.com/projectcreate), create a project.",
                        "Turn on the [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com) for it.",
                        "Open the [Google Auth Platform](https://console.cloud.google.com/auth/overview) and fill in the app details. Choose External.",
                        "Under Audience, press Publish app. If you leave it in Testing, you must add yourself as a test user and sign in again every 7 days.",
                        "Under Clients, create a client of the type *Desktop app*, also for this phone app. Copy its ID and secret below.",
                        "Google warns that the app isn't verified. It's your own app, so choose Advanced and carry on.")
                    Form(desk, "Sign in with Google", "Client ID" to false, "Client secret" to true) { browser(desk, Platform.YouTube, it[0], it[1]) }
                }
            }
            Service("X", Platform.X) {
                Connected(desk, Platform.X, a[Platform.X.id])
                HowTo(a[Platform.X.id]?.connectedAt) {
                    Card(color = colors.mark2) { T("X charges for automatic posting: about $0.015 a post, or $0.20 if it has a link. You buy credits in advance. Reminders are free.") }
                    Steps(
                        "Sign in to the [X developer console](https://console.x.com/), create an app, and add credits.",
                        "Open the app's user authentication settings. Choose Read and write, and the type Web App.",
                        "Set the callback URL to the address below.",
                        "Copy the OAuth 2.0 client ID and client secret below.")
                    val url = SignIn.callback(Platform.X)
                    Card(Modifier.padding(top = 10.dp), colors.soft) { T(url, size = 15.sp); Btn("Copy address", Modifier.padding(top = 6.dp)) { desk.copy(url); s.say("Address copied.") } }
                    Form(desk, "Sign in with X", "Client ID" to false, "Client secret" to true) { browser(desk, Platform.X, it[0], it[1]) }
                }
                Tick(desk.db.settings.xLong, "I have X Premium, so allow posts over 280 characters", Modifier.padding(top = 10.dp).fillMaxWidth()) { on -> desk.attempt { desk.engine.changeSettings { it.xLong = on } } }
            }
        }
    }
}

private fun disconnect(desk: Desk, name: String, vararg ps: Platform) = desk.screen.ask("Disconnect $name? Its waiting posts turn into reminders.", "Disconnect") { desk.attempt { ps.forEach(desk.engine::disconnect); desk.screen.say("Disconnected. Its posts are reminders now.") } }

@Composable
private fun Service(title: String, vararg ps: Platform, content: @Composable () -> Unit) = Card(radius = 20.dp, pad = androidx.compose.foundation.layout.PaddingValues(16.dp, 14.dp)) {
    Row(Modifier.padding(bottom = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) { for (p in ps) Code(p); Title(title, Modifier.padding(start = 4.dp), 20.sp) }
    content()
}

@Composable
private fun Connected(desk: Desk, p: Platform, a: Account?) {
    if (a == null) return
    Rich("Connected as *${a.label}*")
    a.problem?.let { Card(Modifier.padding(top = 8.dp), colors.bad2) { T(it) } }
    Btn("Disconnect", Modifier.padding(top = 10.dp), Kind.Warn) { disconnect(desk, p.title, p) }
}

/** The steps stay folded away until they're wanted, and fold away again after connecting. */
@Composable
private fun HowTo(connectedAt: Long?, inside: @Composable () -> Unit) {
    val done = connectedAt != null
    var open by remember(connectedAt) { mutableStateOf(false) }
    if (!open) { Btn(if (done) "Connect again" else "Connect", Modifier.padding(top = 10.dp), if (done) Kind.Quiet else Kind.Go) { open = true }; return }
    Column(Modifier.padding(top = 10.dp)) { inside() }
}

@Composable
private fun Steps(vararg steps: String) = Column(Modifier.padding(top = 10.dp), Arrangement.spacedBy(8.dp)) { steps.forEachIndexed { i, s -> Row { T("${i + 1}.", Modifier.width(26.dp), weight = FontWeight.SemiBold); Rich(s, Modifier.weight(1f)) } } }

@Composable
private fun Form(desk: Desk, button: String, vararg fields: Pair<String, Boolean>, go: suspend (List<String>) -> Unit) {
    val values = remember { mutableStateListOf(*Array(fields.size) { "" }) }
    var busy by remember { mutableStateOf(false) }
    Column(Modifier.padding(top = 12.dp), Arrangement.spacedBy(6.dp)) {
        fields.forEachIndexed { i, (label, secret) -> T(label, weight = FontWeight.Medium); Field(values[i], label, Modifier.fillMaxWidth(), secret, keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = if (secret) KeyboardType.Password else KeyboardType.Ascii)) { values[i] = it } }
        // A browser sign-in can be started again, for when the browser was closed.
        Btn(if (busy) "Waiting. Start again" else button, Modifier.padding(top = 6.dp), Kind.Go) { desk.attempt { busy = true; try { go(values.map { it.trim() }) } finally { busy = false } } }
    }
}
