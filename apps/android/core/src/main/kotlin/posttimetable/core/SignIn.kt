package posttimetable.core

import java.io.IOException
import java.net.BindException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URLDecoder
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/**
 * Signs in to Google or X in the user's own browser. The browser comes back to a page this app serves for a moment.
 * @param back A link that opens the app again, shown on that page.
 */
class SignIn(private val back: String? = null) : AutoCloseable {
    @Volatile private var closed = false
    private var server: ServerSocket? = null

    /** Stops a sign-in that is still waiting. Safe to call more than once. */
    override fun close() { closed = true; synchronized(this) { server?.close() } }

    /** @param open Opens a web address in the browser. */
    suspend fun run(p: Platform, clientId: String, clientSecret: String, open: (String) -> Unit): Account {
        val verifier = secret(32)
        val state = secret(24)
        val q = buildList {
            add("response_type" to "code"); add("client_id" to clientId); add("redirect_uri" to callback(p)); add("state" to state)
            add("code_challenge" to url64(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray()))); add("code_challenge_method" to "S256")
            add("scope" to if (p == Platform.X) "tweet.read tweet.write users.read media.write offline.access" else "https://www.googleapis.com/auth/youtube")
            if (p == Platform.YouTube) { add("access_type" to "offline"); add("prompt" to "consent") }
        }
        val listener = listen()
        val code = try {
            open((if (p == Platform.X) Endpoints.X_AUTH else Endpoints.GOOGLE_AUTH) + "?" + q.joinToString("&") { (k, v) -> "$k=${v.encoded()}" })
            withContext(Dispatchers.IO) { waitForCode(listener, p, state) }
        } finally { listener.close() }

        val form = Web.form("grant_type" to "authorization_code", "code" to code, "redirect_uri" to callback(p), "code_verifier" to verifier, "client_id" to clientId, "client_secret" to clientSecret.takeIf { p == Platform.YouTube })
        val r = if (p == Platform.X) Web.call(p, "POST", "${Endpoints.x}/2/oauth2/token", form, headers = XApi.clientHeader(clientId, clientSecret)) else Web.call(p, "POST", Endpoints.googleToken, form)
        val token = r.need("access_token")
        val a = Account(clientId = clientId, clientSecret = clientSecret, accessToken = token, refreshToken = r["refresh_token"].text, expiresAt = Clock.now() + r.need("expires_in").toLong() * 1000, connectedAt = Clock.now())
        if (p == Platform.YouTube) a.label = YouTubeApi.channel(token) else { a.username = XApi.username(token); a.label = "@${a.username}" }
        return a
    }

    private suspend fun listen(): ServerSocket {
        // A sign-in that was just replaced may need a moment to let go of the port.
        repeat(10) {
            try { return ServerSocket(PORT, 8, InetAddress.getByName("127.0.0.1")).also { s -> synchronized(this) { server = s; if (closed) s.close() } } } catch (_: BindException) { delay(150) }
        }
        throw UserError("Another app is using port $PORT, which the sign-in needs. Close it and try again.")
    }

    private fun waitForCode(listener: ServerSocket, p: Platform, state: String): String {
        val until = System.nanoTime() + 15 * 60 * 1_000_000_000L
        while (true) {
            val left = (until - System.nanoTime()) / 1_000_000
            if (left <= 0 || closed) throw UserError(STOPPED)
            val client = try { listener.soTimeout = left.toInt(); listener.accept() } catch (_: IOException) { throw UserError(STOPPED) }
            try {
                client.use { c ->
                    c.soTimeout = 5000
                    val parts = readLine(c).split(' ')
                    val (path, query) = parts.getOrElse(1) { "" }.let { it.substringBefore('?') to it.substringAfter('?', "") }
                    if (parts.size < 2 || parts[0] != "GET" || path != "/auth/${p.id}/callback") { reply(c, "404 Not Found", "Nothing here.", false); return@use }
                    val q = query.split('&').filter { '=' in it }.associate { it.substringBefore('=') to try { URLDecoder.decode(it.substringAfter('='), "UTF-8") } catch (_: IllegalArgumentException) { "" } }
                    // Only the answer to this sign-in counts.
                    if (!MessageDigest.isEqual(q["state"].orEmpty().toByteArray(), state.toByteArray())) { reply(c, "400 Bad Request", "This sign-in has expired. Start it again in Post Timetable.", true); return@use }
                    val code = q["code"].orEmpty()
                    if (code.isNotEmpty()) { reply(c, "200 OK", "You're signed in. Go back to Post Timetable.", true); return code }
                    reply(c, "200 OK", "The sign-in was cancelled.", true)
                    throw UserError("${p.title} sign-in was cancelled.")
                }
            } catch (_: IOException) { }
        }
    }

    private fun readLine(c: Socket): String {
        val s = c.getInputStream()
        val line = StringBuilder()
        while (line.length < 8192) { val b = s.read(); if (b < 0 || b == '\n'.code) break; line.append(b.toChar()) }
        return line.toString().trimEnd('\r')
    }

    private fun reply(c: Socket, status: String, text: String, link: Boolean) {
        val button = if (link && back != null) "<p><a href=\"$back\" style=\"display:inline-block;background:#35604f;color:#fff;padding:.7em 1.2em;border-radius:.8em;text-decoration:none\">Open Post Timetable</a>" else ""
        val body = "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Post Timetable</title><body style=\"font:18px system-ui;margin:15vh auto;max-width:30em;padding:0 1em\">${text.replace("'", "&#39;")}$button".toByteArray()
        val out = c.getOutputStream()
        out.write("HTTP/1.1 $status\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: ${body.size}\r\nConnection: close\r\n\r\n".toByteArray())
        out.write(body)
        out.flush()
        // Let the browser finish reading before the connection closes.
        c.shutdownOutput()
        c.soTimeout = 500
        try { while (c.getInputStream().read(ByteArray(1024)) > 0) Unit } catch (_: IOException) { }
    }

    companion object {
        const val PORT = 4680
        private const val STOPPED = "That sign-in was stopped or ran out of time. Start it again."
        fun callback(p: Platform) = "http://127.0.0.1:$PORT/auth/${p.id}/callback"
        private fun url64(b: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(b)
        private fun secret(n: Int) = url64(ByteArray(n).also(SecureRandom()::nextBytes))
    }
}
