package app.tinyasr.dictate

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * The whole app, on one screen, built for TalkBack first: every control is a real focusable
 * button with a description, headings mark the sections, the live text is a polite live
 * region so TalkBack reads the new words without repeating the sentence, and the status is
 * its own focusable line that can be re-read at any time.
 */
/**
 * The app is dark, always: not the system scheme, not dynamic colour, no toggle anywhere.
 * These pairs are chosen for contrast rather than style, and each one clears 7:1 against the
 * background it sits on, which is what keeps the status line and error text readable.
 */
private val DarkColors = darkColorScheme(
    primary = Color(0xFF9FCBFF),
    onPrimary = Color(0xFF00325B),
    background = Color(0xFF121212),
    onBackground = Color(0xFFE6E6E6),
    surface = Color(0xFF1A1A1A),
    onSurface = Color(0xFFE6E6E6),
    surfaceVariant = Color(0xFF262626),
    onSurfaceVariant = Color(0xFFC6C6C6),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
)

class MainActivity : ComponentActivity() {

    private val askMicrophone =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (!granted) Engine.setForegroundOurs(false)
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Started before anything can block: from here on, half a second of an unresponsive
        // main thread is a line in logcat rather than a user saying the app froze.
        MainThreadWatchdog.start()
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
            != PackageManager.PERMISSION_GRANTED
        ) {
            askMicrophone.launch(Manifest.permission.RECORD_AUDIO)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS)
            != PackageManager.PERMISSION_GRANTED
        ) {
            askMicrophone.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        Engine.start(this, lifecycleScope)
        setContent {
            MaterialTheme(colorScheme = DarkColors) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    Screen(
                        onStart = { startService(Intent(this, DictationService::class.java)) },
                        onStop = {
                            startService(
                                Intent(this, DictationService::class.java)
                                    .setAction(DictationService.ACTION_STOP)
                            )
                        },
                        onAccessibility = {
                            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
                        },
                        onToggle = { Engine.toggle() },
                    )
                }
            }
        }
    }
}

@Composable
private fun Screen(
    onStart: () -> Unit,
    onStop: () -> Unit,
    onAccessibility: () -> Unit,
    onToggle: () -> Unit,
) {
    val state by Engine.state.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    // The accessibility service is granted in the system settings and the user comes back, so
    // this is asked again on every resume rather than once at start.
    val typingOn = rememberTypingIntoOtherApps()
    // The model list lives here now: the getting-started list needs to know whether anything
    // is installed, and the Models section needs the same list to draw its rows.
    var models by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var reload by remember { mutableIntStateOf(0) }
    LaunchedEffect(reload) {
        models = withContext(Dispatchers.IO) { Engine.models() }
    }
    val anyModelInstalled = models.any { it.optBoolean("installed") }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            text = state.status,
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.semantics {
                heading()
                contentDescription = Strings.t("Status: %s", state.status)
            },
        )

        state.error?.let { message ->
            Text(
                text = message,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.semantics {
                    liveRegion = LiveRegionMode.Assertive
                    contentDescription = Strings.t("Error: %s", message)
                },
            )
        }

        Button(
            onClick = onToggle,
            modifier = Modifier
                .fillMaxWidth()
                .semantics {
                    contentDescription =
                        if (state.listening) {
                            Strings.t("Stop listening and transcribe")
                        } else {
                            Strings.t("Start listening")
                        }
                },
        ) {
            Text(if (state.listening) Strings.t("Stop listening") else Strings.t("Start listening"))
        }

        Button(
            onClick = onStart,
            modifier = Modifier
                .fillMaxWidth()
                .semantics { contentDescription = Strings.t("Keep dictation running in the background") },
        ) { Text(Strings.t("Dictate in the background")) }

        OutlinedButton(
            onClick = onStop,
            modifier = Modifier
                .fillMaxWidth()
                .semantics { contentDescription = Strings.t("Stop the background dictation") },
        ) { Text(Strings.t("Stop background dictation")) }

        // Getting started: two steps, each one a state the app can see for itself, so the list
        // finishes when the app is ready rather than when the user says it is.
        if (!typingOn || !anyModelInstalled) {
            Text(
                text = Strings.t("Getting started"),
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text = Strings.t(
                    "Two steps and the app is ready. This list goes away when both are done."
                ),
            )
            Text(
                text = Strings.t(
                    "%s: %s",
                    Strings.t("Allow typing into other apps"),
                    if (typingOn) Strings.t("done") else Strings.t("not done yet"),
                ),
            )
            Text(
                text = Strings.t(
                    "%s: %s",
                    Strings.t("Download a language model"),
                    if (anyModelInstalled) Strings.t("done") else Strings.t("not done yet"),
                ),
            )
        }

        Text(
            text = Strings.t("Typing into other apps"),
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            text = Strings.t(
                "Android only lets an app put text into another app's text field through an accessibility service. tinyasr-dictate uses it to type what you dictated, and for nothing else: it does not read the screen, and it does not send anything anywhere. Without it the words go to the clipboard instead."
            ),
        )
        Text(
            text = if (typingOn) {
                Strings.t("Typing into other apps is on.")
            } else {
                Strings.t("Typing into other apps is off, so the words go to the clipboard.")
            },
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        if (!typingOn) {
            OutlinedButton(
                onClick = onAccessibility,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        contentDescription = Strings.t("Open the accessibility settings")
                    },
            ) { Text(Strings.t("Open the accessibility settings")) }
            Text(
                text = Strings.t(
                    "In that list, find tinyasr-dictate and turn it on, then come back to this screen."
                ),
            )
        }

        Text(
            text = Strings.t("What it hears, as you speak"),
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            text = state.live,
            modifier = Modifier
                .fillMaxWidth()
                .semantics {
                    liveRegion = LiveRegionMode.Polite
                    contentDescription = Strings.t("Live text: %s", state.live)
                },
        )

        Text(
            text = Strings.t("Models"),
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.semantics { heading() },
        )
        Models(models = models, onInstalled = { reload++ }, onDownload = { id -> Engine.download(id) })

        Text(
            text = Strings.t("Version %s", Engine.version()),
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.semantics { contentDescription = Strings.t("Version %s", Engine.version()) },
        )
    }
}

