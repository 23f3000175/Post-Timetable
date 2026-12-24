package posttimetable.core

import java.text.BreakIterator
import java.text.Normalizer

/**
 * What a platform is called and what its own scheduler can do.
 *
 * @property api Apps can fill the scheduler. The others are filled in by hand.
 * @property soonMinutes Closer than this, the scheduler doesn't take a post.
 * @property days How far ahead the scheduler goes. Can be changed in Settings.
 * @property hardDays A limit of the connection itself.
 */
enum class Platform(val id: String, val title: String, val code: String, val api: Boolean, val soonMinutes: Int, val days: Int, val hardDays: Int?, val site: String, val url: String, val textLimit: Int) {
    YouTube("youtube", "YouTube", "YT", true, 5, 730, null, "YouTube Studio", "https://studio.youtube.com/", 5000),
    Instagram("instagram", "Instagram", "IG", false, 30, 30, null, "Meta Business Suite", "https://business.facebook.com/latest/content_calendar", 2200),
    X("x", "X", "X", false, 30, 540, null, "X", "https://x.com/compose/post", 280),
    Facebook("facebook", "Facebook", "FB", true, 30, 30, 30, "Meta Business Suite", "https://business.facebook.com/latest/content_calendar", 63206);

    companion object { fun of(id: String) = entries.first { it.id == id } }
}

class Findings(val errors: List<String>, val notes: List<String>)
enum class Reach { Soon, In, Beyond }

/** App: this app posts it. Remind: the user posts it. HandOver: this app fills the platform's scheduler. HandSet: the user fills it. */
enum class Way { App, Remind, HandOver, HandSet }

object Rules {
    private val links = Regex("""\bhttps?://\S+|\b(?:[a-z0-9-]+\.)+(?:com|org|net|in|io|co|gg|tv|me|app|dev|ly|be|ai|xyz|info|store|shop)\b(?:/\S*)?""", RegexOption.IGNORE_CASE)
    private val hashtags = Regex("""#[\p{L}\p{N}_]+""")

    fun hasLink(text: String) = links.containsMatchIn(text)
    private fun String.runes() = codePointCount(0, length)

    /** X counts links as 23, and emoji and most non-Latin letters as 2. */
    fun xLength(text: String): Int {
        var n = links.findAll(text).count() * 23
        val rest = links.replace(Normalizer.normalize(text, Normalizer.Form.NFC), "")
        val it = BreakIterator.getCharacterInstance().apply { setText(rest) }
        var from = it.first()
        var to = it.next()
        while (to != BreakIterator.DONE) {
            val codes = rest.substring(from, to).codePoints().toArray()
            n += if (codes.any(::isPictograph)) 2 else codes.sumOf { c -> if (c <= 4351 || c in 8192..8205 || c in 8208..8223 || c in 8242..8247) 1 else 2 }
            from = to
            to = it.next()
        }
        return n
    }

    private fun isPictograph(c: Int) = c in 0x1F000..0x1FAFF || c in 0x2600..0x27BF || c in 0x2300..0x23FF || c in 0x2B00..0x2BFF || c in 0x2190..0x21FF ||
        c in intArrayOf(0x3030, 0x303D, 0x3297, 0x3299, 0x203C, 0x2049, 0x2122, 0x2139, 0x20E3)

    fun lengthOf(p: Platform, text: String) = if (p == Platform.X) xLength(text) else text.runes()
    fun limitOf(p: Platform, s: Settings) = if (p == Platform.X && s.xLong) 25000 else p.textLimit

