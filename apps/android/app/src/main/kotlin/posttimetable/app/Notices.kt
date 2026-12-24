package posttimetable.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import posttimetable.core.Alert
import posttimetable.core.AlertKind
import posttimetable.core.AlertView

/** Shows the engine's alerts as notifications. */
class Notices(private val c: Context) : AlertView {
    private val manager = c.getSystemService(NotificationManager::class.java)
    init { channels(c) }

    override fun close(kind: AlertKind) = manager.cancel(FIRST + kind.ordinal)

    override fun show(alert: Alert) {
        val b = builder(c, ALERTS).setContentTitle(alert.title).setContentText(alert.body.lineSequence().first()).setStyle(Notification.BigTextStyle().bigText(alert.body))
            .setContentIntent(open(c)).setCategory(Notification.CATEGORY_REMINDER).setAutoCancel(alert.kind != AlertKind.Missed).setShowWhen(true)
        alert.action?.let { label ->
            val send = Intent(c, WakeReceiver::class.java).setAction(Wake.POST_LATE).putExtra("ids", alert.postIds.toTypedArray())
            b.addAction(Notification.Action.Builder(null, label, PendingIntent.getBroadcast(c, 1, send, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)).build())
            b.addAction(Notification.Action.Builder(null, "Choose", open(c)).build())
        }
        manager.notify(FIRST + alert.kind.ordinal, b.build())
    }

    fun test() = manager.notify(FIRST + 50, builder(c, ALERTS).setContentTitle("Alerts are working").setContentText("Late posts and reminders show up here.").setContentIntent(open(c)).setAutoCancel(true).build())

    companion object {
        const val WORKING = 1
        const val ALERTS = "alerts"
        private const val SENDING = "sending"
        private const val FIRST = 10

        fun channels(c: Context) = c.getSystemService(NotificationManager::class.java).createNotificationChannels(listOf(
            NotificationChannel(ALERTS, "Late posts and reminders", NotificationManager.IMPORTANCE_HIGH),
            NotificationChannel(SENDING, "While a post is being sent", NotificationManager.IMPORTANCE_LOW),
        ))
        private fun builder(c: Context, channel: String) = Notification.Builder(c, channel).setSmallIcon(R.drawable.note).setColor(0xFF35604F.toInt())
        private fun open(c: Context) = PendingIntent.getActivity(c, 0, Intent(c, MainActivity::class.java).putExtra("needs", true), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        fun working(c: Context, text: String): Notification { channels(c); return builder(c, SENDING).setContentTitle(text).setContentIntent(open(c)).setOngoing(true).setProgress(0, 0, true).build() }
    }
}
