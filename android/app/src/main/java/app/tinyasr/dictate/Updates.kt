package app.tinyasr.dictate

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

/**
 * The releases page, and whether it holds something newer than this build.
 *
 * There is no store behind this app: an update is an APK on the releases page, and until now the
 * only way to learn that one existed was to be told. This asks GitHub once, when the screen opens,
 * and says nothing at all when the answer is "the same", "older", or "the network is not there" -
 * an update line that appeared because a request failed would be a lie, and a lie is worse than
 * silence here.
 */
object Updates {
    /** Where a person downloads the newest build. This is what the button opens. */
    const val PAGE = "https://github.com/makhlwf/tinyasr-dictate/releases/latest"

    private const val LATEST = "https://api.github.com/repos/makhlwf/tinyasr-dictate/releases/latest"

    /** The newest released version, when it is newer than [current]; otherwise nothing. */
    fun newerThan(current: String): String? {
        val tag = newestTag() ?: return null
        return if (isNewer(tag, current)) tag.trim().removePrefix("v") else null
    }

    private fun newestTag(): String? = try {
        val connection = URL(LATEST).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = 8_000
            connection.readTimeout = 8_000
            connection.setRequestProperty("Accept", "application/vnd.github+json")
            if (connection.responseCode == 200) {
                val body = connection.inputStream.bufferedReader().use { it.readText() }
                JSONObject(body).optString("tag_name").ifEmpty { null }
            } else {
                null
            }
        } finally {
            connection.disconnect()
        }
    } catch (_: Exception) {
        // Offline, blocked, rate-limited, or a reply that is not JSON: none of those are the
        // user's problem, and none of them mean there is an update.
        null
    }

    /**
     * Whether [candidate] is a later version than [current], compared number by number.
     *
     * Comparing the two as text would call 0.10.0 older than 0.9.0, which is the kind of update
     * notice that never appears again. A missing part counts as zero, so 0.4 and 0.4.0 are equal.
     */
    fun isNewer(candidate: String, current: String): Boolean {
        fun parts(text: String) =
            text.trim().removePrefix("v").split('.').mapNotNull { it.toIntOrNull() }

        val newer = parts(candidate)
        val older = parts(current)
        if (newer.isEmpty() || older.isEmpty()) return false
        for (index in 0 until maxOf(newer.size, older.size)) {
            val a = newer.getOrElse(index) { 0 }
            val b = older.getOrElse(index) { 0 }
            if (a != b) return a > b
        }
        return false
    }
}
