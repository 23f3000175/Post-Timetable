package posttimetable.core

import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.RequestBody

class Published(val remoteId: String, val url: String, val video: Boolean = false)
fun String.encoded(): String = java.net.URLEncoder.encode(this, "UTF-8").replace("+", "%20")

class YouTubeApi(private val store: Store, private val net: Connectivity) {
    private val p = Platform.YouTube

    suspend fun token(): String {
        val a = store.db.accounts.getValue(p.id)
        a.accessToken?.let { if (a.expiresAt > Clock.now() + 120_000) return it }
        val r = Web.call(p, "POST", Endpoints.googleToken, Web.form("client_id" to a.clientId, "client_secret" to a.clientSecret, "refresh_token" to a.refreshToken, "grant_type" to "refresh_token"))
        val token = r.need("access_token")
        a.accessToken = token
        a.expiresAt = Clock.now() + r.need("expires_in").toLong() * 1000
        store.save()
        return token
    }

    private fun resource(post: Post, publishAt: Long?): JsonObject {
        val t = post.targets.getValue(p.id)
        return buildJsonObject {
            put("snippet", buildJsonObject {
                put("title", t.title.orEmpty().trim())
                put("description", post.textFor(p))
                put("tags", JsonArray(t.tags.orEmpty().split(',').map { it.trim() }.filter { it.isNotEmpty() }.map(::JsonPrimitive)))
                put("categoryId", t.category ?: "22")
            })
            put("status", buildJsonObject {
                put("privacyStatus", if (publishAt == null) t.visibility else "private")
                put("selfDeclaredMadeForKids", t.kids)
                if (publishAt != null) put("publishAt", utc.format(Instant.ofEpochMilli(publishAt)))
            })
        }
    }

    /** @param publishAt Upload now as private and let YouTube make it public at that time. */
    suspend fun publish(post: Post, publishAt: Long?): Published {
        val m = store.db.media.getValue(post.media[0])
        val start = Web.send(p, "POST", "${Endpoints.google}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status", Web.json(resource(post, publishAt)), token(),
            mapOf("X-Upload-Content-Length" to "${m.size}", "X-Upload-Content-Type" to m.type))
        if (!start.ok) throw Web.explain(p, start)
        val session = start.headers["Location"] ?: throw PublishError("YouTube didn't say where to send the video.", retry = true)

        var sent = 0L
        var stumbles = 0
        var id: String? = null
        while (id == null) {
            try {
                val n = minOf(CHUNK, m.size - sent)
                val from = sent
                val r = put(session, Web.file(m.type, n) { store.open(m, from) }, if (n > 0) "bytes $from-${from + n - 1}/${m.size}" else "bytes */${m.size}")
                when {
                    r.status == 308 -> { sent = resumeAt(r); stumbles = 0 }
                    r.ok -> id = r.body.need("id")
                    r.status >= 500 -> throw PublishError("YouTube had a problem (error ${r.status}).", retry = true)
                    else -> throw Web.explain(p, r)
                }
            } catch (e: PublishError) {
                // The upload session remembers its place, so ask it where to carry on from.
                if (!e.retry) throw e
                if (!net.check()) net.untilOnline()
                else if (++stumbles > 5) throw PublishError("The upload to YouTube kept dropping. Check YouTube Studio before trying again.")
                delay(Clock.poll * stumbles)
                try {
                    val r = put(session, Web.nothing, "bytes */${m.size}")
                    if (r.status == 308) sent = resumeAt(r) else if (r.ok) id = r.body.need("id")
                } catch (_: PublishError) { }
            }
        }
        return Published(id, "https://youtu.be/$id")
    }

    private suspend fun put(url: String, body: RequestBody, range: String) = Web.send(p, "PUT", url, body, token(), mapOf("Content-Range" to range))
    private fun resumeAt(r: Reply) = r.headers["Range"]?.substringAfterLast('-')?.toLongOrNull()?.plus(1) ?: 0

    suspend fun privacy(id: String): String? =
        Web.call(p, "GET", "${Endpoints.google}/youtube/v3/videos?part=status&id=${id.encoded()}", null, token())["items"].first().at("status").at("privacyStatus").text

    /** Change the time or text of a video that YouTube already has. */
    suspend fun update(post: Post, publishAt: Long?) {
        val body = JsonObject(resource(post, publishAt) + ("id" to JsonPrimitive(post.targets.getValue(p.id).remoteId)))
        Web.call(p, "PUT", "${Endpoints.google}/youtube/v3/videos?part=snippet,status", Web.json(body), token())
    }

    /** Cancel the release. The video stays on the channel as private. */
    suspend fun hold(id: String) {
        Web.call(p, "PUT", "${Endpoints.google}/youtube/v3/videos?part=status", Web.json(buildJsonObject { put("id", id); put("status", buildJsonObject { put("privacyStatus", "private") }) }), token())
    }

    companion object {
        private const val CHUNK = 16L * 1024 * 1024
        private val utc = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'").withZone(ZoneOffset.UTC)

        suspend fun channel(accessToken: String): String =
            Web.call(Platform.YouTube, "GET", "${Endpoints.google}/youtube/v3/channels?part=snippet&mine=true", null, accessToken)["items"].first().at("snippet").at("title").text
                ?: throw PublishError("That Google account doesn't have a YouTube channel.")
    }
}
