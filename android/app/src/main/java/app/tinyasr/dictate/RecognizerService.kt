package app.tinyasr.dictate

import android.app.Service
import android.content.Intent
import android.os.Bundle
import android.speech.RecognitionService
import android.speech.SpeechRecognizer
import android.util.Log

/**
 * The app as the phone's own voice input.
 *
 * Once this service is chosen in the phone's settings, any app that asks the system to recognise
 * speech - including keyboards whose microphone key uses the system recogniser - runs this engine.
 * There is no keyboard of our own here and no accessibility service involved, which matters: this
 * is the one route that keeps working when HyperOS turns the accessibility service off.
 *
 * It cannot type the result itself. The words go back to whoever asked, and that app decides what
 * to do with them; a dictation that lands in the app the person is already in is the caller's job,
 * not this service's.
 *
 * Every failure is reported as one of the recogniser's own error codes, because the caller decides
 * what to say about it, and a caller that gets no answer at all shows nothing.
 */
class RecognizerService : RecognitionService() {

    private var listener: Callback? = null

    override fun onCreate() {
        super.onCreate()
        Log.i(TAG, "the phone's speech recogniser is this app")
    }

    override fun onStartListening(intent: Intent?, recognitionListener: Callback) {
        listener = recognitionListener
        // The engine hands its final text here instead of typing it: the words belong to whoever
        // asked for them, and typing them into whatever field happens to be focused would put the
        // same sentence in two places.
        Engine.onTranscript = { text ->
            deliver(text)
            true
        }
        // The microphone belongs to the service, so the recogniser starts it. This runs inside a
        // call from another app, which is not the app's own background start: it is the caller's
        // foreground, and the service is allowed to open the microphone from it.
        startForegroundService(Intent(this, DictationService::class.java).setAction(DictationService.ACTION_START))
        Engine.backgroundWanted = true
    }

    private fun deliver(text: String) {
        val callback = listener ?: return
        if (text.isBlank()) {
            callback.error(SpeechRecognizer.ERROR_NO_MATCH)
            return
        }
        val results = Bundle()
        // The key is the one the caller reads, and it is SpeechRecognizer's constant: the
        // RecognitionService class in the SDK does not carry it.
        results.putStringArrayList(
            SpeechRecognizer.RESULTS_RECOGNITION,
            arrayListOf(text),
        )
        callback.results(results)
        callback.endOfSpeech()
    }

    override fun onStopListening(recognitionListener: Callback) {
        finish()
    }

    override fun onCancel(recognitionListener: Callback) {
        finish()
    }

    private fun finish() {
        Engine.onTranscript = null
        listener = null
        stopService(Intent(this, DictationService::class.java))
    }

    private companion object {
        const val TAG = "tinyasr-recognizer"
    }
}