    /** What each platform would refuse (errors) and what is worth knowing (notes). */
    fun check(post: Post, media: Map<String, MediaItem>, settings: Settings): Map<Platform, Findings> {
        val items = post.media.mapNotNull(media::get)
        val videos = items.filter { it.isVideo }
        val gifs = items.count { it.type == "image/gif" }
        val photos = items.size - videos.size
        return post.ordered().associate { (p, t) ->
            val errors = mutableListOf<String>()
            val notes = mutableListOf<String>()
            val text = post.textFor(p)
            val limit = limitOf(p, settings)
            val length = lengthOf(p, text)
            if (length > limit) errors += "The text is %,d over the %,d limit.".format(length - limit, limit)
            when (p) {
                Platform.YouTube -> {
                    val title = t.title.orEmpty().trim()
                    if (videos.size != 1 || items.size != 1) errors += "YouTube needs exactly one video and nothing else."
                    if (title.isEmpty()) errors += "Add a video title."
                    if (title.runes() > 100) errors += "The title can be 100 characters at most."
                    if ((title + text).any { it == '<' || it == '>' }) errors += "YouTube doesn't allow < or > in the title or description."
                    if (t.tags.orEmpty().length > 500) errors += "Tags can be 500 characters in total."
                }
                Platform.Instagram -> {
                    if (items.isEmpty()) errors += "Instagram needs a photo or video."
                    if (items.size > 10) errors += "Instagram takes 10 photos or videos at most."
                    if (gifs > 0) errors += "Instagram doesn't accept GIFs. Use a video or photo."
                    if (hashtags.findAll(text).count() > 30) errors += "Instagram allows 30 hashtags at most."
                    if (items.any { m -> !m.isVideo && (m.w ?: 0) > 0 && (m.h ?: 0) > 0 && (m.w!!.toDouble() / m.h!!).let { it < 0.795 || it > 1.92 } })
                        errors += "One photo is too tall or too wide. Crop it to between 4:5 and 1.91:1."
                    if (items.size == 1 && videos.size == 1) videos[0].duration?.let { if (it > 0 && (it < 3 || it > 900)) errors += "Reels must be between 3 seconds and 15 minutes." }
                }
                Platform.X -> {
                    if (text.isBlank() && items.isEmpty()) errors += "Write something or add a photo or video."
                    val moving = videos.size + gifs
                    if (moving > 1 || (moving == 1 && items.size > 1)) errors += "X takes up to 4 photos, or one video, or one GIF."
                    else if (photos > 4) errors += "X takes 4 photos at most."
                    if (hasLink(text)) notes += "X charges about $0.20 for a post with a link, and about $0.015 without one."
                }
                Platform.Facebook -> {
                    if (text.isBlank() && items.isEmpty()) errors += "Write something or add a photo or video."
                    if (videos.isNotEmpty() && items.size > 1) errors += "Facebook takes several photos, or one video, but not both."
                }
            }
            p to Findings(errors, notes)
        }
    }

    // ---------- who publishes ----------
    fun daysFor(p: Platform, s: Settings, connected: Boolean): Int {
        val days = s.days[p.id]?.takeIf { it > 0 } ?: p.days
        return if (connected && p.hardDays != null) minOf(days, p.hardDays) else days
    }

    fun pickFor(p: Platform, t: Target, s: Settings, connected: Boolean): String {
        // YouTube's scheduler can only release a video to everyone.
        if (p == Platform.YouTube && connected && t.visibility != "public") return "app"
        return t.via ?: s.via[p.id] ?: if (p == Platform.YouTube && connected) "platform" else "app"
    }

    fun wayOf(p: Platform, t: Target, s: Settings, connected: Boolean) = when {
        t.byHand -> Way.Remind
        t.beyond != "app" && pickFor(p, t, s, connected) == "platform" -> if (connected && p.api) Way.HandOver else Way.HandSet
        else -> if (connected) Way.App else Way.Remind
    }

    private fun opensAfter(p: Platform, s: Settings, connected: Boolean) = daysFor(p, s, connected) * Clock.DAY - Clock.HOUR

    /** Can the platform's scheduler take this time? */
    fun reachOf(p: Platform, time: Long, s: Settings, connected: Boolean, now: Long = Clock.now()): Reach {
        val lead = time - now
        return if (lead < p.soonMinutes * Clock.MINUTE) Reach.Soon else if (lead > opensAfter(p, s, connected)) Reach.Beyond else Reach.In
    }
    fun opensAt(p: Platform, time: Long, s: Settings, connected: Boolean) = time - opensAfter(p, s, connected)

    /** When the last post that uses each of the app's copies went out. Copies still needed are left out. */
    fun mediaDoneAt(posts: List<Post>, media: Map<String, MediaItem>): Map<String, Long> {
        val last = mutableMapOf<String, Long>()
        for (p in posts) {
            val done = if (!p.draft && p.isDone) p.targets.values.maxOf { if (it.postedAt > 0) it.postedAt else p.at } else Long.MAX_VALUE
            for (id in p.media) last[id] = maxOf(last[id] ?: 0, done)
        }
        return last.filter { (id, at) -> at != Long.MAX_VALUE && media[id].let { it != null && it.gone == 0L && it.path == null } }
    }
}