@Composable
private fun Models(
    models: List<JSONObject>,
    onInstalled: () -> Unit,
    onDownload: suspend (String) -> JSONObject,
) {
    val scope = rememberCoroutineScope()
    val states = remember { mutableStateMapOf<String, RowState>() }
    val progress by Engine.progress.collectAsStateWithLifecycle()
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        models.forEach { model ->
            val id = model.optString("id")
            // The language names come from the same catalogue the desktop list uses.
            val name = model.optString("name", id)
            val installed = model.optBoolean("installed")
            val size = model.optInt("sizeMib")
            val state = states[id]
            val percent = progress[id]?.let { (done, total) ->
                if (total > 0L) (done * 100L / total).toInt() else null
            }
            // One clean sentence per row, and the button says only what it does.
            val spoken = when {
                installed -> Strings.t("%s, %s, installed", name, spokenSize(size))
                state is RowState.Downloading -> percent?.let {
                    Strings.t("%s, downloading, %s percent", name, it.toString())
                } ?: Strings.t("%s, downloading", name)
                state is RowState.Failed ->
                    Strings.t("%s, download failed: %s", name, state.reason)
                else -> Strings.t("%s, %s, not installed", name, spokenSize(size))
            }
            Text(
                text = spoken,
                style = MaterialTheme.typography.bodyLarge,
                color = if (state is RowState.Failed) {
                    MaterialTheme.colorScheme.error
                } else {
                    MaterialTheme.colorScheme.onSurface
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        // Progress and failures are announced; a quiet row is just read when
                        // focus reaches it.
                        if (state is RowState.Failed) {
                            liveRegion = LiveRegionMode.Assertive
                        } else if (state is RowState.Downloading) {
                            liveRegion = LiveRegionMode.Polite
                        }
                    },
            )
            // The code, for transparency, kept out of speech so it is not read twice.
            Text(
                // The detail line under the row is read out too, so it says megabytes in words
                // rather than "MiB", which a screen reader spells out letter by letter.
                text = "$id - " + Strings.t("%s megabytes", size.toString()),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.clearAndSetSemantics {},
            )
            if (!installed) {
                OutlinedButton(
                    onClick = {
                        if (state is RowState.Downloading) return@OutlinedButton
                        states[id] = RowState.Downloading(0, 0)
                        scope.launch {
                            val reply = onDownload(id)
                            if (reply.optBoolean("ok")) {
                                states.remove(id)
                                onInstalled()
                            } else {
                                states[id] =
                                    RowState.Failed(reply.optString("error", "unknown error"))
                            }
                        }
                    },
                    // While the download runs the button says so and cannot be pressed again:
                    // a live Download button under a row that says it is downloading was one of
                    // the things that made the app look stuck. When it finishes the row becomes
                    // installed and this button is not drawn at all.
                    enabled = state !is RowState.Downloading,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        when {
                            state is RowState.Downloading -> percent?.let {
                                Strings.t("Downloading, %s percent", it.toString())
                            } ?: Strings.t("Downloading")
                            state is RowState.Failed -> Strings.t("Try again")
                            else -> Strings.t("Download")
                        }
                    )
                }
            }
        }
    }
}

/// "30 megabytes": the spoken form. The visible detail line keeps the exact MiB.
private fun spokenSize(mib: Int): String = Strings.t("%s megabytes", mib.toString())

/** What one model's row is doing right now. */
private sealed interface RowState {
    data object Idle : RowState
    data class Downloading(val done: Long, val total: Long) : RowState
    data class Failed(val reason: String) : RowState
}
