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
import androidx.compose.runtime.collectAsState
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
        Engine.start(this, androidx.lifecycle.lifecycleScope)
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
        Models(onDownload = { id -> scope.launch { download(id) } })

        Text(
            text = "Version ${Engine.version()}",
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.semantics { contentDescription = "Version ${Engine.version()}" },
        )
    }
}

@Composable
private fun Models(onDownload: (String) -> Unit) {
    val models = rememberModels()
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        models.forEach { model ->
            val id = model.optString("id")
            val installed = model.optBoolean("installed")
            val size = model.optInt("sizeMib")
            val languages = model.optJSONArray("languages")?.let { array ->
                (0 until array.length()).joinToString(", ") { array.optString(it) }
            } ?: ""
            OutlinedButton(
                onClick = { if (!installed) onDownload(id) },
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        contentDescription = if (installed) {
                            "$id model, $size mebibytes, installed"
                        } else {
                            "$id model, $size mebibytes, for $languages, not installed, download"
                        }
                    },
            ) {
                Text(if (installed) "$id (installed)" else "Download $id ($size MiB)")
            }
        }
    }
}

@Composable
private fun rememberModels(): List<JSONObject> {
    val state = androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(emptyList<JSONObject>()) }
    androidx.compose.runtime.LaunchedEffect(Unit) {
        state.value = withContext(Dispatchers.IO) { Engine.models() }
    }
    return state.value
}

private suspend fun download(id: String) {
    withContext(Dispatchers.IO) { Engine.download(id) }
}
