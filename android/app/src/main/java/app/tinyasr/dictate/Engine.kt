package app.tinyasr.dictate

import android.content.Context
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * The engine, as the app sees it: one poll loop, one state flow, and the actions the engine
 * asks for handed to whoever can carry them out.
 */
object Engine {
    private const val TAG = "tinyasr"

    data class State(
        val ready: Boolean = false,
        val listening: Boolean = false,
        val live: String = "",
        val status: String = "Starting",
        val error: String? = null,
        val transcript: String = "",
        /** Whether the microphone service is running, which is what the background buttons show. */
        val background: Boolean = false,
    )

    private val _state = MutableStateFlow(State())
    val state: StateFlow<State> = _state

    /** Set by the service: put text into the focused field of another app. */
    var insertText: (String) -> Boolean = { false }
    /** Set by the service: put text on the clipboard. */
    var copyText: (String) -> Unit = { }
    /** Set by the service: a short tone or vibration. */
    var tone: (String) -> Unit = { }
    /**
     * Set when the words belong to a caller rather than to the focused field: the phone's speech
     * recogniser and the selection-menu activity both take the transcript here and return true, so
     * it is not typed into whatever app happens to be in front.
     */
    var onTranscript: ((String) -> Boolean)? = null

    /** How far each model's download has got, in bytes: 0 of 0 means "not known yet". */
    private val _progress = MutableStateFlow<Map<String, Pair<Long, Long>>>(emptyMap())
    val progress: StateFlow<Map<String, Pair<Long, Long>>> = _progress

    /**
     * Whether the user asked for dictation to keep running while the app is not in front.
     *
     * The microphone belongs to the service, so a listening session without it hears nothing. The
     * main button starts the service to get a microphone; this flag decides whether stopping the
     * session closes it again or leaves it running for the notification to keep alive.
     */
    var backgroundWanted = false

    private var pollJob: Job? = null

    fun start(context: Context, scope: CoroutineScope, language: String = "") {
        if (pollJob != null) return
        Strings.load(context)
        val dataDir = File(context.filesDir, "tinyasr-dictate").apply { mkdirs() }
        val started = JSONObject(Native.nativeStart(dataDir.absolutePath, language))
        if (!started.optBoolean("ok")) {
            _state.value = _state.value.copy(
                status = Strings.t("The engine did not start"),
                error = started.optString("error", "unknown error"),
            )
            return
        }
        _state.value = _state.value.copy(ready = true, status = Strings.t("Ready"))
        pollJob = scope.launch(Dispatchers.Default) {
            while (true) {
                drain()
                delay(50)
            }
        }
    }

    private fun drain() {
        val reply = try {
            JSONObject(Native.nativePoll())
        } catch (e: Throwable) {
            _state.value = _state.value.copy(error = "the engine stopped answering: ${e.message}")
            return
        }
        if (!reply.optBoolean("ok")) return
        var state = _state.value
        val events = reply.optJSONArray("events") ?: JSONArray()
        for (i in 0 until events.length()) {
            val event = events.getJSONObject(i)
            when (event.optString("event")) {
                "listening" -> state = state.copy(listening = event.optBoolean("on"))
                "live" -> state = state.copy(live = event.optString("text"))
                "status" -> {
                    val text = event.optString("text")
                    val blamesTheMicrophone = text.startsWith("Nothing was heard") ||
                        text.startsWith("The microphone gave no audio")
                    state = if (blamesTheMicrophone && micFailure != null) {
                        state.copy(status = micFailure!!)
                    } else {
                        state.copy(status = text)
                    }
                }
                "language" -> state = state.copy(
                    status = Strings.t("Language: %s", event.optString("name")),
                )
                "error" -> state = state.copy(error = event.optString("text"))
                "transcript" -> state = state.copy(transcript = event.optString("text"))
            }
        }
        val actions = reply.optJSONArray("actions") ?: JSONArray()
        for (i in 0 until actions.length()) {
            val action = actions.getJSONObject(i)
            when (action.optString("do")) {
                "insert" -> {
                    val text = action.optString("text")
                    val taken = onTranscript?.invoke(text) ?: false
                    if (!taken && !insertText(text)) copyText(text)
                }
                "clipboard" -> copyText(action.optString("text"))
                "tone" -> tone(action.optString("tone"))
                "note" -> {
                    val text = action.optString("text")
                    // "download <id> <done>/<total>": the engine says how far a download has
                    // got. Those are machine words, so they are never shown: the row gets the
                    // numbers and the status line gets a sentence with a language name and
                    // megabytes in it.
                    val parts = text.split(' ')
                    if (parts.size == 3 && parts[0] == "download") {
                        val pair = parts[2].split('/')
                        val done = pair.getOrNull(0)?.toLongOrNull() ?: 0L
                        val total = pair.getOrNull(1)?.toLongOrNull() ?: 0L
                        _progress.value = _progress.value + (parts[1] to (done to total))
                        // The last note means the model is in place. The line must stop saying
                        // it is downloading then: TalkBack reads it first, and a line left on
                        // "Downloading" sounds like the download never finished.
                        val settled = total > 0 && done >= total
                        // MiB, the same unit the model row uses (its sizeMib): decimal megabytes
                        // made the status say 36 for a model the row calls 35.
                        state = state.copy(
                            status = if (settled) {
                                Strings.t(
                                    "%s, %s, installed",
                                    languageName(parts[1]),
                                    spokenSize(total / MEBIBYTE),
                                )
                            } else {
                                Strings.t(
                                    "Downloading %s, %s of %s megabytes",
                                    languageName(parts[1]),
                                    (done / MEBIBYTE).toString(),
                                    (total / MEBIBYTE).toString(),
                                )
                            },
                        )
                    } else {
                        state = state.copy(status = text)
                    }
                }
            }
        }
        _state.value = state
    }

