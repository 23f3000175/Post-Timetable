package posttimetable.app

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.temporal.ChronoUnit
import posttimetable.core.Alerts

@Composable
fun ListScreen(desk: Desk) {
    val k = colors
    val s = desk.screen
    val w = desk.words
    val all = desk.db.posts.filter { !it.draft }
    val todo = all.sortedBy { it.at }.flatMap { p -> p.ordered().filter { it.second.status in setOf("remind", "failed", "missed", "toset") }.map { p to it } }
    val lost = desk.db.posts.filter { p -> p.media.any { desk.db.media[it]?.missing == true } && (p.draft || Alerts.isLost(p, desk.db)) }
    val held = all.filter { p -> p.targets.values.any { it.status == "waiting" && it.held } }
    val drafts = desk.db.posts.filter { it.draft }
    val shown = when (s.filter) { "problems" -> all.filter(Words::isAlert).sortedBy { it.at }; "posted" -> all.filter { it.isDone }.sortedByDescending { it.at }; else -> all.filter { !it.isDone && !Words.isAlert(it) }.sortedBy { it.at } }
    val picked = s.picked.intersect(shown.filter(Words::movable).mapTo(mutableSetOf()) { it.id })

    Column(Modifier.fillMaxSize()) {
        Head("Your posts") { if (picked.isEmpty() && shown.any(Words::movable)) Btn("Select all", kind = Kind.Quiet) { s.picked = shown.filter(Words::movable).mapTo(mutableSetOf()) { it.id } } }
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(12.dp, 4.dp, 12.dp, 100.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (picked.isEmpty()) {
                if (todo.isNotEmpty()) { item { Bold("Needs you", Modifier.padding(start = 6.dp), 18.sp) }; items(todo, { it.first.id + it.second.first.id }) { (p, t) -> NeedCard(desk, p, t.first, t.second) } }
                if (lost.isNotEmpty()) { item { Bold("File not found", Modifier.padding(start = 6.dp, top = 6.dp), 18.sp) }; items(lost, { "lost" + it.id }) { FilesLost(desk, it) } }
                if (held.isNotEmpty()) item { Card { Bold("Waiting for the internet", size = 18.sp); for (p in held) PostLine(desk, p) } }
                if (drafts.isNotEmpty()) item { Card { Bold("Drafts", size = 18.sp); for (p in drafts) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { T(w.title(p, desk.db), Modifier.weight(1f).padding(vertical = 8.dp), lines = 1); Btn("Open", kind = Kind.Quiet) { desk.open(p.id) } } } }
            }
            item {
                Card(radius = 20.dp) {
                    Wrap(Modifier.padding(bottom = 6.dp)) { for ((id, name) in listOf("coming" to "Coming up", "problems" to "Not sent", "posted" to "Posted")) Btn(name, kind = if (s.filter == id) Kind.Go else Kind.Plain) { s.filter = id; s.picked = emptySet() } }
                    if (shown.isEmpty()) T(when (s.filter) { "problems" -> "Everything went out as planned."; "posted" -> "Posts show up here once they have gone out."; else -> "Nothing is scheduled. Write a post, pick a time, and it shows up here." }, Modifier.padding(vertical = 14.dp), color = k.ink2)
                    for ((day, posts) in shown.groupBy { local(it.at).toLocalDate() }) {
                        Bold(w.long(day), Modifier.padding(top = 12.dp, bottom = 2.dp), 17.sp)
                        for (p in posts) {
                            Line()
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                PostLine(desk, p, Modifier.weight(1f))
                                if (Words.movable(p)) Checkbox(p.id in picked, { on -> s.picked = if (on) s.picked + p.id else s.picked - p.id }, Modifier.semantics { contentDescription = "Select ${w.title(p, desk.db)}" })
                            }
                        }
                    }
                }
            }
        }
        if (picked.isNotEmpty()) Mover(desk, picked)
    }
}

/** Moves the selected posts together. */
@Composable
private fun Mover(desk: Desk, picked: Set<String>) {
    var amount by remember { mutableStateOf("1") }
    var way by remember { mutableIntStateOf(1) }
    var unit by remember { mutableStateOf(ChronoUnit.DAYS) }
    val s = desk.screen
    Column(Modifier.fillMaxWidth().background(colors.soft2).padding(14.dp, 10.dp), Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) { Bold("Move ${plural(picked.size, "post")}", Modifier.weight(1f)); Btn("Clear", kind = Kind.Quiet) { s.picked = emptySet() } }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Field(amount, "Amount", Modifier.width(76.dp), keyboard = KeyboardOptions(keyboardType = KeyboardType.Number)) { amount = it.filter(Char::isDigit).take(3) }
            Choose(listOf(ChronoUnit.HOURS to "hours", ChronoUnit.DAYS to "days", ChronoUnit.WEEKS to "weeks"), unit, "Unit") { unit = it }
            Choose(listOf(1 to "later", -1 to "earlier"), way, "Direction") { way = it }
            Box(Modifier.weight(1f), Alignment.CenterEnd) {
                Btn("Move", kind = Kind.Go) {
                    val n = amount.toLongOrNull() ?: 0
                    if (n < 1) s.say("Enter a number from 1 to 999.", true)
                    // Days and weeks keep the time on the clock, also when the clocks change.
                    else desk.attempt { desk.engine.reschedule(desk.db.posts.filter { it.id in picked }.map { it.id to local(it.at).plus(n * way, unit).ms() }); s.say("Moved ${plural(picked.size, "post")}."); s.picked = emptySet() }
                }
            }
        }
    }
}
