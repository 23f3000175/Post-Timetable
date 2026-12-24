package posttimetable.core

import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.EncodeDefault.Mode.ALWAYS
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.Transient
import kotlinx.serialization.json.Json

/**
 * A post's state on one platform.
 *
 * waiting: not sent yet. sending: going out now. handed: the platform's own scheduler has it.
 * toset: the user must put it in the platform's scheduler. remind: time to post it by hand.
 * missed: the phone was off or offline and the settings say to ask. failed, posted: finished.
 */
@Serializable
data class Target(
    @EncodeDefault(ALWAYS) var status: String = "waiting",
    var text: String? = null,
    var byHand: Boolean = false,
    var via: String? = null,
    var beyond: String? = null,
    var beyondPick: String? = null,

    // YouTube only
    var title: String? = null,
    var tags: String? = null,
    var category: String? = null,
    var privacy: String? = null,
    var kids: Boolean = false,

    var attempts: Int = 0,
    var nextTry: Long = 0,
    var error: String? = null,
    var asap: Boolean = false,
    var held: Boolean = false,
    var manual: Boolean = false,
    var moved: Boolean = false,
    var quiet: Boolean = false,
    var assumed: Boolean = false,
    var stale: Boolean = false,
    var redo: Boolean = false,
    var video: Boolean = false,
    var editedAt: Long = 0,
    var postedAt: Long = 0,
    var remoteId: String? = null,
    var url: String? = null,
) {
    val visibility get() = privacy ?: "public"
    val isPosted get() = status == "posted"

    /** The platform holds a copy that this app put there. */
    val isHeld get() = !remoteId.isNullOrEmpty() && status != "posted"
}

@Serializable
data class Post(
    var id: String,
    var createdAt: Long = 0,
    @EncodeDefault(ALWAYS) var caption: String = "",
    @EncodeDefault(ALWAYS) var media: List<String> = emptyList(),
    @EncodeDefault(ALWAYS) var targets: Map<String, Target> = emptyMap(),
    @SerialName("when") var time: Long? = null,
    var draft: Boolean = false,
) {
    val at get() = time ?: 0
    val isDone get() = targets.isNotEmpty() && targets.values.all { it.isPosted }
    val isBusy get() = targets.values.any { it.status == "sending" }

    /** Platforms on this post, always in the same order. */
    fun ordered() = Platform.entries.mapNotNull { p -> targets[p.id]?.let { p to it } }
    fun textFor(p: Platform) = targets[p.id]?.text ?: caption

    /** A copy that later changes don't reach, for showing on screen. */
    fun snapshot() = copy(targets = targets.mapValues { it.value.copy() })
}

@Serializable
data class MediaItem(
    var id: String,
    var file: String,
    var name: String = "",
    var type: String,
    var kind: String = if (type.startsWith("video/")) "video" else "image",
    var size: Long = 0,
    var w: Int? = null,
    var h: Int? = null,
    var duration: Double? = null,
    var addedAt: Long = 0,
    var thumb: Boolean = false,

    /** Where the user's own file is, used in place. Without one, the app has a copy. */
    var path: String? = null,
    var mtime: Double = 0.0,
    var sig: String? = null,
    var missing: Boolean = false,
    var searched: Long = 0,
    var gone: Long = 0,
) {
    val isVideo get() = type.startsWith("video/")
}

@Serializable
data class Account(
    var label: String = "",
    var problem: String? = null,
    var connectedAt: Long = 0,
    var clientId: String? = null,
    var clientSecret: String? = null,
    var accessToken: String? = null,
    var refreshToken: String? = null,
    var expiresAt: Long = 0,
    var username: String? = null,
    var pageId: String? = null,
    var igId: String? = null,
    var token: String? = null,
)

@Serializable
data class Settings(
    @EncodeDefault(ALWAYS) var whenOffline: String = "send",
    @EncodeDefault(ALWAYS) var graceMinutes: Int = 120,
    @EncodeDefault(ALWAYS) var xLong: Boolean = false,
    @EncodeDefault(ALWAYS) var via: Map<String, String> = emptyMap(),
    @EncodeDefault(ALWAYS) var days: Map<String, Int> = emptyMap(),
    @EncodeDefault(ALWAYS) var beyond: String = "platform",
    @EncodeDefault(ALWAYS) var deleteAfterHours: Double? = null,
    @EncodeDefault(ALWAYS) var keepCopies: Boolean = false,
    @EncodeDefault(ALWAYS) var theme: String = "blossom",
)

@Serializable
data class Database(
    @EncodeDefault(ALWAYS) var posts: List<Post> = emptyList(),
    @EncodeDefault(ALWAYS) var media: Map<String, MediaItem> = emptyMap(),
    /** Kept in [vault] on disk. */
    @Transient var accounts: Map<String, Account> = emptyMap(),
    /** The accounts, encrypted. */
    var vault: String? = null,
    @EncodeDefault(ALWAYS) var settings: Settings = Settings(),
) {
    fun snapshot() = copy(posts = posts.map { it.snapshot() }, media = media.mapValues { it.value.copy() }, accounts = accounts.mapValues { it.value.copy() }, settings = settings.copy())
}

val json = Json { ignoreUnknownKeys = true; explicitNulls = false; prettyPrint = true }

/** Something the user can fix. The message is shown as it is. */
open class UserError(message: String, val busy: Boolean = false) : Exception(message) {
    override val message: String get() = super.message!!
}

/** A platform refused or couldn't be reached. Says whether trying again is safe. */
class PublishError(message: String, val retry: Boolean = false, val reconnect: Boolean = false, val live: Boolean = false) : UserError(message)

object Clock {
    /** Shortens waiting times in tests. Always 1 in the app. */
    var scale = 1.0
    var poll = 5000L
    const val MINUTE = 60_000L
    const val HOUR = 3_600_000L
    const val DAY = 86_400_000L
    fun now() = System.currentTimeMillis()
}
