package app.tinyasr.dictate

import android.content.Context
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * The engine, as the app sees it: one poll loop, one state flow, and the actions the engine
 * asks for handed to whoever can carry them out.
 */
object Engine {
    data class State(
        val ready: Boolean = false,
        val listening: Boolean = false,
        val live: String = "",
        val status: String = "Starting",
        val error: String? = null,
        val transcript: String = "",
    )

    private val _state = MutableStateFlow(State())
    val state: StateFlow<State> = _state

    /** Set by the service: put text into the focused field of another app. */
    var insertText: (String) -> Boolean = { false }
    /** Set by the service: put text on the clipboard. */
    var copyText: (String) -> Unit = { }
    /** Set by the service: a short tone or vibration. */
    var tone: (String) -> Unit = { }

    private var pollJob: Job? = null

    fun start(context: Context, scope: CoroutineScope, language: String = "") {
        if (pollJob != null) return
        val dataDir = File(context.filesDir, "tinyasr-dictate").apply { mkdirs() }
        val started = JSONObject(Native.nativeStart(dataDir.absolutePath, language))
        if (!started.optBoolean("ok")) {
            _state.value = _state.value.copy(
                status = "The engine did not start",
                error = started.optString("error", "unknown error"),
            )
            return
        }
        _state.value = _state.value.copy(ready = true, status = "Ready")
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
                "status" -> state = state.copy(status = event.optString("text"))
                "language" -> state = state.copy(status = "Language: ${event.optString("name")}")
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
                    if (!insertText(text)) copyText(text)
                }
                "clipboard" -> copyText(action.optString("text"))
                "tone" -> tone(action.optString("tone"))
                "note" -> state = state.copy(status = action.optString("text"))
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

    fun setForegroundOurs(ours: Boolean) {
        Native.nativeSetForegroundOurs(ours)
    }

    fun models(): List<JSONObject> {
        val reply = JSONObject(Native.nativeModels())
        val list = reply.optJSONArray("models") ?: return emptyList()
        return (0 until list.length()).map { list.getJSONObject(it) }
    }

    fun download(id: String): String = Native.nativeDownloadModel(id)

    fun settings(): JSONObject = JSONObject(Native.nativeSettings()).optJSONObject("settings") ?: JSONObject()

    fun setSetting(key: String, value: Any): JSONObject =
        JSONObject(Native.nativeSetSettings(JSONObject().put(key, value).toString()))

    fun transcribeFile(path: String, outPath: String): JSONObject =
        JSONObject(Native.nativeTranscribeFile(path, outPath))

    fun version(): String = JSONObject(Native.nativeVersion()).optString("version", "?")
}
