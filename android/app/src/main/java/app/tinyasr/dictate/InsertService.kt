package app.tinyasr.dictate

import android.accessibilityservice.AccessibilityService
import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo

/**
 * Types into other apps.
 *
 * Android has no general way to inject keystrokes, so text goes into the focused editable node
 * directly. Without this service the engine is told the insert failed and the transcript goes to
 * the clipboard instead, which is stated in the app rather than left as a silent nothing.
 * Publishing a dictation app that uses an accessibility service has Play policy consequences: the
 * service has to be declared and its use explained to the user.
 *
 * The words already in the field are the point of care here. ACTION_SET_TEXT replaces everything in
 * the node, so dictating into a field that held a paragraph deleted the paragraph, with no undo and
 * nothing said. What a person expects is the transcript where the cursor is, so that is what this
 * tries first and what each fallback preserves.
 */
class InsertService : AccessibilityService() {

    override fun onServiceConnected() {
        Engine.insertText = { text -> insert(text) }
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        // Focus changes only matter for knowing whether our own window is in front.
        val ours = event?.packageName?.toString() == packageName
        Engine.setForegroundOurs(ours)
    }

    override fun onInterrupt() = Unit

    private fun insert(text: String): Boolean {
        // The engine pads what it returns, and the field's own spaces are the ones to keep, so the
        // words are trimmed once here and every route below - paste, splice, clipboard - uses the
        // same trimmed text. Nothing to insert means the engine is told it failed, rather than a
        // stray space being typed into somebody's document.
        val words = text.trim()
        if (words.isEmpty()) return false

        val node = rootInActiveWindow ?: return false
        val target = focusedEditable(node) ?: return false
        val existing = target.text?.toString().orEmpty()

        // An empty field: set the text outright, which leaves the cursor after it.
        if (existing.isEmpty() && setText(target, words)) return true

        val caret = target.textSelectionStart.let { if (it in 0..existing.length) it else existing.length }

        // A field that already holds something: put the transcript where the cursor is. Paste is
        // the only action that does that, so the clipboard is set to our own text first - pasting
        // whatever the user last copied into their document would be worse than not pasting.
        if (placeCursor(target, caret)) {
            setClipboard(words)
            if (target.performAction(AccessibilityNodeInfo.ACTION_PASTE)) return true
        }

        // Paste refused: write the whole field back with the transcript spliced in at the cursor.
        // That loses the undo granularity but keeps every word that was there.
        val joined = textAround(existing, caret, words)
        if (setText(target, joined)) return true

        // Nothing worked: the engine falls back to the clipboard and says so out loud.
        return false
    }

    private fun setText(target: AccessibilityNodeInfo, text: String): Boolean {
        val arguments = Bundle()
        arguments.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        return target.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, arguments)
    }

    private fun placeCursor(target: AccessibilityNodeInfo, at: Int): Boolean {
        val arguments = Bundle()
        arguments.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, at)
        arguments.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, at)
        return target.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, arguments)
    }

    private fun setClipboard(text: String) {
        val manager = getSystemService(ClipboardManager::class.java) ?: return
        manager.setPrimaryClip(ClipData.newPlainText("transcript", text))
    }

    private fun focusedEditable(node: AccessibilityNodeInfo): AccessibilityNodeInfo? {
        if (node.isEditable && node.isFocused) return node
        for (index in 0 until node.childCount) {
            val child = node.getChild(index) ?: continue
            focusedEditable(child)?.let { return it }
        }
        return null
    }
}

/**
 * The field's text with [insert] put in at [caret], keeping everything that was already there.
 *
 * Out of its own so the arithmetic can be tested without a phone: a wrong splice would silently
 * drop the end of somebody's sentence.
 */
internal fun textAround(existing: String, caret: Int, insert: String): String {
    val at = caret.coerceIn(0, existing.length)
    val before = existing.substring(0, at)
    val after = existing.substring(at)
    val words = insert.trim()
    if (words.isEmpty()) return existing

    // One space where two words would otherwise touch, and only there: dictating at the end of a
    // half-written message must not glue the new words to the last one, and dictating after a
    // space must not add a second one.
    val lead = if (before.isNotEmpty() && !before.last().isWhitespace()) " " else ""
    val trail = if (after.isNotEmpty() && !after.first().isWhitespace()) " " else ""
    return before + lead + words + trail + after
}
