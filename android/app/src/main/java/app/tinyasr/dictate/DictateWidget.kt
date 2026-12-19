package app.tinyasr.dictate

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.widget.RemoteViews

/**
 * One button on the home screen that starts dictation.
 *
 * It is a cold start: the app does not have to be running, and it does not have to have been
 * running since the phone booted. The tap is the user's, which is what lets the service open the
 * microphone on Android 14 - the same exemption the notification action uses.
 *
 * The button is the whole widget on purpose. A widget with a status line and a stop button would
 * need the app alive to keep it up to date, and the point of this one is that it works when the
 * app is not.
 */
class DictateWidget : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) {
            val views = RemoteViews(context.packageName, R.layout.widget_dictate)
            views.setOnClickPendingIntent(R.id.widget_dictate_button, TriggerNotification.startIntent(context))
            manager.updateAppWidget(id, views)
        }
    }

    override fun onEnabled(context: Context) {
        // The widget is the second door: the notification stays even when the widget is removed,
        // and it is the one that can be reached with a screen reader without finding an icon.
        TriggerNotification.showIdle(context)
    }
}
