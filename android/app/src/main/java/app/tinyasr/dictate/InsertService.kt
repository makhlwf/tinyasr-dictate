package app.tinyasr.dictate

import android.accessibilityservice.AccessibilityService
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo

/**
 * Types into other apps.
 *
 * Android has no general way to inject keystrokes, so text goes into the focused editable
 * node directly. Without this service the engine is told the insert failed and the
 * transcript goes to the clipboard instead, which is stated in the app rather than left as
 * a silent nothing. Publishing a dictation app that uses an accessibility service has Play
 * policy consequences: the service has to be declared and its use explained to the user.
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
        val node = rootInActiveWindow ?: return false
        val target = focusedEditable(node) ?: return false
        val arguments = android.os.Bundle()
        arguments.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        return target.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, arguments)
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
