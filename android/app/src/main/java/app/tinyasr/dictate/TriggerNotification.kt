package app.tinyasr.dictate

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build

/**
 * The way into dictation when the app is not open.
 *
 * Android 14 forbids *creating* a microphone foreground service from the background, but a
 * notification action is a documented exemption: the tap is the user's, so the app gets a short
 * window in which it may start one. That is what makes this legal without asking for anything -
 * the notification is the permission.
 *
 * It also has to survive the phone: HyperOS kills background processes, and a notification whose
 * app is dead is still on screen, so a tap restarts the process and starts dictation from cold.
 * After a reboot the receiver below puts the notification back, because a reboot removes it and a
 * blind user has no way to discover that the way in has gone.
 */
object TriggerNotification {

    /** Posted when the app is ready but not listening, and taken away when it is. */
    private const val IDLE_ID = 41
    private const val CHANNEL = "dictate-trigger"

    fun startIntent(context: Context): PendingIntent {
        val intent = Intent(context, DictationService::class.java)
            .setAction(DictationService.ACTION_START)
        return PendingIntent.getForegroundService(
            context,
            3,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    private fun openIntent(context: Context): PendingIntent = PendingIntent.getActivity(
        context,
        4,
        Intent(context, MainActivity::class.java),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /**
     * Put the way in on the screen.
     *
     * Low importance and no sound: this is a door, not an event. The action carries the words
     * "Start dictation" rather than an icon, because a screen reader reads an action's label and
     * a bare icon has none.
     */
    fun showIdle(context: Context) {
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(
                    CHANNEL,
                    Strings.t("Dictation"),
                    NotificationManager.IMPORTANCE_LOW,
                ).apply {
                    setSound(null, null)
                    enableVibration(false)
                    setShowBadge(false)
                    description = Strings.t("Kept on the screen so dictation can be started without opening the app.")
                }
            )
        }
        val notification = Notification.Builder(context, CHANNEL)
            .setContentTitle(Strings.t("tinyasr dictate"))
            .setContentText(Strings.t("Ready. Start dictation from here, or open the app."))
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setContentIntent(openIntent(context))
            .addAction(
                Notification.Action.Builder(null, Strings.t("Start dictation"), startIntent(context)).build()
            )
            .build()
        manager.notify(IDLE_ID, notification)
    }

    /** Take the way in away while the microphone is open: the service has its own notification. */
    fun hideIdle(context: Context) {
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.cancel(IDLE_ID)
    }

    /**
     * Put the notification back after a reboot.
     *
     * Nothing is started here: a boot broadcast is not a user action, so starting the microphone
     * from it would be both illegal and rude. The notification only says the door is there.
     */
    class Boot : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == Intent.ACTION_BOOT_COMPLETED ||
                intent.action == Intent.ACTION_MY_PACKAGE_REPLACED
            ) {
                showIdle(context)
            }
        }
    }
}
