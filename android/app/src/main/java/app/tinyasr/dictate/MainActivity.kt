package app.tinyasr.dictate

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.CoroutineScope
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
        // The way in is on the screen from the moment the app is first opened, and stays there
        // until the microphone is open. Opening the app is not listening: the notification says so.
        if (!Engine.state.value.listening) {
            TriggerNotification.showIdle(this)
        }
        setContent {
            MaterialTheme(colorScheme = DarkColors) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    Screen(
                        onStart = {
                            Engine.backgroundWanted = true
                            startService(Intent(this, DictationService::class.java))
                        },
                        onStop = {
                            Engine.backgroundWanted = false
                            startService(
                                Intent(this, DictationService::class.java)
                                    .setAction(DictationService.ACTION_STOP)
                            )
                        },
                        onAccessibility = {
                            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
                        },
                        onOpenRelease = {
                            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(Updates.PAGE)))
                        },
                        onToggle = {
                            // The microphone belongs to the service, so a session that starts
                            // without the service hears nothing at all. This screen used to do
                            // exactly that: "Start listening" began a session with no recorder
                            // behind it, and the engine could only report that nothing was heard.
                            if (Engine.state.value.listening) {
                                Engine.toggle()
                                if (!Engine.backgroundWanted) {
                                    stopService(Intent(this, DictationService::class.java))
                                }
                            } else {
                                startService(Intent(this, DictationService::class.java))
                                Engine.toggle()
                            }
                        },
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
    onOpenRelease: () -> Unit,
) {
    val state by Engine.state.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    // The accessibility service is granted in the system settings and the user comes back, so
    // this is asked again on every resume rather than once at start.
    val typingOn = rememberTypingIntoOtherApps()
    // The model list lives here now: the getting-started list needs to know whether anything
    // is installed, and the Models section needs the same list to draw its rows.
    var models by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var settings by remember { mutableStateOf(JSONObject()) }
    var page by remember { mutableStateOf(Page.Main) }
    var reload by remember { mutableIntStateOf(0) }
    // The newest release, when it is newer than this build. Asked once per opening, off the main
    // thread, and nothing is drawn unless there really is something to install.
    var newerVersion by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        newerVersion = withContext(Dispatchers.IO) { Updates.newerThan(Engine.version()) }
    }
    LaunchedEffect(reload) {
        models = withContext(Dispatchers.IO) { Engine.models() }
        settings = withContext(Dispatchers.IO) { Engine.settings() }
    }
    val anyModelInstalled = models.any { it.optBoolean("installed") }
    val currentLanguage = settings.optString("language", "")
    val autoLanguage = settings.optBoolean("auto_language", false)
    // One place that writes a setting and reads the settings back, so the screen always shows
    // what the engine stored rather than what the tap assumed.
    fun change(key: String, value: Any) {
        scope.launch {
            withContext(Dispatchers.IO) { Engine.setSetting(key, value) }
            settings = withContext(Dispatchers.IO) { Engine.settings() }
        }
    }
    val scroll = rememberScrollState()
    // Each screen starts at its top: coming back from the model list to the middle of the
    // dictation screen would hide the status line a screen reader reads first.
    LaunchedEffect(page) { scroll.scrollTo(0) }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(scroll)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (page == Page.Models) {
            ModelsPage(
                models = models,
                current = currentLanguage,
                auto = autoLanguage,
                onBack = { page = Page.Main },
                onChoose = { id -> change("language", id) },
                onAuto = { on -> change("auto_language", on) },
                onInstalled = { reload++ },
                onDownload = { id -> Engine.download(id) },
            )
            return@Column
        }

        // What the app is doing, then the one thing it is for. A screen reader reads the status
        // first and the button second, and both are the only things on the screen that carry
        // weight; everything below is a quieter, named section.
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
                .heightIn(min = 80.dp)
                .semantics {
                    contentDescription =
                        if (state.listening) {
                            Strings.t("Stop listening and transcribe")
                        } else {
                            Strings.t("Start listening")
                        }
                },
        ) {
            Text(
                text = if (state.listening) {
                    Strings.t("Stop listening")
                } else {
                    Strings.t("Start listening")
                },
                style = MaterialTheme.typography.headlineSmall,
            )
        }

        // What was just dictated, where the person who dictated it can hear it read back. Without
        // it the words go somewhere else and the screen says nothing about what it heard.
        if (state.transcript.isNotEmpty()) {
            Text(
                text = state.transcript,
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        liveRegion = LiveRegionMode.Polite
                        contentDescription = Strings.t("Last dictation: %s", state.transcript)
                    },
            )
        }

        if (state.listening || state.live.isNotEmpty()) {
            Text(
                text = state.live,
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        liveRegion = LiveRegionMode.Polite
                        contentDescription = Strings.t("Live text: %s", state.live)
                    },
            )
        }

        // Two steps, each one a state the app can see for itself, so the list finishes when the
        // app is ready rather than when the user says it is. One line each, and it goes away.
        if (!typingOn || !anyModelInstalled) {
            Section(Strings.t("Getting started"))
            Step(
                Strings.t("Allow typing into other apps"),
                typingOn,
            )
            Step(
                Strings.t("Download a language model"),
                anyModelInstalled,
            )
        }

        Section(Strings.t("Language and models"))
        Text(
            text = listeningLine(models, currentLanguage, autoLanguage),
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        OutlinedButton(
            onClick = { page = Page.Models },
            modifier = Modifier
                .fillMaxWidth()
                .semantics {
                    contentDescription = Strings.t("Choose the language and model")
                },
        ) { Text(Strings.t("Choose the language and model")) }

        Section(Strings.t("Where the words go"))
        SwitchRow(
            label = Strings.t("Type the text into the focused field"),
            checked = settings.optBoolean("insert_into_focused", true),
            onChange = { change("insert_into_focused", it) },
        )
        SwitchRow(
            label = Strings.t("Also copy it to the clipboard"),
            checked = settings.optBoolean("copy_also", true),
            onChange = { change("copy_also", it) },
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
        }
        Explained(
            topic = Strings.t("typing into other apps"),
            more = Strings.t(
                "Android only lets an app put text into another app's text field through an accessibility service. This one types what you dictated and nothing else: it does not read the screen and it sends nothing anywhere. In the accessibility list, find tinyasr-dictate and turn it on, then come back to this screen."
            ),
        )

        Section(Strings.t("Behaviour"))
        SwitchRow(
            label = Strings.t("Add paragraphs and line breaks"),
            checked = settings.optBoolean("paragraphs", true),
            onChange = { change("paragraphs", it) },
        )
        SwitchRow(
            label = Strings.t("Play a tone when listening starts and stops"),
            checked = settings.optBoolean("sounds", true),
            onChange = { change("sounds", it) },
        )

        Section(Strings.t("Background dictation"))
        Text(
            text = Strings.t("Keeps the microphone open when you switch apps or lock the screen."),
        )
        // One of the two, never both: a start and a stop side by side leaves a person guessing
        // which one is true now.
        if (state.background) {
            OutlinedButton(
                onClick = onStop,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        contentDescription = Strings.t("Stop the background dictation")
                    },
            ) { Text(Strings.t("Stop background dictation")) }
        } else {
            OutlinedButton(
                onClick = onStart,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        contentDescription = Strings.t("Keep dictation running in the background")
                    },
            ) { Text(Strings.t("Dictate in the background")) }
        }
        Explained(
            topic = Strings.t("dictating in the background"),
            more = Strings.t(
                "Keep dictation running in the background, so the microphone stays open when you switch to another app or lock the screen. The notification says it is running, and stopping it closes the microphone."
            ),
        )

        Section(Strings.t("Help"))
        LogSection(scope = scope)

        Text(
            text = Strings.t("Version %s", Engine.version()),
            style = MaterialTheme.typography.bodySmall,
        )
        newerVersion?.let { version ->
            Text(
                text = Strings.t("Version %s is available.", version),
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
            OutlinedButton(onClick = onOpenRelease) {
                Text(Strings.t("Open the download page"))
            }
        }
    }
}

