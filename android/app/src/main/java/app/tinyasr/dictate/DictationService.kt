package app.tinyasr.dictate

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.IBinder
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Keeps dictation alive while the app is not in front.
 *
 * The microphone is opened here and the blocks are pushed straight into the engine, which
 * does the resampling. A foreground service with the microphone type is what stops Android
 * from killing the recording when the screen locks or the user switches apps.
 */
class DictationService : Service() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private var recording: Job? = null
    private var record: AudioRecord? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        Engine.copyText = { text -> clipboard(text) }
        Engine.tone = { which -> tone(which) }
        Engine.start(this, scope)
        // Always true while this service runs, which is what the notification is for.
        startForeground(NOTIFICATION_ID, notification(Strings.t("The microphone is open.")))
        // The microphone is open, so the door that starts it is no longer the way in.
        TriggerNotification.hideIdle(this)
        Engine.setBackground(true)
        startRecording()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        // Starting the service again is how the app retries. The first attempt can find the
        // microphone permission still missing, and the user grants it afterwards; without this
        // the service kept running with no recorder at all, and every session after that heard
        // nothing while the screen said the microphone was fine.
        startRecording()
        return START_STICKY
    }

    /**
     * Open the microphone and keep handing what it hears to the engine.
     *
     * The configurations are tried in order and every failure is written to the engine's log,
     * because a recorder that quietly reads nothing is the worst kind: the app looks like it is
     * listening, the user speaks, and nothing is transcribed. VOICE_RECOGNITION with float
     * samples is what most phones take; the others are here for the phones that do not.
     */
    private fun startRecording() {
        if (recording != null) return
        recording = scope.launch {
            val opened = openRecorder() ?: return@launch
            val (recorder, encoding) = opened
            record = recorder
            Engine.clearError()
            recorder.startRecording()
            val block = FloatArray(RATE / 10) // 100 ms, the same block the engine expects
            val shorts = ShortArray(RATE / 10)
            var first = true
            while (true) {
                val read = if (encoding == AudioFormat.ENCODING_PCM_FLOAT) {
                    recorder.read(block, 0, block.size, AudioRecord.READ_BLOCKING)
                } else {
                    recorder.read(shorts, 0, shorts.size, AudioRecord.READ_BLOCKING)
                }
                if (read < 0) {
                    // -3 is a call that went wrong, -6 is a recorder that died: either way no
                    // more samples will arrive, so this says so instead of spinning on a read
                    // that keeps failing and leaving the engine to report silence.
                    //
                    // The code is for whoever reads the log. Read aloud on the screen it is a
                    // number the user cannot act on, so the screen gets the sentence and the log
                    // gets the number.
                    failed(
                        "The microphone stopped. Start dictation again.",
                        detail = "The microphone stopped: error $read. Start dictation again.",
                    )
                    break
                }
                if (read == 0) continue
                if (first) {
                    Engine.note("microphone: first block of $read samples")
                    first = false
                }
                Engine.pushAudio(
                    if (encoding == AudioFormat.ENCODING_PCM_FLOAT) {
                        if (read == block.size) block else block.copyOf(read)
                    } else {
                        FloatArray(read) { shorts[it] / 32768f }
                    },
                    RATE,
                )
            }
        }
    }

    /** A recorder that is actually initialized, or null after logging why none could be opened. */
    private fun openRecorder(): Pair<AudioRecord, Int>? {
        // The permission is checked here, where the microphone is opened, and not only where the
        // service is started: the service retries on every start, so the check has to be on the
        // path that actually touches AudioRecord. Without it the call throws, and a background
        // service that dies is worse than one that says what is wrong.
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
            != PackageManager.PERMISSION_GRANTED
        ) {
            failed("Microphone permission is off. Open the app and allow it, then start again.")
            return null
        }
        val attempts = listOf(
            MediaRecorder.AudioSource.VOICE_RECOGNITION to AudioFormat.ENCODING_PCM_FLOAT,
            MediaRecorder.AudioSource.MIC to AudioFormat.ENCODING_PCM_FLOAT,
            MediaRecorder.AudioSource.VOICE_RECOGNITION to AudioFormat.ENCODING_PCM_16BIT,
            MediaRecorder.AudioSource.MIC to AudioFormat.ENCODING_PCM_16BIT,
        )
        for ((source, encoding) in attempts) {
            val name = (if (source == MediaRecorder.AudioSource.MIC) "MIC" else "VOICE_RECOGNITION") +
                (if (encoding == AudioFormat.ENCODING_PCM_FLOAT) " float" else " 16-bit")
            val minimum = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, encoding)
            if (minimum <= 0) {
                Engine.note("microphone: $name refused, buffer size $minimum")
                continue
            }
            val recorder = try {
                AudioRecord(
                    source,
                    RATE,
                    AudioFormat.CHANNEL_IN_MONO,
                    encoding,
                    maxOf(minimum, RATE * 4),
                )
            } catch (error: Exception) {
                Engine.note("microphone: $name could not be made: ${error.message}")
                continue
            }
            if (recorder.state != AudioRecord.STATE_INITIALIZED) {
                Engine.note("microphone: $name came back uninitialized")
                recorder.release()
                continue
            }
            Engine.note("microphone: recording with $name at $RATE Hz")
            return recorder to encoding
        }
        failed("The microphone could not be opened at all. Check that no other app is using it.")
        return null
    }

    /** Something bad enough that dictation cannot work: into the log, the screen, and a notification. */
    /** [text] is what the screen and the notification say; [detail] is the log's version of it. */
    private fun failed(text: String, detail: String = text) {
        Engine.note("microphone: $detail")
        Engine.fail(text)
        notify(text)
    }

    private fun clipboard(text: String) {
        val manager = getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
        manager.setPrimaryClip(android.content.ClipData.newPlainText("transcript", text))
    }

    private fun tone(which: String) {
        val duration = if (which == "error") 300L else 90L
        val vibrator = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            (getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as android.os.VibratorManager).defaultVibrator
        } else {
            @Suppress("DEPRECATION")
            getSystemService(Context.VIBRATOR_SERVICE) as android.os.Vibrator
        }
        vibrator.vibrate(duration)
    }

    private fun notify(text: String) {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.notify(NOTIFICATION_ID, notification(text, Strings.t("Dictation problem")))
    }

    /**
     * The notification that has to exist while the microphone is open, kept as quiet as it can be.
     *
     * Android shows a notification for as long as a foreground service runs, and a screen reader
     * reads it out when it arrives. So it is silent (no sound, no vibration, no heads-up), its
     * title says on its own what it is, because "tinyasr dictate" alone means nothing read out of
     * the blue, and it carries one action, stop, which is the one thing a person who hears it may
     * want without going back to the app.
     */
    private fun notification(
        text: String,
        title: String = Strings.t("Microphone open"),
    ): Notification {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(
                    CHANNEL,
                    Strings.t("Dictation"),
                    NotificationManager.IMPORTANCE_LOW,
                ).apply {
                    setSound(null, null)
                    enableVibration(false)
                    setShowBadge(false)
                    description = Strings.t("Shown while the microphone is open.")
                }
            )
        }
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val stop = PendingIntent.getService(
            this,
            1,
            Intent(this, DictationService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, CHANNEL)
            .setContentTitle(title)
            .setContentText(text)
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setOngoing(true)
            // Silence comes from the channel above: no sound, no vibration, importance low, so
            // nothing plays and nothing pops up. Notification.Builder has no setSilent, which is
            // what the compiler said when I tried it.
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, Strings.t("Stop dictation"), stop).build())
            .build()
    }

    override fun onDestroy() {
        // Whatever ended the session, the way back in is put on the screen again: a phone that has
        // no notification and no app running is a phone where dictation cannot be started at all.
        TriggerNotification.showIdle(this)
        recording?.cancel()
        record?.let {
            if (it.recordingState == AudioRecord.RECORDSTATE_RECORDING) it.stop()
            it.release()
        }
        record = null
        Engine.setBackground(false)
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        const val ACTION_STOP = "app.tinyasr.dictate.STOP"

        /** A tap on the notification action or the widget. */
        const val ACTION_START = "app.tinyasr.dictate.START"
        private const val CHANNEL = "dictation"
        private const val NOTIFICATION_ID = 42
        private const val RATE = 16000
    }
}
