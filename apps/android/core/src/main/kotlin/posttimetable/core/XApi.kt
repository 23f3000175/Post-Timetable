package posttimetable.core

import java.util.Base64
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.MultipartBody

class XApi(private val store: Store) {
    private val p = Platform.X
    private val refreshing = Mutex()

    /** X swaps the refresh token each time, so only one refresh may run at once. */
    suspend fun token(): String = refreshing.withLock {
        val a = store.db.accounts.getValue(p.id)
        a.accessToken?.let { if (a.expiresAt > Clock.now() + 120_000) return it }
        val r = Web.call(p, "POST", "${Endpoints.x}/2/oauth2/token", Web.form("grant_type" to "refresh_token", "refresh_token" to a.refreshToken, "client_id" to a.clientId), headers = clientHeader(a.clientId!!, a.clientSecret))
        val token = r.need("access_token")
        a.accessToken = token
        a.refreshToken = r["refresh_token"].text ?: a.refreshToken
        a.expiresAt = Clock.now() + r.need("expires_in").toLong() * 1000
        store.save()
        token
    }

    private suspend fun upload(m: MediaItem): String {
        val category = if (m.isVideo) "tweet_video" else if (m.type == "image/gif") "tweet_gif" else "tweet_image"
        val id = Web.call(p, "POST", "${Endpoints.x}/2/media/upload/initialize", Web.json(buildJsonObject { put("media_type", m.type); put("total_bytes", m.size); put("media_category", category) }), token())["data"].need("id")
        var at = 0L
        var i = 0
        while (at < m.size) {
            val n = minOf(CHUNK, m.size - at)
            val from = at
            val f = MultipartBody.Builder().setType(MultipartBody.FORM).addFormDataPart("segment_index", "$i").addFormDataPart("media", "chunk", Web.file("application/octet-stream", n) { store.open(m, from) }).build()
            Web.call(p, "POST", "${Endpoints.x}/2/media/upload/$id/append", f, token())
            at += CHUNK
            i++
        }
        var info: JsonElement? = Web.call(p, "POST", "${Endpoints.x}/2/media/upload/$id/finalize", Web.nothing, token())["data"].at("processing_info")
        val until = Clock.now() + 15 * Clock.MINUTE
        while (info != null && info.at("state").text != "succeeded") {
            if (info.at("state").text == "failed") throw PublishError("X couldn't process the file. ${info.at("error").at("message").text.orEmpty()}".trim())
            if (Clock.now() > until) throw PublishError("X is taking too long to process the video.", retry = true)
            delay(minOf(Clock.poll, (info.at("check_after_secs").text?.toLongOrNull() ?: 5) * 1000))
            info = Web.call(p, "GET", "${Endpoints.x}/2/media/upload?command=STATUS&media_id=$id", null, token())["data"].at("processing_info")
        }
        return id
    }

    suspend fun publish(post: Post): Published {
        val ids = post.media.map { JsonPrimitive(upload(store.db.media.getValue(it))) }
        val body = buildJsonObject { put("text", post.textFor(p)); if (ids.isNotEmpty()) put("media", buildJsonObject { put("media_ids", JsonArray(ids)) }) }
        val id = Web.call(p, "POST", "${Endpoints.x}/2/tweets", Web.json(body), token(), final = true)["data"].need("id")
        return Published(id, "https://x.com/${store.db.accounts[p.id]?.username ?: "i/web"}/status/$id")
    }

    companion object {
        private const val CHUNK = 4L * 1024 * 1024
        fun clientHeader(clientId: String, secret: String?) = if (secret.isNullOrEmpty()) emptyMap() else
            mapOf("Authorization" to "Basic " + Base64.getEncoder().encodeToString("${clientId.encoded()}:${secret.encoded()}".toByteArray()))
        suspend fun username(accessToken: String) = Web.call(Platform.X, "GET", "${Endpoints.x}/2/users/me", null, accessToken)["data"].need("username")
    }
}
