package posttimetable.app

import android.app.Application
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import posttimetable.core.AlertKind
import posttimetable.core.Alerts
import posttimetable.core.Database
import posttimetable.core.Engine
import posttimetable.core.Store
import posttimetable.core.UserError
import posttimetable.core.Vault

class TimetableApp : Application() {
    /** Made on first use, which can also be an alarm while the app is closed. */
    val host by lazy { Host(this) }
}
val Context.host get() = (applicationContext as TimetableApp).host

/** Keeps the one engine of this app and connects it to Android. Used only from the main thread. */
class Host(val app: Context) {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate + CoroutineExceptionHandler { _, e -> Log.e("PostTimetable", "Unexpected", e) })
    val files = UriFiles(app)
    val engine: Engine
    private val notices = Notices(app)
    private val memory = app.getSharedPreferences("state", Context.MODE_PRIVATE)
    private val alerts: Alerts

    /** What the screens show. Replaced after every change. */
    var db by mutableStateOf(Database())
        private set
    var offline by mutableStateOf(false)
        private set
    /** Counts how often the app looked at the clock, so screens can refresh what depends on it. */
    var ticks by mutableIntStateOf(0)
        private set
    var visible = false
    /** Keeps the app awake while the user signs in in the browser. */
    var signingIn by mutableStateOf(false)

    init {
        val store = Store(File(app.filesDir, "timetable"), KeystoreVault(), files)
        engine = Engine(store, scope)
        alerts = Alerts(engine, notices, known()) { k -> memory.edit().apply { for ((kind, ids) in k) putStringSet(kind.name, ids) }.apply() }
        store.changed = ::refresh
        engine.ticked = ::ticked
        engine.start()
        app.getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = changedNetwork()
            override fun onLost(network: Network) = changedNetwork()
        })
    }

    private fun known() = AlertKind.entries.associateWith { memory.getStringSet(it.name, null)?.toSet().orEmpty() }
    private fun changedNetwork() { scope.launch(Dispatchers.Main) { if (engine.wantsInternet()) wake() } }
    private fun refresh() { db = engine.db.snapshot(); offline = engine.net.isOffline }

    private fun ticked() {
        alerts.update()
        offline = engine.net.isOffline
        ticks++
        Wake.plan(app, engine)
        if (engine.isWorking() || signingIn) SendService.start(app)
    }

    /** Something may be due: an alarm went off, the phone started, or the connection changed. */
    fun wake() { engine.net.forget(); engine.tick(); engine.housekeeping() }

    /** After a restart Android has dropped all notifications, so show them again. */
    fun forgetNotices() = memory.edit().clear().apply()
}

/** Encrypts the sign-ins with a key that never leaves this phone's secure storage. */
class KeystoreVault : Vault {
    private val name = "accounts"
    private fun key(): SecretKey {
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (keys.getKey(name, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
            init(KeyGenParameterSpec.Builder(name, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build())
            generateKey()
        }
    }

    override fun lock(plain: String): String = try {
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key()) }
        Base64.encodeToString(c.iv + c.doFinal(plain.toByteArray()), Base64.NO_WRAP)
    } catch (e: GeneralSecurityException) { throw UserError("This phone's secure storage isn't answering, so nothing was saved. Restart the phone and try again.") }

    override fun unlock(locked: String): String? = try {
        val b = Base64.decode(locked, Base64.NO_WRAP)
        Cipher.getInstance("AES/GCM/NoPadding").run { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, b, 0, 12)); String(doFinal(b, 12, b.size - 12)) }
    } catch (_: GeneralSecurityException) { null } catch (_: IllegalArgumentException) { null }
}