/** Which of the two screens is showing: the dictation screen, or the language and model list. */
private enum class Page { Main, Models }

/** A section heading: the only thing that is bigger than the rows under it. */
@Composable
private fun Section(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleSmall,
        modifier = Modifier
            .padding(top = 8.dp)
            .semantics { heading() },
    )
}

/** One line of a checklist, said as done or not done rather than shown as a tick. */
@Composable
private fun Step(label: String, done: Boolean) {
    Text(
        text = Strings.t("%s: %s", label, if (done) Strings.t("done") else Strings.t("not done yet")),
        style = MaterialTheme.typography.bodyMedium,
    )
}

/**
 * One line, and the paragraph behind it only when it is asked for.
 *
 * The explanation has to be there for the person who needs it and must not be in the way of the
 * person who does not: a screen reader user hears one line per section instead of a wall, and
 * one extra stop opens the rest.
 */
@Composable
private fun Explained(topic: String, more: String) {
    var open by remember { mutableStateOf(false) }
    // The topic is in the name, not just in the visible words: two links both called "Learn more"
    // are two stops a screen reader user cannot tell apart, the same defect as eight buttons all
    // called "Download".
    TextButton(
        onClick = { open = !open },
        modifier = Modifier.semantics {
            contentDescription = if (open) {
                Strings.t("Show less about %s", topic)
            } else {
                Strings.t("Learn more about %s", topic)
            }
        },
    ) { Text(if (open) Strings.t("Show less") else Strings.t("Learn more")) }
    if (open) {
        Text(text = more, style = MaterialTheme.typography.bodyMedium)
    }
}

