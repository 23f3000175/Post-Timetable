package posttimetable.app

import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import posttimetable.core.Clock
import posttimetable.core.Engine

/** Makes sure Android starts the app again when it next has something to do. */
object Wake {
    private const val ONLINE = 1
    private const val QUARTER = 15 * Clock.MINUTE
    const val POST_LATE = "posttimetable.POST_LATE"
    private var planned = -1L
    private var tries = 0

    private fun intent(c: Context) = PendingIntent.getBroadcast(c, 0, Intent(c, WakeReceiver::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    fun plan(c: Context, engine: Engine) {
        val held = engine.net.isOffline && engine.wantsInternet()
        // While a post is held, also look every quarter of an hour, in case Android misjudges the connection.
        val quarter = if (held) (Clock.now() / QUARTER + 1) * QUARTER else null
        val at = listOfNotNull(engine.nextWake(), quarter).minOrNull() ?: 0
        if (at != planned) { planned = at; if (at == 0L) c.getSystemService(AlarmManager::class.java).cancel(intent(c)) else set(c, at) }

        // Something is due but there's no internet: Android starts the app when the connection is back.
        val jobs = c.getSystemService(JobScheduler::class.java)
        if (held) {
            if (jobs.getPendingJob(ONLINE) == null) {
                val wait = longArrayOf(5_000, 30_000, 120_000, 300_000)[tries.coerceAtMost(3)]
                jobs.schedule(JobInfo.Builder(ONLINE, ComponentName(c, OnlineJob::class.java)).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setMinimumLatency(wait).setPersisted(true).build())
                tries++
            }
        } else { tries = 0; if (jobs.getPendingJob(ONLINE) != null) jobs.cancel(ONLINE) }
    }

    /** The alarm also works while the phone sleeps. */
    @SuppressLint("MissingPermission")
    private fun set(c: Context, at: Long) {
        val alarms = c.getSystemService(AlarmManager::class.java)
        if (exact(c)) alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent(c)) else alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent(c))
    }
    fun exact(c: Context) = Build.VERSION.SDK_INT < 31 || c.getSystemService(AlarmManager::class.java).canScheduleExactAlarms()

    /** Alarms are allowed to start a background upload; most other events aren't. */
    fun soon(c: Context) { planned = -1; set(c, Clock.now() + 1000) }

    /** The alarm went off, or Android dropped it. */
    fun used() { planned = -1 }
}

/** The next post is due, or the user pressed a button on a notification. */
class WakeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        Wake.used()
        val host = context.host
        if (intent.action == Wake.POST_LATE) host.engine.postLate(intent.getStringArrayExtra("ids").orEmpty().toList())
        host.wake()
    }
}

/** The phone started, the app was updated, or the clock was changed. */
class SystemReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        Wake.used()
        if (intent.action == Intent.ACTION_BOOT_COMPLETED) context.getSharedPreferences("state", Context.MODE_PRIVATE).edit().clear().commit()
        context.host.wake()
    }
}

/** The internet is back. */
class OnlineJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        host.wake()
        host.scope.launch { host.engine.net.check(); jobFinished(params, false); Wake.plan(this@OnlineJob, host.engine) }
        return true
    }
    override fun onStopJob(params: JobParameters) = false
}

/** Keeps the app running while something is being sent, even with the screen off. */
class SendService : Service() {
    private var loop: Job? = null
    private var lock: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val host = host
        val text = if (host.signingIn) "Waiting for you to sign in" else "Sending your post"
        val note: Notification = Notices.working(this, text)
        try {
            if (Build.VERSION.SDK_INT >= 29) startForeground(Notices.WORKING, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else startForeground(Notices.WORKING, note)
        } catch (e: IllegalStateException) {
            // Android 15 allows 6 hours of this a day. Sending carries on for as long as Android leaves the app running.
            Log.w("PostTimetable", "Not allowed to stay in the background: ${e.message}")
            stopSelf()
            return START_NOT_STICKY
        }
        if (loop?.isActive == true) return START_NOT_STICKY
        lock = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "PostTimetable:send").apply { setReferenceCounted(false); acquire(LIMIT) }
        loop = host.scope.launch {
            var idle = 0
            while (isActive) {
                delay(3000)
                if (!host.visible) host.engine.tick()
                idle = if (host.engine.isWorking() || host.signingIn) 0 else idle + 1
                if (idle >= 2) break
            }
            stop()
        }
        return START_NOT_STICKY
    }

    private fun stop() { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf() }
    /** Android 15 ends this kind of work after 6 hours a day. The post is picked up again by an alarm. */
    override fun onTimeout(startId: Int, fgsType: Int) = stop()
    override fun onDestroy() { running = false; loop?.cancel(); lock?.release(); super.onDestroy() }

    companion object {
        private const val LIMIT = 6 * Clock.HOUR
        private var running = false
        fun start(c: Context) {
            if (running) return
            try { c.startForegroundService(Intent(c, SendService::class.java)); running = true }
            catch (e: IllegalStateException) {
                // Not allowed from here. An alarm is, so use one a second from now.
                Log.i("PostTimetable", "Starting through an alarm: ${e.message}")
                Wake.soon(c)
            }
        }
    }
}
