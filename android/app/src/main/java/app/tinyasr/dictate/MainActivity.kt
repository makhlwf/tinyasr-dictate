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
import androidx.compose.ui.semantics.LiveRegionMode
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
class MainActivity : ComponentActivity() {

    private val askMicrophone =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (!granted) Engine.setForegroundOurs(false)
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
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
            MaterialTheme {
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
                contentDescription = "Status: ${state.status}"
            },
        )

        state.error?.let { message ->
            Text(
                text = message,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.semantics {
                    liveRegion = LiveRegionMode.Assertive
                    contentDescription = "Error: $message"
                },
            )
        }

        Button(
            onClick = onToggle,
            modifier = Modifier
                .fillMaxWidth()
                .semantics {
                    contentDescription =
                        if (state.listening) "Stop listening and transcribe" else "Start listening"
                },
        ) {
            Text(if (state.listening) "Stop listening" else "Start listening")
        }

        Button(
            onClick = onStart,
            modifier = Modifier
                .fillMaxWidth()
                .semantics { contentDescription = "Keep dictation running in the background" },
        ) { Text("Dictate in the background") }

        OutlinedButton(
            onClick = onStop,
            modifier = Modifier
                .fillMaxWidth()
                .semantics { contentDescription = "Stop the background dictation" },
        ) { Text("Stop background dictation") }

        OutlinedButton(
            onClick = onAccessibility,
            modifier = Modifier
                .fillMaxWidth()
                .semantics {
                    contentDescription =
                        "Open Accessibility settings so the words can be typed into other apps"
                },
        ) { Text("Allow typing into other apps") }

        Text(
            text = "What it hears, as you speak",
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            text = state.live,
            modifier = Modifier
                .fillMaxWidth()
                .semantics {
                    liveRegion = LiveRegionMode.Polite
                    contentDescription = "Live text: ${state.live}"
                },
        )

        Text(
            text = "Models",
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.semantics { heading() },
        )
        Models(onDownload = { id -> Engine.download(id) })

        Text(
            text = "Version ${Engine.version()}",
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.semantics { contentDescription = "Version ${Engine.version()}" },
        )
    }
}

@Composable
@Composable
private fun Models(onDownload: suspend (String) -> JSONObject) {
    val scope = rememberCoroutineScope()
    var models by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    val states = remember { mutableStateMapOf<String, RowState>() }
    var reload by remember { mutableIntStateOf(0) }
    val progress by Engine.progress.collectAsStateWithLifecycle()
    LaunchedEffect(reload) {
        models = withContext(Dispatchers.IO) { Engine.models() }
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        models.forEach { model ->
            val id = model.optString("id")
            // The language names, from the same catalogue the desktop list uses, with the
            // file's code kept in the line underneath.
            val name = model.optString("name", id)
            val installed = model.optBoolean("installed")
            val size = model.optInt("sizeMib")
            val state = states[id]
            val percent = progress[id]?.let { (done, total) ->
                if (total > 0L) (done * 100L / total).toInt() else null
            }
            val label = when {
                installed -> "$name, installed"
                state is RowState.Downloading ->
                    "$name, downloading" + (percent?.let { ", $it percent" } ?: "")
                state is RowState.Failed -> "$name, download failed"
                else -> "Download $name, $size mebibytes"
            }
            OutlinedButton(
                onClick = {
                    if (installed || state is RowState.Downloading) return@OutlinedButton
                    states[id] = RowState.Downloading(0, 0)
                    scope.launch {
                        val reply = onDownload(id)
                        if (reply.optBoolean("ok")) {
                            states.remove(id)
                            reload++
                        } else {
                            states[id] = RowState.Failed(reply.optString("error", "unknown error"))
                        }
                    }
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        contentDescription = when {
                            installed -> "$name, $id, $size mebibytes, installed"
                            state is RowState.Downloading -> "$name, downloading"
                            state is RowState.Failed -> "$name, download failed: ${state.reason}"
                            else -> "Download $name, $id, $size mebibytes"
                        }
                    },
            ) {
                Text(label)
            }
            // The code and, when something went wrong, the reason in plain words. A silent
            // failure here is what made a tap look like it did nothing.
            Text(
                text = if (state is RowState.Failed) {
                    "$id - $size MiB - ${state.reason}"
                } else {
                    "$id - $size MiB"
                },
                style = MaterialTheme.typography.bodySmall,
                color = if (state is RowState.Failed) {
                    MaterialTheme.colorScheme.error
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
                modifier = Modifier.semantics {
                    liveRegion = if (state is RowState.Failed) {
                        LiveRegionMode.Assertive
                    } else {
                        LiveRegionMode.Polite
                    }
                },
            )
        }
    }
}

/** What one model's row is doing right now. */
private sealed interface RowState {
    data object Idle : RowState
    data class Downloading(val done: Long, val total: Long) : RowState
    data class Failed(val reason: String) : RowState
}
