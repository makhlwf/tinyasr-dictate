package app.tinyasr.dictate

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Which version counts as newer than the one installed.
 *
 * This is the comparison that decides whether the app ever mentions an update, so the cases here
 * are the ones that would quietly break it: a two-digit minor version, a tag with a "v" on it, a
 * version with a part left off, and something that is not a version at all.
 */
class UpdatesTest {
    @Test
    fun aLaterPatchIsNewer() {
        assertTrue(Updates.isNewer("v0.3.4", "0.3.3"))
    }

    @Test
    fun tenIsNewerThanNine() {
        // Compared as text, "0.10.0" sorts before "0.9.0", and the app would never mention it.
        assertTrue(Updates.isNewer("v0.10.0", "0.9.0"))
        assertFalse(Updates.isNewer("v0.9.0", "0.10.0"))
    }

    @Test
    fun theVersionAlreadyInstalledIsNotNewer() {
        assertFalse(Updates.isNewer("v0.3.3", "0.3.3"))
        assertFalse(Updates.isNewer("0.3.3", "0.3.3"))
    }

    @Test
    fun anOlderVersionIsNotNewer() {
        assertFalse(Updates.isNewer("v0.2.15", "0.3.3"))
    }

    @Test
    fun aMissingPartCountsAsZero() {
        assertFalse(Updates.isNewer("v0.4", "0.4.0"))
        assertTrue(Updates.isNewer("v0.4.1", "0.4"))
    }

    @Test
    fun nonsenseIsNeverNewer() {
        assertFalse(Updates.isNewer("", "0.3.3"))
        assertFalse(Updates.isNewer("vNext", "0.3.3"))
        assertFalse(Updates.isNewer("v0.3.4", ""))
    }
}
