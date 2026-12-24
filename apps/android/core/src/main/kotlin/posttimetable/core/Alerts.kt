package posttimetable.core

enum class AlertKind { Missed, ToSet, Lost, Remind, Failed }
class Alert(val kind: AlertKind, val title: String, val body: String, val action: String?, val postIds: List<String>)

interface AlertView {
    fun show(alert: Alert)
    fun close(kind: AlertKind)
}

/** Decides when to alert. Each kind alerts once for every new set of posts, and closes when nothing is left. */
class Alerts(private val engine: Engine, private val view: AlertView, private var known: Map<AlertKind, Set<String>> = emptyMap(), private val remember: (Map<AlertKind, Set<String>>) -> Unit = {}) {
    private fun counts(p: Post, kind: AlertKind) = when (kind) {
        AlertKind.Lost -> isLost(p, engine.db)
        AlertKind.Missed -> p.targets.values.any { it.status == "missed" }
        AlertKind.ToSet -> p.targets.values.any { it.status == "toset" && !it.quiet }
        AlertKind.Remind -> p.targets.values.any { it.status == "remind" }
        AlertKind.Failed -> p.targets.values.any { it.status == "failed" }
    }

    fun update() {
        val before = known
        known = AlertKind.entries.associateWith { kind -> engine.db.posts.filter { !it.draft && counts(it, kind) }.mapTo(LinkedHashSet()) { it.id } }
        if (known != before) remember(known)
        for ((kind, ids) in known) {
            val old = before[kind].orEmpty()
            if (old.isNotEmpty() && ids.isEmpty()) view.close(kind)
            if (ids.any { it !in old }) view.show(make(kind, engine.db.posts.filter { it.id in ids }))
        }
    }

    private fun make(kind: AlertKind, posts: List<Post>): Alert {
        val n = posts.size
        val body = posts.take(4).joinToString("\n", transform = ::titleOf) + if (n > 4) "\nand ${n - 4} more" else ""
        fun where(status: String) = posts[0].ordered().filter { it.second.status == status }.joinToString(", ") { it.first.title }
        val ids = posts.map { it.id }
        return when (kind) {
            AlertKind.Missed -> Alert(kind, if (n == 1) "A post is late. Post it now?" else "$n posts are late. Post them now?", body, if (n == 1) "Post now" else "Post all now", ids)
            AlertKind.Lost -> Alert(kind, if (n == 1) "A scheduled post's file is missing" else "$n scheduled posts have missing files", body, null, ids)
            AlertKind.ToSet -> Alert(kind, if (n == 1) "Schedule a post on ${where("toset")}" else "$n posts are ready to schedule", body, null, ids)
            AlertKind.Remind -> Alert(kind, if (n == 1) "Time to post on ${where("remind")}" else "$n posts are ready for you to post", body, null, ids)
            AlertKind.Failed -> Alert(kind, if (n == 1) "A post didn't go out on ${where("failed")}" else "$n posts didn't go out", body, null, ids)
        }
    }

    companion object {
        fun titleOf(p: Post): String {
            val t = p.targets[Platform.YouTube.id]?.title?.takeIf { it.isNotEmpty() } ?: p.caption.ifEmpty { p.targets.values.firstNotNullOfOrNull { t -> t.text?.takeIf { it.isNotEmpty() } }.orEmpty() }
            return t.trim().lineSequence().first().trim().ifEmpty { "Untitled post" }
        }
        fun isLost(p: Post, db: Database) = p.media.any { db.media[it]?.missing == true } && p.targets.values.any { it.status !in setOf("posted", "failed", "handed") }
    }
}
