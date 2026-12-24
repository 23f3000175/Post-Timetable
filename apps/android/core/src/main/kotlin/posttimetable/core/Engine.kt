package posttimetable.core

import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** What the user entered in the editor. */
class PostEdit(val caption: String, val media: List<String>, val targets: Map<String, Target>, val time: Long?, val draft: Boolean)

/**
 * Checks the timetable and sends whatever is due.
 * Everything here runs on one thread (the app's main thread). Only network and disk work happen elsewhere.
 */
class Engine(val store: Store, private val scope: CoroutineScope) {
    private val active = mutableSetOf<String>()
    private val late get() = (120_000 * Clock.scale).toLong() // anything sooner counts as on time
    private var checkingFiles = false

    val net = Connectivity(scope) { store.changed() }
    val youTube = YouTubeApi(store, net)
    val meta = MetaApi(store)
    val x = XApi(store)
    val db get() = store.db

    /** Runs after each check, so alerts and the next alarm can be updated. */
    var ticked: () -> Unit = {}

    fun connected(p: Platform) = p.id in db.accounts
    fun wayOf(p: Platform, t: Target) = Rules.wayOf(p, t, db.settings, connected(p))
    fun reachOf(p: Platform, time: Long) = Rules.reachOf(p, time, db.settings, connected(p))
    fun opensAt(p: Platform, time: Long) = Rules.opensAt(p, time, db.settings, connected(p))

    fun start() {
        for (t in db.posts.flatMap { it.targets.values }) if (t.status == "sending") {
            t.status = "failed"
            t.error = "The app closed while this was being sent. Look on the platform first, and only try again if the post isn't there."
        }
        store.dropUnusedMedia(Clock.DAY)
        store.save()
        tick()
        housekeeping()
    }

    /** Once a minute while the app is open, and whenever it wakes up. */
    fun housekeeping() {
        scope.launch { checkFiles() }
        store.deleteSpent(db.settings.deleteAfterHours)
        store.dropUnusedMedia(Clock.DAY)
    }

    /** Make sure files that are still needed haven't gone missing. */
    private suspend fun checkFiles() {
        if (checkingFiles) return
        checkingFiles = true
        try {
            var changed = false
            for (id in db.posts.filter { it.draft || !it.isDone }.flatMap { it.media }.distinct()) {
                val m = db.media[id] ?: continue
                if (m.path == null) continue
                val was = m.copy(searched = 0)
                // A full search takes a while, so do it when the file goes missing and then every half hour.
                val search = !m.missing || Clock.now() - m.searched > 30 * Clock.MINUTE * Clock.scale
                val ok = store.originals.locate(m, search)
                if (!ok && search) m.searched = Clock.now()
                m.missing = !ok
                changed = changed || was != m.copy(searched = 0)
            }
            if (changed) store.save()
        } finally { checkingFiles = false }
    }

    private fun mustAsk(by: Long) = by > late && (db.settings.whenOffline == "ask" || (db.settings.graceMinutes > 0 && by > db.settings.graceMinutes * Clock.MINUTE))

    // ---------- the clock ----------
    fun tick() {
        val now = Clock.now()
        var changed = false
        for (post in db.posts) {
            val time = post.time ?: continue
            if (post.draft) continue
            for ((p, t) in post.ordered()) {
                val key = post.id + p.id
                if (key in active) continue
                val way = wayOf(p, t)
                val auto = way == Way.App || way == Way.HandOver

                if (t.status == "handed" && t.manual) {
                    if (time <= now) { t.status = "posted"; t.postedAt = time; t.assumed = true; changed = true }
                    continue
                }
                if (t.status == "toset") {
                    if (time <= now) { t.status = "remind"; changed = true }
                    else if (!t.moved && way != Way.HandSet) { t.status = "waiting"; changed = true }
                    continue
                }
                if (t.status == "handed") {
                    if (t.nextTry > now || !(t.stale || now > time) || net.online(::tick) != true) continue
                    if (t.stale) run(key, p, t) { amend(post, p, t) }
                    else if (now > time + 60_000 * Clock.scale || t.asap) run(key, p, t) { confirm(post, p, t) }
                    continue
                }
                if (t.status != "waiting" || t.nextTry > now) continue

                if (time <= now) {
                    if (!auto) { t.status = "remind"; changed = true; continue }
                    val ask = !t.asap && mustAsk(now - time)
                    // The phone was off: ask straight away.
                    if (ask && !t.held && t.attempts == 0) { t.status = "missed"; changed = true; continue }
                    val up = net.online(::tick) ?: continue
                    if (!up) { if (!t.held) { t.held = true; changed = true }; continue }
                    // The internet was down while the app was running: ask now that it's back.
                    if (ask && t.held) { t.status = "missed"; t.held = false; changed = true; continue }
                    run(key, p, t) { send(post, p, t, null) }
                } else if (way == Way.HandOver || way == Way.HandSet) {
                    // Too far ahead stays here until the platform's scheduler can take it.
                    if (Rules.reachOf(p, time, db.settings, connected(p), now) != Reach.In) continue
                    if (way == Way.HandSet) { t.status = "toset"; t.quiet = now - t.editedAt < 15_000; changed = true }
                    else if (net.online(::tick) == true) run(key, p, t) { send(post, p, t, time) }
                }
            }
        }
        if (changed) store.save()
        ticked()
    }

