package app.tinyasr.dictate

import android.content.ComponentName
import android.content.Context
import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

/**
 * Whether the accessibility service that types into other apps is switched on.
 *
 * Android keeps the list of enabled services in a system setting, so this reads that string
 * rather than guessing: with the service off the words go to the clipboard instead, and the
 * screen has to say which of the two is going to happen before the user dictates.
 */
fun typingIntoOtherAppsIsOn(context: Context): Boolean {
    val enabled = Settings.Secure.getString(
        context.contentResolver,
        Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES,
    ) ?: return false
    val mine = ComponentName(context, InsertService::class.java)
    return enabled.split(':').any { ComponentName.unflattenFromString(it) == mine }
}

/**
 * The same question, asked again every time the app comes back to the front: the user grants
 * it in the system settings and returns, so the answer changes while this screen is alive.
 */
@Composable
fun rememberTypingIntoOtherApps(): Boolean {
    val context = LocalContext.current
    var on by remember { mutableStateOf(typingIntoOtherAppsIsOn(context)) }
    val owner = LocalLifecycleOwner.current
    DisposableEffect(owner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) on = typingIntoOtherAppsIsOn(context)
        }
        owner.lifecycle.addObserver(observer)
        onDispose { owner.lifecycle.removeObserver(observer) }
    }
    return on
}
