package posttimetable.core

import java.io.IOException
import java.io.InputStream
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import okhttp3.Call
import okhttp3.ConnectionPool
import okhttp3.EventListener
import okhttp3.FormBody
import okhttp3.Headers
import okhttp3.MediaType
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okio.BufferedSink
import okio.source

/** Where the platforms live. Tests point these at stand-ins. */
object Endpoints {
    var google = "https://www.googleapis.com"
    var googleToken = "https://oauth2.googleapis.com/token"
    const val GOOGLE_AUTH = "https://accounts.google.com/o/oauth2/v2/auth"
    const val X_AUTH = "https://x.com/i/oauth2/authorize"
    var graph = "https://graph.facebook.com/v25.0"
    var graphVideo = "https://graph-video.facebook.com/v25.0"
    var rupload = "https://rupload.facebook.com"
    var x = "https://api.x.com"
    var probe: String? = null
}

/** The saved file couldn't be read while it was being sent. */
class FileProblem(cause: IOException) : IOException(cause.message, cause)

class Reply(val status: Int, val headers: Headers, val body: JsonObject) { val ok get() = status in 200..299 }

fun JsonElement?.at(key: String): JsonElement? = (this as? JsonObject)?.get(key)
fun JsonElement?.first(): JsonElement? = (this as? JsonArray)?.firstOrNull()
val JsonElement?.text get() = (this as? JsonPrimitive)?.contentOrNull
fun JsonElement?.need(key: String) = at(key).text ?: throw PublishError("The answer was missing \"$key\".")

/** Every failure becomes a PublishError that says whether trying again is safe, so nothing is posted twice. */
object Web {
    /** Remembers whether a request got as far as being sent. */
    private class Sent { @Volatile var yes = false }

