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
        startForeground(NOTIFICATION_ID, notification("Listening"))
        startRecording()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        return START_STICKY
    }

    private fun startRecording() {
        if (recording != null) return
        // Lint is right to ask for this: without the permission the microphone throws, and a
        // background service that dies on start is worse than one that says what is wrong.
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
            != PackageManager.PERMISSION_GRANTED
        ) {
            notify("Microphone permission is off. Open the app and allow it, then start again.")
            return
        }
        recording = scope.launch {
            val rate = RATE
            val minimum = AudioRecord.getMinBufferSize(
                rate,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_FLOAT,
            )
            val bufferSize = maxOf(minimum, rate * 4)
            val recorder = try {
                AudioRecord(
                    MediaRecorder.AudioSource.VOICE_RECOGNITION,
                    rate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_FLOAT,
                    bufferSize,
                )
            } catch (error: SecurityException) {
                notify("The microphone could not be opened: ${error.message}")
                return@launch
            }
            record = recorder
            if (recorder.state != AudioRecord.STATE_INITIALIZED) {
                notify("The microphone could not be opened")
                return@launch
            }
            recorder.startRecording()
            val block = FloatArray(rate / 10) // 100 ms, the same block the engine expects
            while (true) {
                val read = recorder.read(block, 0, block.size, AudioRecord.READ_BLOCKING)
                if (read <= 0) continue
                Engine.pushAudio(if (read == block.size) block else block.copyOf(read), rate)
            }
        }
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
        manager.notify(NOTIFICATION_ID, notification(text))
    }

    private fun notification(text: String): Notification {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL, "Dictation", NotificationManager.IMPORTANCE_LOW)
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
            .setContentTitle(getString(R.string.app_name))
            .setContentText(text)
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setOngoing(true)
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, getString(R.string.stop), stop).build())
            .build()
    }

    override fun onDestroy() {
        recording?.cancel()
        record?.let {
            if (it.recordingState == AudioRecord.RECORDSTATE_RECORDING) it.stop()
            it.release()
        }
        record = null
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        const val ACTION_STOP = "app.tinyasr.dictate.STOP"
        private const val CHANNEL = "dictation"
        private const val NOTIFICATION_ID = 42
        private const val RATE = 16000
    }
}