    /** Something is being sent or checked, or will be as soon as the internet answers. */
    fun isWorking() = active.isNotEmpty() || ((net.isChecking || !net.isOffline) && pending(Clock.now()).any())

    /** Work is due that only needs a connection. */
    fun wantsInternet() = active.isNotEmpty() || pending(Clock.now()).any()

    private fun pending(now: Long) = sequence {
        for (post in db.posts) {
            val time = post.time ?: continue
            if (post.draft) continue
            for ((p, t) in post.ordered()) {
                if (t.nextTry > now) continue
                val due = when (t.status) {
                    "waiting" -> when (wayOf(p, t)) {
                        Way.App -> time <= now
                        Way.HandOver -> time <= now || Rules.reachOf(p, time, db.settings, true, now) == Reach.In
                        else -> false
                    }
                    "handed" -> !t.manual && (t.stale || now > time + 60_000)
                    else -> false
                }
                if (due) yield(t)
            }
        }
    }

    /** When the app next has something to do. Null when there is nothing ahead. */
    fun nextWake(now: Long = Clock.now()): Long? {
        val times = mutableListOf<Long>()
        for (post in db.posts) {
            val time = post.time ?: continue
            if (post.draft) continue
            for ((p, t) in post.ordered()) when (t.status) {
                "waiting" -> {
                    if (t.nextTry > now) times += t.nextTry
                    times += time
                    if (wayOf(p, t) == Way.HandOver || wayOf(p, t) == Way.HandSet) times += opensAt(p, time) + 1000
                }
                "toset" -> times += time
                "handed" -> times += if (t.manual) time else maxOf(t.nextTry, time + 61_000)
            }
        }
        db.settings.deleteAfterHours?.let { h -> Rules.mediaDoneAt(db.posts, db.media).values.minOrNull()?.let { times += it + (h * Clock.HOUR).toLong() + 1000 } }
        return times.filter { it > now }.minOrNull()
    }