    fun toggle() {
        Native.nativeToggle()
    }

    fun stop() {
        Native.nativeStop()
    }

    fun pushAudio(samples: FloatArray, rate: Int) {
        Native.nativePushAudio(samples, rate)
    }

    /** One line in the engine's log, for something the phone's own side saw. */
    fun note(text: String) {
        Native.nativeNote(text)
    }

    /**
     * A failure the phone's side has to show, not just log: a microphone that never opened
     * looks exactly like a quiet room from the engine's side, so the reason has to come from
     * here or the user is told nothing useful.
     */
    fun fail(text: String) {
        note(text)
        // One line, not two: the engine will also finish the session and say it heard nothing, and
        // two explanations for one failure leave the user to work out which one is true. This one
        // knows the cause, so it wins.
        micFailure = text
        _state.value = _state.value.copy(status = text, error = null)
    }

    fun clearError() {
        micFailure = null
        if (_state.value.error != null) {
            _state.value = _state.value.copy(error = null)
        }
    }

    /** The microphone service tells the screen whether it is running, so one button shows. */
    fun setBackground(on: Boolean) {
        _state.value = _state.value.copy(background = on)
    }

    /** The failure the phone's own side found, while it still applies to this session. */
    private var micFailure: String? = null

    fun setForegroundOurs(ours: Boolean) {
        Native.nativeSetForegroundOurs(ours)
    }

    fun models(): List<JSONObject> {
        val reply = JSONObject(Native.nativeModels())
        val list = reply.optJSONArray("models") ?: return emptyList()
        val models = (0 until list.length()).map { list.getJSONObject(it) }
        names = models.associate { it.optString("id") to it.optString("name") }
        return models
    }

    /** The language names of the catalogue, so a sentence can name a language and not a file. */
    private var names: Map<String, String> = emptyMap()

    private fun languageName(id: String): String = names[id] ?: id

    /**
     * Download and install one model, off the main thread.
     *
     * The call into the engine blocks for the whole download, tens of megabytes over whatever
     * connection the phone has. It used to be a plain function, and the one caller launched it
     * from a composition scope, which runs on the main thread: the window stopped repainting for
     * the length of the download, so the row never showed its progress and the app looked frozen.
     * Being a suspend function that switches to Dispatchers.IO here, rather than at each call
     * site, means no caller can get it wrong again.
     *
     * The reply is returned rather than thrown away: a failure here used to be silent, which
     * looked exactly like a tap that did nothing.
     */
    suspend fun download(id: String): JSONObject = withContext(Dispatchers.IO) {
        Log.i(TAG, "downloading model $id")
        val reply = try {
            JSONObject(Native.nativeDownloadModel(id))
        } catch (error: Throwable) {
            Log.e(TAG, "downloading $id threw", error)
            return@withContext JSONObject().put("ok", false).put("error", error.message ?: error.toString())
        }
        if (reply.optBoolean("ok")) {
            Log.i(TAG, "model $id is installed")
            _progress.value = _progress.value - id
            // The last progress note the engine sends is whatever byte count it reached, which can
            // be short of the total: the emulator run caught the row saying "installed" while the
            // status line still said "Downloading ... 32 of 35 megabytes". The row was right and
            // the line a screen reader reads first was stale, so the settled sentence is set here,
            // where the install is known to have finished, instead of waiting for a final note.
            val mib = models().firstOrNull { it.optString("id") == id }?.optInt("sizeMib", 0) ?: 0
            _state.value = _state.value.copy(
                status = Strings.t("%s, %s, installed", languageName(id), spokenSize(mib.toLong())),
            )
        } else {
            Log.e(TAG, "model $id did not download: ${reply.optString("error")}")
        }
        reply
    }

    fun settings(): JSONObject = JSONObject(Native.nativeSettings()).optJSONObject("settings") ?: JSONObject()

    fun setSetting(key: String, value: Any): JSONObject =
        JSONObject(Native.nativeSetSettings(JSONObject().put(key, value).toString()))

    fun transcribeFile(path: String, outPath: String): JSONObject =
        JSONObject(Native.nativeTranscribeFile(path, outPath))

    fun version(): String = JSONObject(Native.nativeVersion()).optString("version", "?")

    /** The last [lines] lines of the engine's log, oldest first, with the time of day on each. */
    fun log(lines: Int): List<String> {
        val reply = JSONObject(Native.nativeLog(lines))
        val array = reply.optJSONArray("lines") ?: return emptyList()
        return (0 until array.length()).map { array.getString(it) }
    }
}

/// Bytes in a mebibyte, which is the unit the catalogue calls megabytes everywhere else.
private const val MEBIBYTE = 1_048_576L

/// "35 megabytes": the spoken form of a size, the same words the model row uses.
private fun spokenSize(mib: Long): String = Strings.t("%s megabytes", mib.toString())
