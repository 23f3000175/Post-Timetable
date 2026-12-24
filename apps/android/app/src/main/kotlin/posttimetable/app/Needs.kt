package posttimetable.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import posttimetable.core.Clock
import posttimetable.core.Platform
import posttimetable.core.Post
import posttimetable.core.Reach
import posttimetable.core.Target
import posttimetable.core.Way

/** What the user can do about one platform of a post. */
@Composable
fun Actions(desk: Desk, post: Post, p: Platform, t: Target) {
    val e = desk.engine
    fun noted(run: () -> Unit) = desk.attempt { run(); desk.screen.say("Noted.") }
    when (t.status) {
        "toset" -> {
            val gone = t.moved && e.reachOf(p, post.at) == Reach.Beyond
            Btn("Open ${p.site}") { if (!gone) desk.copy(desk.textOf(post, p)); desk.web(if (p == Platform.X && t.moved) "https://x.com/compose/post/unsent/scheduled" else p.url); if (!gone) desk.screen.say("The text is copied, so you can paste it there.") }
            Btn(if (gone) "I've deleted it" else if (t.moved) "I've changed it" else "I've scheduled it", kind = Kind.Go) { noted { e.markPlaced(post.id, p) } }
        }
        "handed" -> if (t.manual) Btn("I haven't scheduled it") { desk.attempt { e.markNotPlaced(post.id, p) } }
        "remind" -> {
            Btn("Open in ${p.title}") { desk.share(post, p) }
            Btn("I've posted it", kind = Kind.Go) { desk.attempt { e.markPosted(post.id, p) } }
        }
        "failed", "missed" -> {
            val auto = e.wayOf(p, t).let { it == Way.App || it == Way.HandOver }
            Btn(if (!t.remoteId.isNullOrEmpty()) "Check again" else if (!auto) "Post by hand" else if (t.status == "missed") "Post now" else "Try again", kind = Kind.Go) { desk.attempt { e.tryAgain(post.id, p) } }
            Btn("Mark as posted") { desk.attempt { e.markPosted(post.id, p) } }
        }
        "posted" -> t.url?.let { url -> Btn("View") { desk.web(url) } }
    }
}

@Composable
private fun note(desk: Desk, post: Post, p: Platform, t: Target): String? {
    val at = desk.words.stamp(post.at)
    return when (t.status) {
        "toset" -> if (t.moved && desk.engine.reachOf(p, post.at) == Reach.Beyond) "You already scheduled this there. Delete it there: the new time, *$at*, is too far ahead for ${p.title}. The app keeps it for now."
            else if (t.moved) "You already scheduled this there. The new time is *$at*." else "Pick *$at* in ${p.title}'s own scheduler."
        "remind" -> if (t.moved) "Check ${p.title} first. You had scheduled an earlier version there." else null
        "missed" -> "It was due $at, when this phone was off or offline."
        else -> t.error
    }
}

/** One card for each thing that waits for the user. */
@Composable
fun NeedCard(desk: Desk, post: Post, p: Platform, t: Target) {
    val bad = t.status == "failed" || t.status == "missed"
    Card(border = if (bad) colors.bad else null) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Code(p)
            Bold(when (t.status) {
                "toset" -> if (t.moved) "Change it on ${p.title}" else "Schedule it on ${p.title}"
                "remind" -> "Post this now"
                "missed" -> "Late. Post it now?"
                else -> if (post.at > Clock.now()) "Not with ${scheduler(p)} yet" else "Didn't go out"
            })
        }
        T(desk.words.title(post, desk.db), Modifier.padding(top = 4.dp), color = colors.ink2, lines = 2)
        note(desk, post, p, t)?.let { Rich(it, Modifier.padding(top = 4.dp)) }
        Wrap(Modifier.padding(top = 10.dp)) { Actions(desk, post, p, t); Btn("Reschedule") { desk.open(post.id) } }
    }
}

@Composable
fun FilesLost(desk: Desk, post: Post) {
    val name = post.media.firstNotNullOfOrNull { desk.db.media[it]?.takeIf { m -> m.missing } }?.name.orEmpty()
    Card(border = colors.bad) {
        Bold(desk.words.title(post, desk.db), lines = 1)
        T("\"$name\" isn't on this phone any more. Put it back, or open the post and add it again.", Modifier.padding(top = 4.dp))
        Btn("Open post", Modifier.padding(top = 10.dp), Kind.Go) { desk.open(post.id) }
    }
}

/** Asks what to do with posts whose time passed while the phone was off or offline. */
@Composable
fun LateQuestion(desk: Desk) {
    val s = desk.screen
    val late = desk.db.posts.filter { p -> !p.draft && p.targets.values.any { it.status == "missed" } }.sortedBy { it.at }
    if (s.editor != null || late.all { it.id in s.putOff }) return
    val one = late.size == 1
    val offline = desk.host.offline
    fun send(ids: List<String>) = desk.attempt { desk.engine.postLate(ids); s.say(if (offline) "It goes out as soon as you're back online." else "Sending it now.") }
    fun later() { s.putOff += late.map { it.id } }
    AlertDialog(::later, {
        if (one) Btn("Post now", kind = Kind.Go) { send(late.map { it.id }) } else Btn("Post all now", kind = Kind.Go) { send(late.map { it.id }) }
    }, dismissButton = { Btn("Decide later", onClick = ::later) }, containerColor = colors.paper,
        title = { Title(if (one) "This post is late" else "${late.size} posts are late", size = 22.sp) },
        text = {
            Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                T("This phone was off or offline when ${if (one) "it was" else "they were"} due.${if (offline) " You're still offline, so anything you post now goes out once the internet is back." else ""}", color = colors.ink)
                for (p in late) Card(color = colors.soft) {
                    Bold(desk.words.title(p, desk.db), color = colors.ink, lines = 2)
                    Row(Modifier.padding(top = 2.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) { Small("Due ${desk.words.stamp(p.at)}"); for ((k, t) in p.ordered()) if (t.status == "missed") Code(k) }
                    Wrap(Modifier.padding(top = 8.dp)) { if (!one) Btn("Post now") { send(listOf(p.id)) }; Btn("Reschedule") { s.putOff += p.id; desk.open(p.id) } }
                }
            }
        })
}

/** One post as a line: time, platforms, title and how it's doing. */
@Composable
fun PostLine(desk: Desk, post: Post, modifier: Modifier = Modifier, showState: Boolean = true) {
    val k = colors
    Row(modifier.fillMaxWidth().clickable(role = Role.Button) { desk.open(post.id) }.padding(vertical = 9.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        post.media.firstOrNull()?.let { desk.db.media[it] }?.takeIf { it.thumb }?.let { Picture(desk.engine.store.thumbOf(it.id), 46.dp, 9.dp, it.name) }
        Column(Modifier.weight(1f)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { Bold(desk.words.time(post.at), size = 15.sp); Codes(post.ordered()) }
            T(desk.words.title(post, desk.db), lines = 1)
            if (showState) Small(desk.words.summary(post), color = if (Words.isAlert(post)) k.bad else if (post.isDone) k.good else k.ink2, lines = 2)
        }
    }
}
