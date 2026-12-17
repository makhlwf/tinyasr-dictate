package app.tinyasr.dictate

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log

/**
 * Says so in the log when the main thread stops answering.
 *
 * A blocking call on the main thread does not throw and does not log anything: the window simply
 * stops repainting, and a screen reader user hears that as the app freezing. This posts a tick on
 * the main looper every [TICK_MS] and writes a line whenever a tick arrives more than
 * [BLOCKED_MS] late, so a freeze is a fact in logcat instead of a report from a user, and the
 * emulator run can fail on it.
 *
 * The tick is 100 ms and the threshold is 500 ms: a dropped frame is normal on a phone and must
 * not be reported, while half a second of an unresponsive window is not.
 */
object MainThreadWatchdog {
    private const val TAG = "tinyasr"
    private const val TICK_MS = 100L

    /** A tick later than this means the main thread was doing something it should not. */
    const val BLOCKED_MS = 500L

    private val handler = Handler(Looper.getMainLooper())
    private var last = 0L
    private var running = false

    private val tick = object : Runnable {
        override fun run() {
            val now = SystemClock.uptimeMillis()
            val gap = now - last
            if (gap > BLOCKED_MS) {
                Log.w(TAG, "main thread blocked for $gap ms")
            }
            last = now
            if (running) handler.postDelayed(this, TICK_MS)
        }
    }

    /** Call once, from the main thread. Calling it again does nothing. */
    fun start() {
        if (running) return
        running = true
        last = SystemClock.uptimeMillis()
        handler.postDelayed(tick, TICK_MS)
    }
}