/** The language, the spoken-language switch and every model, on their own screen. */
@Composable
private fun ModelsPage(
    models: List<JSONObject>,
    current: String,
    auto: Boolean,
    onBack: () -> Unit,
    onChoose: (String) -> Unit,
    onAuto: (Boolean) -> Unit,
    onInstalled: () -> Unit,
    onDownload: suspend (String) -> JSONObject,
) {
    Text(
        text = Strings.t("Language and models"),
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.semantics { heading() },
    )
    OutlinedButton(
        onClick = onBack,
        modifier = Modifier
            .fillMaxWidth()
            .semantics { contentDescription = Strings.t("Back to the main screen") },
    ) { Text(Strings.t("Back to the main screen")) }
    Language(
        models = models,
        current = current,
        auto = auto,
        onChoose = onChoose,
        onAuto = onAuto,
    )
    Text(
        text = Strings.t("Models"),
        style = MaterialTheme.typography.titleSmall,
        modifier = Modifier.semantics { heading() },
    )
    Models(
        models = models,
        current = current,
        onInstalled = onInstalled,
        onUse = onChoose,
        onDownload = onDownload,
    )
}

@Composable
private fun Models(
    models: List<JSONObject>,
    current: String,
    onInstalled: () -> Unit,
    onUse: (String) -> Unit,
    onDownload: suspend (String) -> JSONObject,
) {
    val scope = rememberCoroutineScope()
    val states = remember { mutableStateMapOf<String, RowState>() }
    val progress by Engine.progress.collectAsStateWithLifecycle()
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        models.forEach { model ->
            val id = model.optString("id")
            // The language names come from the same catalogue the desktop list uses.
            val name = modelName(model)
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
            if (installed && id == current) {
                Text(
                    text = Strings.t("In use"),
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.semantics {
                        contentDescription = Strings.t("%s is the language in use", name)
                    },
                )
            } else if (installed) {
                // Picking a model is picking its language: one language is listened to at a
                // time, so an installed row that is not the one in use offers to become it.
                OutlinedButton(
                    onClick = { onUse(id) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics {
                            contentDescription = Strings.t("Use %s", name)
                        },
                ) { Text(Strings.t("Use this language")) }
            } else {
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
                    // Every row's button says the same word, so a screen reader user hears a
                    // column of identical "Download" buttons and cannot tell which model is
                    // which. The model's own name goes in front of it.
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { contentDescription = Strings.t("Download %s", name) },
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

/**
 * The settings that change how dictation behaves, each one a switch that is also a whole row.
 *
 * The row is the control, not just the switch at its end: a row that can be toggled is one
 * focus stop for TalkBack, it announces its label and its state together, and it can be
 * reached by swiping rather than by hunting for a small target on the right.
 */
@Composable
private fun SettingsSection(settings: JSONObject, onChange: (String, Any) -> Unit) {
    Text(
        text = Strings.t("Settings"),
        style = MaterialTheme.typography.titleSmall,
        modifier = Modifier.semantics { heading() },
    )
    SwitchRow(
        label = Strings.t("Type the text into the focused field"),
        checked = settings.optBoolean("insert_into_focused", true),
        onChange = { onChange("insert_into_focused", it) },
    )
    SwitchRow(
        label = Strings.t("Also copy it to the clipboard"),
        checked = settings.optBoolean("copy_also", true),
        onChange = { onChange("copy_also", it) },
    )
    SwitchRow(
        label = Strings.t("Add paragraphs and line breaks"),
        checked = settings.optBoolean("paragraphs", true),
        onChange = { onChange("paragraphs", it) },
    )
    SwitchRow(
        label = Strings.t("Play a tone when listening starts and stops"),
        checked = settings.optBoolean("sounds", true),
        onChange = { onChange("sounds", it) },
    )
}

@Composable
private fun SwitchRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
            .padding(vertical = 8.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        // The label takes the room the switch does not need, so a long one wraps onto a second
        // line instead of being cut off by the switch: at font scale 1.0 "Type the text into the
        // focused field" ran under the thumb, which is a clipped word to anyone reading it.
        Text(
            text = label,
            modifier = Modifier
                .weight(1f)
                .padding(end = 12.dp),
        )
        Switch(checked = checked, onCheckedChange = null)
    }
}

/**
 * What the engine has been doing, as the phone can show it.
 *
 * The log is a file next to the settings, which is no use to someone holding a phone: this
 * reads its tail and shows it, so a failure can be described without a cable.
 */
@Composable
private fun LogSection(scope: CoroutineScope) {
    var open by remember { mutableStateOf(false) }
    var lines by remember { mutableStateOf<List<String>>(emptyList()) }
    Text(
        text = Strings.t("Log"),
        style = MaterialTheme.typography.titleSmall,
        modifier = Modifier.semantics { heading() },
    )
    OutlinedButton(
        onClick = {
            open = !open
            if (open) {
                scope.launch {
                    lines = withContext(Dispatchers.IO) { Engine.log(60) }
                }
            }
        },
        modifier = Modifier.fillMaxWidth(),
    ) { Text(if (open) Strings.t("Hide the log") else Strings.t("Show the log")) }
    if (open) {
        OutlinedButton(
            onClick = {
                scope.launch {
                    lines = withContext(Dispatchers.IO) { Engine.log(60) }
                }
            },
            modifier = Modifier.fillMaxWidth(),
        ) { Text(Strings.t("Read the log again")) }
        if (lines.isEmpty()) {
            Text(Strings.t("The log is empty."))
        } else {
            lines.forEach { line -> Text(text = line, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/**
 * The language to listen in, and whether to follow the language being spoken.
 *
 * The list is every language the catalogue carries, each named in its own language, and the
 * rows are plain buttons rather than a dropdown: a dropdown on a phone is a popup that a
 * screen reader has to find, while a list of buttons is one swipe per language and always in
 * the same place.
 */
@Composable
private fun Language(
    models: List<JSONObject>,
    current: String,
    auto: Boolean,
    onChoose: (String) -> Unit,
    onAuto: (Boolean) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Text(
        text = Strings.t("Language"),
        style = MaterialTheme.typography.titleSmall,
        modifier = Modifier.semantics { heading() },
    )
    Text(
        text = listeningLine(models, current, auto),
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
    OutlinedButton(
        onClick = { open = !open },
        modifier = Modifier
            .fillMaxWidth()
            .semantics {
                contentDescription = if (open) {
                    Strings.t("Hide the language list")
                } else {
                    Strings.t("Choose the language")
                }
            },
    ) {
        Text(if (open) Strings.t("Hide the language list") else Strings.t("Choose the language"))
    }
    if (open) {
        models.forEach { model ->
            val id = model.optString("id")
            val label = modelName(model)
            val installed = model.optBoolean("installed")
            val spoken = when {
                id == current -> Strings.t("%s, in use", label)
                installed -> Strings.t("%s, installed, not in use", label)
                else -> Strings.t("%s, not installed yet", label)
            }
            TextButton(
                onClick = {
                    onChoose(id)
                    open = false
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { contentDescription = spoken },
            ) { Text(spoken) }
        }
    }
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = Strings.t("Follow the language being spoken"),
            modifier = Modifier
                .weight(1f)
                .padding(end = 12.dp),
        )
        Switch(
            checked = auto,
            onCheckedChange = onAuto,
            modifier = Modifier.semantics {
                contentDescription = Strings.t("Follow the language being spoken")
            },
        )
    }
    Explained(
        topic = Strings.t("following the spoken language"),
        more = Strings.t(
            "With this on, the app notices when the language changes and switches to that model at the end of a sentence. Both models have to be downloaded."
        ),
    )
}

/**
 * The language's own name, or its English name when this phone cannot draw it.
 *
 * The emulator has no Ethiopic glyphs, so the Amharic name came out as empty boxes. A screen
 * reader still says it, but anyone looking at the screen sees a broken row, so a name the fonts
 * cannot draw is replaced by the English name the engine sends beside it.
 */
private fun modelName(model: JSONObject): String {
    val endonym = model.optString("name")
    val english = model.optString("english", endonym)
    return if (endonym.isEmpty() || hasGlyphs(endonym)) endonym else english
}

/**
 * What the app is listening in, as one true sentence.
 *
 * A model like "en-es-it-pt" reads four languages, so naming all four under "Listening language"
 * said the app was listening in four languages at once. With following off it listens in the one
 * the model is named after; with following on the sentence says what following does and which
 * languages it can switch between.
 */
private fun listeningLine(models: List<JSONObject>, current: String, auto: Boolean): String {
    if (current.isEmpty()) {
        return Strings.t("Listening language: none chosen yet")
    }
    val model = models.firstOrNull { it.optString("id") == current }
    val primary = model?.optString("primary").orEmpty().ifEmpty { current }
    val all = model?.optString("english").orEmpty().ifEmpty { primary }
    return if (auto) {
        Strings.t("Language follows what it hears, between: %s", drawable(all, primary))
    } else {
        Strings.t("Listening language: %s", drawable(primary, primary))
    }
}

/** A name the fonts can draw, or the English one when they cannot. */
private fun drawable(name: String, english: String): String =
    if (name.isEmpty() || hasGlyphs(name)) name else english

/** Whether the system fonts can draw every character of this text. */
private fun hasGlyphs(text: String): Boolean {
    // The isolate characters around a name are formatting, not glyphs, and asking the font about
    // them would answer no on every device.
    val plain = text.replace("\u2068", "").replace("\u2069", "")
    val paint = android.graphics.Paint()
    var index = 0
    while (index < plain.length) {
        val code = plain.codePointAt(index)
        if (!paint.hasGlyph(String(Character.toChars(code)))) return false
        index += Character.charCount(code)
    }
    return true
}

/// "30 megabytes": the spoken form. The visible detail line keeps the exact MiB.
private fun spokenSize(mib: Int): String = Strings.t("%s megabytes", mib.toString())

/** What one model's row is doing right now. */
private sealed interface RowState {
    data object Idle : RowState
    data class Downloading(val done: Long, val total: Long) : RowState
    data class Failed(val reason: String) : RowState
}
