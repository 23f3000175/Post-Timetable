package posttimetable.core

import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.MultipartBody

data class MetaPage(val id: String, val name: String, val token: String, val instagramId: String?, val instagramName: String?)

/** Facebook Pages and Instagram share one sign-in from Meta. */
class MetaApi(private val store: Store) {
    private val fb = Platform.Facebook
    private val ig = Platform.Instagram
    private val page get() = store.db.accounts.getValue(fb.id)

    private fun fileOf(m: MediaItem) = Web.file(m.type, m.size) { store.open(m) }
    private fun parts(vararg fields: Pair<String, String>) = MultipartBody.Builder().setType(MultipartBody.FORM).apply { for ((k, v) in fields) addFormDataPart(k, v) }

    /** Upload a photo to the Page without showing it. Facebook posts attach it, and Instagram uses its web address. */
    private suspend fun hiddenPhoto(p: Platform, m: MediaItem) = Web.call(p, "POST", "${Endpoints.graph}/${page.pageId}/photos",
        parts("access_token" to page.token!!, "published" to "false", "temporary" to "true").addFormDataPart("source", m.file, fileOf(m)).build()).need("id")

    /** @param publishAt Give the post to Facebook's own scheduler instead of publishing it now. */
    suspend fun publishFacebook(post: Post, publishAt: Long?): Published {
        val message = post.textFor(fb)
        val items = post.media.map(store.db.media::getValue)
        val later = if (publishAt == null) emptyArray() else arrayOf("published" to "false", "scheduled_publish_time" to "${publishAt / 1000}")
        val warn = if (publishAt == null) null else "The connection dropped while Facebook was taking this post. Look at the planner in Meta Business Suite first, and only try again if the post isn't there."
        if (items.firstOrNull()?.isVideo == true) {
            val f = parts("access_token" to page.token!!, "description" to message, *later).addFormDataPart("source", items[0].file, fileOf(items[0])).build()
            val id = Web.call(fb, "POST", "${Endpoints.graphVideo}/${page.pageId}/videos", f, final = true, warn = warn).need("id")
            return Published(id, "https://www.facebook.com/$id", video = true)
        }
        val body = mutableListOf<Pair<String, String?>>("message" to message, "access_token" to page.token, *later)
        items.forEachIndexed { i, m -> body += "attached_media[$i]" to buildJsonObject { put("media_fbid", hiddenPhoto(fb, m)) }.toString() }
        if (items.isEmpty()) Regex("""https?://\S+""").find(message)?.let { body += "link" to it.value }
        val id = Web.call(fb, "POST", "${Endpoints.graph}/${page.pageId}/feed", Web.form(*body.toTypedArray()), final = true, warn = warn).need("id")
        return Published(id, "https://www.facebook.com/$id")
    }

    // Posts that Facebook's scheduler is holding.
    suspend fun isLive(t: Target): Boolean {
        val field = if (t.video) "published" else "is_published"
        return get(fb, t.remoteId!!, "fields" to field, "access_token" to page.token!!)[field].text == "true"
    }

    suspend fun moveScheduled(t: Target, time: Long) {
        Web.call(fb, "POST", "${Endpoints.graph}/${t.remoteId}", Web.form("scheduled_publish_time" to "${time / 1000}", "access_token" to page.token))
    }

    suspend fun unschedule(t: Target) {
        // Never delete something people can already see.
        if (isLive(t)) throw PublishError("Facebook has already published this post.", live = true)
        Web.call(fb, "DELETE", "${Endpoints.graph}/${t.remoteId}?access_token=${page.token!!.encoded()}")
    }

    suspend fun publishInstagram(post: Post): Published {
        val account = store.db.accounts.getValue(ig.id)
        val token = account.token!!
        val caption = post.textFor(ig)
        val items = post.media.map(store.db.media::getValue)

        suspend fun make(vararg f: Pair<String, String?>) = Web.call(ig, "POST", "${Endpoints.graph}/${account.igId}/media", Web.form(*f, "access_token" to token))

        suspend fun container(m: MediaItem, child: Boolean): String {
            val extra = if (child) "is_carousel_item" to "true" else "caption" to caption
            if (!m.isVideo) {
                val images = get(ig, hiddenPhoto(ig, m), "fields" to "images", "access_token" to token)["images"] as? JsonArray
                val best = images?.maxByOrNull { it.at("width").text?.toIntOrNull() ?: 0 } ?: throw PublishError("Instagram couldn't load the photo.", retry = true)
                return make("image_url" to best.need("source"), extra).need("id")
            }
            val c = make("media_type" to if (child) "VIDEO" else "REELS", "upload_type" to "resumable", "share_to_feed" to if (child) null else "true", extra)
            val id = c.need("id")
            Web.call(ig, "POST", c["uri"].text ?: "${Endpoints.rupload}/ig-api-upload/v25.0/$id", fileOf(m), headers = mapOf("Authorization" to "OAuth $token", "offset" to "0", "file_size" to "${m.size}"))
            return id
        }

        suspend fun ready(id: String) {
            val until = Clock.now() + 15 * Clock.MINUTE
            while (Clock.now() < until) {
                val s = get(ig, id, "fields" to "status_code,status", "access_token" to token)
                when (s["status_code"].text) {
                    "FINISHED" -> return
                    "ERROR", "EXPIRED" -> throw PublishError("Instagram couldn't process the file. ${s["status"].text.orEmpty()}".trim())
                }
                delay(Clock.poll)
            }
            throw PublishError("Instagram is taking too long to process the file.", retry = true)
        }

        val creation = if (items.size == 1) container(items[0], false) else {
            val children = items.map { container(it, true) }
            children.forEach { ready(it) }
            make("media_type" to "CAROUSEL", "caption" to caption, "children" to children.joinToString(",")).need("id")
        }
        ready(creation)
        val id = Web.call(ig, "POST", "${Endpoints.graph}/${account.igId}/media_publish", Web.form("creation_id" to creation, "access_token" to token), final = true).need("id")
        val link = try { get(ig, id, "fields" to "permalink", "access_token" to token)["permalink"].text } catch (_: PublishError) { null }
        return Published(id, link ?: "https://www.instagram.com/")
    }

    companion object {
        private suspend fun get(p: Platform, path: String, vararg q: Pair<String, String>): JsonObject =
            Web.call(p, "GET", "${Endpoints.graph}/$path?" + q.joinToString("&") { (k, v) -> "$k=${v.encoded()}" })

        /** Swap the short token for a long one, then list the Pages it can post to. The app secret is used once and never saved. */
        suspend fun pagesFor(appId: String, appSecret: String, token: String): List<MetaPage> {
            val longer = get(Platform.Facebook, "oauth/access_token", "grant_type" to "fb_exchange_token", "client_id" to appId, "client_secret" to appSecret, "fb_exchange_token" to token).need("access_token")
            val r = get(Platform.Facebook, "me/accounts", "fields" to "id,name,access_token,instagram_business_account{id,username}", "limit" to "100", "access_token" to longer)
            val pages = (r["data"] as? JsonArray).orEmpty().map { g -> MetaPage(g.need("id"), g.need("name"), g.need("access_token"), g.at("instagram_business_account").at("id").text, g.at("instagram_business_account").at("username").text) }
            return pages.ifEmpty { throw PublishError("That token has no Facebook Pages. When you generate it, tick your Page in the Facebook window.") }
        }
    }
}
