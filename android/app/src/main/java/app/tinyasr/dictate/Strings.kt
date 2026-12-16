package app.tinyasr.dictate

import android.content.Context
import org.json.JSONObject
import java.util.Locale

/**
 * The app's own words, translated.
 *
 * The catalogs are the same gettext files the desktop build embeds: the build writes them into
 * assets/translations/<language>.json, one object per language mapping the English sentence to
 * its translation, so a translation added for the window reaches the phone without a second pass.
 *
 * Nothing is downloaded and nothing is parsed until the app starts. A language the build does not
 * ship falls back to English, and an untranslated sentence falls back to itself rather than to an
 * empty line a screen reader would read as nothing.
 */
object Strings {
    /** The language actually in use, after falling back. */
    var language: String = "en"
        private set

    private var table: JSONObject = JSONObject()

    fun load(context: Context) {
        language = pick(context)
        table = read(context, language) ?: JSONObject()
    }

    fun t(msgid: String): String = table.optString(msgid, msgid)

    /** A sentence with values in it, filled in the order the catalog puts its placeholders. */
    fun t(msgid: String, vararg values: String): String {
        var text = t(msgid)
        for (value in values) {
            val at = text.indexOf("%s")
            if (at < 0) break
            text = text.substring(0, at) + value + text.substring(at + 2)
        }
        return text
    }

    private fun pick(context: Context): String {
        val available = try {
            context.assets.list("translations")?.map { it.removeSuffix(".json") } ?: emptyList()
        } catch (e: Exception) {
            emptyList()
        }
        val chosen = context.getSharedPreferences("tinyasr", Context.MODE_PRIVATE)
            .getString("interface_language", "") ?: ""
        val system = Locale.getDefault()
        val candidates = buildList {
            if (chosen.isNotEmpty()) {
                add(chosen)
                add(chosen.substringBefore('-').substringBefore('_'))
            }
            add(system.toLanguageTag())
            add(system.language)
        }
        for (candidate in candidates) {
            val hit = available.firstOrNull {
                it.equals(candidate, ignoreCase = true) ||
                    it.replace('_', '-').equals(candidate.replace('_', '-'), ignoreCase = true)
            }
            if (hit != null) return hit
        }
        return "en"
    }

    private fun read(context: Context, language: String): JSONObject? = try {
        context.assets.open("translations/$language.json").bufferedReader().use {
            JSONObject(it.readText())
        }
    } catch (e: Exception) {
        null
    }
}