    private fun run(key: String, p: Platform, t: Target, job: suspend () -> Unit) {
        active += key
        scope.launch {
            try { job() }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                val known = e as? PublishError
                // No internet isn't a failed try. Hold the post until the connection is back.
                if (known?.retry == true && !net.check()) {
                    t.held = true; t.error = null; t.nextTry = 0
                    if (t.status == "sending") t.status = "waiting"
                    return@launch
                }
                t.attempts++
                t.error = known?.message ?: "Something went wrong: ${e.message ?: e.javaClass.simpleName}"
                val again = known?.retry == true && t.attempts <= retryAfter.size
                if (known?.reconnect == true) db.accounts[p.id]?.problem = known.message
                if (again) t.nextTry = Clock.now() + (retryAfter[t.attempts - 1] * Clock.scale).toLong()
                if (t.status == "sending") t.status = if (again) "waiting" else "failed"
                else if (!again) t.status = "failed"
            } finally {
                active -= key
                store.save()
                ticked()
            }
        }
    }

    private suspend fun send(post: Post, p: Platform, t: Target, publishAt: Long?) {
        t.status = "sending"; t.held = false; t.error = null
        store.save()
        for (m in post.media.map(db.media::getValue)) {
            if (m.path == null) continue
            m.missing = !store.originals.locate(m)
            if (m.missing) throw PublishError("\"${m.name}\" isn't on this phone any more. Put it back and try again, or add the file again.")
        }
        val r = try {
            when (p) {
                Platform.YouTube -> youTube.publish(post, publishAt)
                Platform.Instagram -> meta.publishInstagram(post)
                Platform.X -> x.publish(post)
                Platform.Facebook -> meta.publishFacebook(post, publishAt)
            }
        } catch (e: IOException) { throw PublishError("A file in this post can't be opened: ${e.message}") }
        t.remoteId = r.remoteId; t.url = r.url; t.video = r.video; t.attempts = 0; t.nextTry = 0
        db.accounts[p.id]?.problem = null
        if (publishAt != null) {
            t.status = "handed"
            // The time may have been changed during the upload.
            if (post.time != publishAt) t.stale = true
            return
        }
        if (p == Platform.YouTube && t.visibility != "private") {
            // Look again shortly: YouTube locks uploads from unaudited projects to private.
            t.status = "handed"; t.nextTry = Clock.now() + (90_000 * Clock.scale).toLong()
            return
        }
        t.status = "posted"; t.postedAt = Clock.now()
    }

    private fun needs(p: Platform) { if (!connected(p)) throw PublishError("Reconnect ${p.title} in Accounts, so the app can check on this post.") }

    /** Pass a new time or new text on to a platform that already holds the post. */
    private suspend fun amend(post: Post, p: Platform, t: Target) {
        needs(p)
        val redo = t.redo
        val time = post.at
        t.stale = false
        try {
            if (p == Platform.YouTube) {
                val later = time > Clock.now() + 60_000
                youTube.update(post, if (later) time else null)
                if (!later) { t.status = "posted"; t.postedAt = Clock.now() }
            } else if (!redo && Rules.reachOf(p, time, db.settings, true) == Reach.In) meta.moveScheduled(t, time)
            else {
                // Take it back. It is handed over again, or posted from here, when it's time.
                meta.unschedule(t)
                t.status = "waiting"; t.remoteId = null; t.url = null; t.redo = false; t.stale = false
                setBeyond(post)
            }
            t.error = null; t.attempts = 0
        } catch (e: Exception) {
            if (e is PublishError && e.live) { t.status = "posted"; t.postedAt = Clock.now(); t.error = null } else { t.stale = true; throw e }
        }
    }

    private suspend fun confirm(post: Post, p: Platform, t: Target) {
        needs(p)
        val privacy = if (p == Platform.YouTube) youTube.privacy(t.remoteId!!) else null
        if (if (p == Platform.YouTube) privacy == t.visibility else meta.isLive(t)) { t.status = "posted"; t.postedAt = Clock.now(); t.error = null; return }
        // Platforms can be a few minutes late.
        if (!t.asap && Clock.now() < post.at + 15 * Clock.MINUTE * Clock.scale) { t.nextTry = Clock.now() + (120_000 * Clock.scale).toLong(); return }
        t.status = "failed"
        t.error = if (p == Platform.Facebook) "Facebook has this post but hasn't published it. Open Meta Business Suite to see why."
            else if (privacy != null) "YouTube has the video but kept it private. That happens until Google has audited your API project. Open it in YouTube Studio and change it there."
            else "The video is no longer on YouTube."
    }

    private suspend fun takeBack(p: Platform, t: Target) { needs(p); if (p == Platform.YouTube) youTube.hold(t.remoteId!!) else meta.unschedule(t) }

    // ---------- what the user does ----------
    private fun get(id: String) = db.posts.find { it.id == id } ?: throw UserError("That post no longer exists.")

    private fun free(post: Post) {
        if (post.isBusy) throw UserError("This post is being sent right now. Try again in a moment.", busy = true)
        // The platform is releasing it about now, so changes would come too late.
        if (post.targets.values.any { it.status == "handed" && !it.manual } && post.at <= Clock.now() + 60_000)
            throw UserError("This post is going out right now. Try again in a few minutes.", busy = true)
    }

    suspend fun create(edit: PostEdit): Post {
        val post = Post(Store.newId(), Clock.now(), draft = true)
        apply(post, edit)
        db.posts += post
        store.save(); tick()
        return post
    }

    suspend fun update(id: String, edit: PostEdit) {
        apply(get(id), edit)
        store.dropUnusedMedia(Clock.HOUR)
        store.save(); tick()
    }

    private suspend fun apply(post: Post, edit: PostEdit) {
        free(post)
        if (edit.media.any { db.media[it].let { m -> m == null || m.gone > 0 } }) throw UserError("A photo or video in this post has been deleted from the app. Remove it here and add it again.")
        // Platforms that already have the file don't need it again. Facebook does, if the post changes.
        fun uses(p: Platform) = p.id in edit.targets && post.targets[p.id].let { old -> old == null || !(old.isPosted || old.manual || (p == Platform.YouTube && old.isHeld)) }
        if (!edit.draft && Platform.entries.any(::uses)) for (m in edit.media.map(db.media::getValue))
            m.path?.let { if (!store.originals.exists(it)) throw UserError("\"${m.name}\" isn't on this phone any more. Put it back, or remove it here and add it again.") }
        val swapped = edit.media != post.media
        if (swapped && Platform.YouTube.id in edit.targets && post.targets[Platform.YouTube.id]?.isHeld == true)
            throw UserError("YouTube already has this video, so the file can't be swapped. Turn off YouTube for this post, or make a new post.")

        fun choice(v: String?) = v.takeIf { it == "app" || it == "platform" }
        fun build(): Post {
            val targets = LinkedHashMap<String, Target>()
            for (p in Platform.entries) {
                val old = post.targets[p.id]
                if (old?.isPosted == true) { targets[p.id] = old; continue }
                val want = edit.targets[p.id] ?: continue
                val t = old?.copy() ?: Target()
                t.text = want.text
                if (old == null || (!old.isHeld && !old.manual)) { t.byHand = want.byHand; t.via = choice(want.via) }
                t.beyondPick = choice(want.beyondPick)
                if (p == Platform.YouTube) {
                    t.title = want.title.orEmpty(); t.tags = want.tags.orEmpty(); t.kids = want.kids
                    t.category = want.category?.takeIf { it.toIntOrNull() != null } ?: "22"
                    t.privacy = want.privacy?.takeIf { it == "unlisted" || it == "private" } ?: "public"
                }
                targets[p.id] = t
            }
            return Post(post.id, post.createdAt, edit.caption, edit.media.toList(), targets, edit.time, edit.draft)
        }

        var next = build()
        if (!next.draft) {
            if (next.targets.isEmpty()) throw UserError("Pick at least one place to post.")
            val time = next.time ?: throw UserError("Pick a date and time.")
            val open = next.copy(targets = next.targets.filterValues { !it.isPosted })
            if (open.targets.isNotEmpty() && time < Clock.now() - 60_000) throw UserError("That time has already passed.")
            for ((p, f) in Rules.check(open, db.media, db.settings)) f.errors.firstOrNull()?.let { throw UserError("${p.title}: $it") }
        } else Platform.entries.firstOrNull { it.id in next.targets && post.targets[it.id].let { o -> o != null && (o.isHeld || o.manual) } }?.let {
            throw UserError("${it.title} already has this post, so it can't go back to being a draft. Turn off ${it.title} first.")
        }

        // Take it off platforms that were turned off, before anything changes here.
        val drop = Platform.entries.filter { post.targets[it.id]?.isHeld == true && it.id !in next.targets }
        if (drop.isNotEmpty()) {
            for (p in drop) { takeBack(p, post.targets.getValue(p.id)); post.targets -= p.id; store.save() }
            free(post)
            next = build()
        }
        val before = post.targets.keys.associateWith { post.textFor(Platform.of(it)) }
        val moved = post.time != next.time
        post.caption = next.caption; post.media = next.media; post.targets = next.targets; post.draft = next.draft; post.time = next.time
        rearm(post, moved) { p -> swapped || (p.id in before && before[p.id] != post.textFor(p)) }
    }

    /** Posts further ahead than the platform allows: remember who should publish them. */
    private fun setBeyond(post: Post) {
        for ((p, t) in post.ordered()) {
            if (t.status != "waiting") continue
            val far = post.time.let { it != null && !t.byHand && Rules.pickFor(p, t, db.settings, connected(p)) == "platform" && reachOf(p, it) == Reach.Beyond }
            t.beyond = if (far) t.beyondPick ?: db.settings.beyond else null
        }
    }

    /** After an edit or a new time, everything that hasn't gone out gets a fresh start. */
    private fun rearm(post: Post, moved: Boolean, rewritten: (Platform) -> Boolean = { false }) {
        for ((p, t) in post.ordered()) {
            if (t.isPosted || t.status == "sending") continue
            val rewrote = rewritten(p)
            t.attempts = 0; t.nextTry = 0; t.error = null; t.asap = false; t.held = false; t.editedAt = Clock.now()
            if (!t.remoteId.isNullOrEmpty()) {
                // YouTube takes every change. Facebook takes a new time, but other changes mean handing it over again.
                t.status = "handed"
                t.stale = t.stale || p == Platform.YouTube || moved || rewrote
                t.redo = t.redo || (p == Platform.Facebook && rewrote)
            } else if (t.manual || t.moved) {
                if (moved || rewrote) { t.status = "toset"; t.manual = false; t.moved = true; t.quiet = true }
            } else t.status = "waiting"
        }
        setBeyond(post)
    }

    suspend fun delete(id: String) {
        val post = get(id)
        free(post)
        for ((p, t) in post.ordered()) if (t.isHeld && t.status == "handed") { takeBack(p, t); post.targets -= p.id; store.save() }
        db.posts = db.posts.filter { it !== post }
        store.dropUnusedMedia(Clock.HOUR)
        store.save(); tick()
    }

    fun reschedule(moves: List<Pair<String, Long>>) {
        if (moves.isEmpty()) throw UserError("Nothing to move.")
        val todo = moves.map { (id, time) -> get(id) to time }
        for ((post, time) in todo) {
            if (time < Clock.now() - 60_000) throw UserError("That time has already passed.")
            if (post.draft) throw UserError("Open the draft to schedule it.")
            if (post.targets.values.all { it.isPosted }) throw UserError("That post has already gone out. Duplicate it to post it again.")
            // Before its time, only an early hand-over can be running, and that copes with a new time.
            if (post.at <= Clock.now() || !post.isBusy) free(post)
        }
        for ((post, time) in todo) { val moved = post.time != time; post.time = time; rearm(post, moved) }
        store.save(); tick()
    }

    fun postNow(id: String) {
        val post = get(id)
        if (post.draft) throw UserError("Schedule the draft first.")
        free(post)
        post.time = Clock.now()
        rearm(post, true)
        for (t in post.targets.values) t.asap = true
        store.save(); tick()
    }

    private fun on(id: String, p: Platform, vararg allowed: String) = get(id).targets[p.id]?.takeIf { it.status in allowed } ?: throw UserError("That has changed in the meantime.")

    fun tryAgain(id: String, p: Platform) {
        val t = on(id, p, "failed", "missed", "remind")
        t.status = if (t.remoteId.isNullOrEmpty()) "waiting" else "handed"
        t.attempts = 0; t.nextTry = 0; t.error = null; t.asap = get(id).at <= Clock.now(); t.held = false
        store.save(); tick()
    }

    fun markPosted(id: String, p: Platform) {
        val t = on(id, p, "waiting", "handed", "toset", "remind", "missed", "failed")
        t.status = "posted"; t.postedAt = Clock.now(); t.error = null
        store.save(); tick()
    }

    /** "I've scheduled it": it now sits in the platform's own scheduler. */
    fun markPlaced(id: String, p: Platform) {
        val t = on(id, p, "toset")
        val post = get(id)
        // Moved too far ahead: it was removed from there, so keep it here for now.
        if (t.moved && reachOf(p, post.at) == Reach.Beyond) { t.status = "waiting"; t.moved = false; setBeyond(post) }
        else { t.status = "handed"; t.manual = true; t.moved = false }
        store.save(); tick()
    }

    fun markNotPlaced(id: String, p: Platform) {
        val t = on(id, p, "handed")
        if (!t.manual) throw UserError("Nothing to change.")
        t.status = "toset"; t.manual = false; t.quiet = true
        store.save(); tick()
    }

    /** The answer to "post it now?". Only touches posts that are still waiting for one. */
    fun postLate(ids: Collection<String>) {
        for (t in db.posts.filter { it.id in ids }.flatMap { it.targets.values }) if (t.status == "missed") {
            t.status = "waiting"; t.asap = true; t.held = false; t.attempts = 0; t.nextTry = 0; t.error = null
        }
        store.save(); tick()
    }

    fun changeSettings(change: (Settings) -> Unit) {
        change(db.settings)
        for (post in db.posts) if (!post.draft) setBeyond(post)
        store.save(); tick()
        store.deleteSpent(db.settings.deleteAfterHours)
    }

    fun connect(p: Platform, a: Account) { db.accounts += p.id to a; store.save(); tick() }
    fun disconnect(p: Platform) { db.accounts -= p.id; store.save(); tick() }

    fun usePage(g: MetaPage) {
        db.accounts += Platform.Facebook.id to Account(g.name, pageId = g.id, token = g.token, connectedAt = Clock.now())
        if (g.instagramId != null) db.accounts += Platform.Instagram.id to Account("@${g.instagramName}", igId = g.instagramId, token = g.token, connectedAt = Clock.now())
        else db.accounts -= Platform.Instagram.id
        store.save(); tick()
    }

    private companion object { val retryAfter = longArrayOf(60_000, 300_000, 900_000) }
}
