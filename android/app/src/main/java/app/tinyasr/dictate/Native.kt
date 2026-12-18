package app.tinyasr.dictate

/**
 * The whole Rust boundary, in one place.
 *
 * Every call takes and returns JSON, so a mistake here shows up as a JSON error from the
 * engine rather than as a crash inside the recogniser. The engine never calls back into
 * Kotlin: it queues what it wants done, and [Engine] drains that queue by polling.
 */
object Native {
    init {
        System.loadLibrary("tinyasr_dictate_android")
    }

    external fun nativeStart(dataDir: String, language: String): String
    external fun nativeSettings(): String
    external fun nativeSetSettings(json: String): String
    external fun nativeModels(): String
    external fun nativeDownloadModel(id: String): String
    external fun nativeToggle(): String
    external fun nativeStop(): String
    external fun nativePushAudio(samples: FloatArray, rate: Int): String
    external fun nativePoll(): String
    external fun nativeTranscribeFile(path: String, outPath: String): String
    external fun nativeSetForegroundOurs(ours: Boolean): String
    external fun nativeVersion(): String
    external fun nativeLog(maxLines: Int): String
    external fun nativeNote(text: String): String
}
