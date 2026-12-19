package app.tinyasr.dictate

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper

/**
 * Dictate into the app you are already in, from its own selection menu.
 *
 * ACTION_PROCESS_TEXT is what a text field offers when text is selected: the person picks this
 * entry, speaks, and the transcript replaces the selection. No accessibility service is needed and
 * no keyboard is needed, so this keeps working when either of those is unavailable.
 *
 * There is no screen. The microphone notification is the sign that it is listening, and if nothing
 * is heard the activity closes and the app it came from is left exactly as it was - a silent
 * nothing is worse than no answer, so the notification has already said what is happening.
 */
class ProcessTextActivity : Activity() {

    private val timeout = Handler(Looper.getMainLooper())
    private val giveUp = Runnable { finishWith(null) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Engine.onTranscript = { text ->
            finishWith(text)
            true
        }
        startForegroundService(
            Intent(this, DictationService::class.java).setAction(DictationService.ACTION_START)
        )
        Engine.backgroundWanted = true
        // A selection menu that never closes would trap the person in an invisible activity.
        timeout.postDelayed(giveUp, LIMIT_MS)
    }

    private fun finishWith(text: String?) {
        // The engine hands the words over from its own thread, and an activity finishes on the main
        // one; without this the result would be set from the wrong thread.
        timeout.post {
            timeout.removeCallbacks(giveUp)
            Engine.onTranscript = null
            stopService(Intent(this, DictationService::class.java))
            if (text.isNullOrBlank()) {
                setResult(RESULT_CANCELED)
            } else {
                setResult(RESULT_OK, Intent().putExtra(Intent.EXTRA_PROCESS_TEXT, text))
            }
            finish()
        }
    }

    override fun onDestroy() {
        timeout.removeCallbacks(giveUp)
        Engine.onTranscript = null
        super.onDestroy()
    }

    private companion object {
        /** Two minutes: long enough to speak a paragraph, short enough not to strand anyone. */
        const val LIMIT_MS = 120_000L
    }
}