    private val normal = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS).writeTimeout(60, TimeUnit.SECONDS).readTimeout(10, TimeUnit.MINUTES)
        .followRedirects(false).followSslRedirects(false).retryOnConnectionFailure(false)
        .connectionPool(ConnectionPool(4, 4, TimeUnit.SECONDS))
        .eventListener(object : EventListener() { override fun requestHeadersStart(call: Call) { call.request().tag(Sent::class.java)?.yes = true } })
        .addInterceptor { it.proceed(it.request().newBuilder().header("User-Agent", "PostTimetable/1.0").build()) }
        .build()

    // The request that publishes gets a connection of its own, never one that may have gone stale.
    private val fresh = normal.newBuilder().connectionPool(ConnectionPool(0, 1, TimeUnit.SECONDS)).build()

    fun form(vararg fields: Pair<String, String?>): RequestBody = FormBody.Builder().apply { for ((k, v) in fields) if (!v.isNullOrEmpty()) add(k, v) }.build()
    fun json(o: JsonObject) = o.toString().toRequestBody("application/json; charset=utf-8".toMediaType())
    val nothing = ByteArray(0).toRequestBody()

    /** Sends a file straight from storage. */
    fun file(type: String, size: Long, open: () -> InputStream): RequestBody = object : RequestBody() {
        override fun contentType(): MediaType = type.toMediaType()
        override fun contentLength() = size
        override fun isOneShot() = true
        override fun writeTo(sink: BufferedSink) {
            val source = try { open().source() } catch (e: IOException) { throw FileProblem(e) } catch (e: SecurityException) { throw FileProblem(IOException(e.message)) }
            source.use {
                var left = size
                while (left > 0) {
                    val n = try { it.read(sink.buffer, minOf(left, 1L shl 16)) } catch (e: IOException) { throw FileProblem(e) }
                    if (n < 0) throw FileProblem(IOException("The file changed while it was being sent."))
                    left -= n
                    sink.emitCompleteSegments()
                }
            }
        }
    }

    // OkHttp may resend by itself after some answers. It never does that with a one-shot body.
    private fun once(b: RequestBody) = object : RequestBody() {
        override fun contentType() = b.contentType()
        override fun contentLength() = b.contentLength()
        override fun isOneShot() = true
        override fun writeTo(sink: BufferedSink) = b.writeTo(sink)
    }

    /**
     * @param final This request makes the post public. If the connection drops here, nobody can know whether it worked.
     * @param warn What to say in that case.
     */
    suspend fun send(p: Platform, method: String, url: String, body: RequestBody? = null, bearer: String? = null, headers: Map<String, String> = emptyMap(), final: Boolean = false, warn: String? = null): Reply = withContext(Dispatchers.IO) {
        val sent = Sent()
        val request = Request.Builder().url(url).method(method, body?.let(::once)).tag(Sent::class.java, sent)
            .apply { if (bearer != null) header("Authorization", "Bearer $bearer"); for ((k, v) in headers) header(k, v) }.build()
        try {
            (if (final) fresh else normal).newCall(request).execute().use { r ->
                val text = try { r.body.string() } catch (_: IOException) { "" }
                Reply(r.code, r.headers, try { Json.parseToJsonElement(text) as? JsonObject } catch (_: SerializationException) { null } ?: JsonObject(emptyMap()))
            }
        } catch (e: FileProblem) {
            // The platform never got the whole file, so nothing was published.
            throw PublishError("A file in this post can't be opened: ${e.message}")
        } catch (_: IOException) {
            if (final && sent.yes) throw PublishError(warn ?: unsure(p.title))
            throw PublishError("Couldn't reach ${p.title}. Check the internet connection.", retry = true)
        }
    }

    suspend fun call(p: Platform, method: String, url: String, body: RequestBody? = null, bearer: String? = null, headers: Map<String, String> = emptyMap(), final: Boolean = false, warn: String? = null): JsonObject {
        val r = send(p, method, url, body, bearer, headers, final, warn)
        if (final && r.ok && r.body.isEmpty()) throw PublishError(warn ?: unsure(p.title))
        if (r.ok && r.body["error"] == null) return r.body
        throw explain(p, r, final, warn)
    }

    private fun unsure(name: String) = "The connection dropped while $name was publishing. Look on $name first, and only try again if the post isn't there."

    fun explain(p: Platform, r: Reply, final: Boolean = false, warn: String? = null): PublishError {
        val (name, status, body) = Triple(p.title, r.status, r.body)
        val error = body["error"]
        val message = error.at("message").text
        when (p) {
            Platform.Instagram, Platform.Facebook -> {
                when (error.at("code").text?.toIntOrNull()) {
                    190 -> return PublishError("$name no longer accepts the saved sign-in. Reconnect it in Accounts.", reconnect = true)
                    4, 17, 32, 613 -> return PublishError("$name says you've hit its posting limit for now.", retry = true)
                    10, 200 -> return PublishError("$name refused permission: $message. Make a new token with every permission ticked, then reconnect.", reconnect = true)
                }
                if (final && status >= 500) return PublishError(warn ?: unsure(name))
                val said = error.at("error_user_msg").text ?: message ?: body["debug_info"].at("message").text ?: "error $status"
                return PublishError("$name said: $said", retry = error.at("is_transient").text == "true" || status >= 500)
            }
            Platform.YouTube -> {
                if (error.text == "invalid_grant") return PublishError("The Google sign-in has expired. Reconnect YouTube in Accounts. If this happens every week, your Google project is still in \"Testing\".", reconnect = true)
                if (error.at("errors").first().at("reason").text in setOf("quotaExceeded", "uploadLimitExceeded")) return PublishError("YouTube's daily upload limit is used up. Move this post to tomorrow.")
                val said = message ?: body["error_description"].text ?: "error $status"
                return PublishError("YouTube said: ${said.replace(Regex("<[^>]+>"), "")}", retry = status >= 500 || status == 429, reconnect = status == 401)
            }
            Platform.X -> {
                if (status == 402) return PublishError("Your X developer account is out of credits. Add credits at console.x.com, then try again.")
                if (status == 401 || error.text == "invalid_request" || error.text == "invalid_grant") return PublishError("X no longer accepts the saved sign-in. Reconnect it in Accounts.", reconnect = true)
                if (final && status >= 500) return PublishError(warn ?: unsure(name))
                val said = body["detail"].text ?: body["errors"].first().at("message").text ?: body["title"].text ?: body["error_description"].text ?: "error $status"
                return PublishError("X said: $said", retry = status >= 500 || status == 429)
            }
        }
    }

    private val quick = normal.newBuilder().callTimeout(6, TimeUnit.SECONDS).build()
    fun status(url: String) = quick.newCall(Request.Builder().url(url).build()).execute().use { it.code }
}

/** Is this phone online? Only asked when a post needs sending. */
class Connectivity(private val scope: CoroutineScope, private val changed: () -> Unit) {
    private var last: Boolean? = null
    private var at = 0L
    private var checking: Deferred<Boolean>? = null
    val isOffline get() = last == false
    val isChecking get() = checking != null

    private suspend fun probe(): Boolean {
        suspend fun reaches(url: String, ok: (Int) -> Boolean) = withContext(Dispatchers.IO) { try { ok(Web.status(url)) } catch (_: IOException) { false } }
        Endpoints.probe?.let { return reaches(it) { s -> s < 300 } }
        // Wi-Fi sign-in pages answer too, so the first test looks for one exact reply.
        return reaches("https://www.gstatic.com/generate_204") { it == 204 } || reaches("https://graph.facebook.com/") { true } || reaches("https://api.x.com/") { true }
    }

    suspend fun check() = (checking ?: scope.async {
        val ok = probe()
        val different = last != ok
        last = ok; at = Clock.now(); checking = null
        if (different) changed()
        ok
    }.also { if (!it.isCompleted) checking = it }).await()

    /** The phone just connected or disconnected, so the last answer is out of date. */
    fun forget() { at = 0 }

    /** True or false when known, null while finding out. [onAnswer] runs once it is known. */
    fun online(onAnswer: () -> Unit): Boolean? {
        val known = last
        if (known != null && Clock.now() - at < (if (known) 30_000 else 10_000) * Clock.scale) return known
        if (checking == null) scope.launch { check(); onAnswer() }
        return if (known == false) false else null
    }

    suspend fun untilOnline() { while (!check()) delay(maxOf(1L, (10_000 * Clock.scale).toLong())) }
}
