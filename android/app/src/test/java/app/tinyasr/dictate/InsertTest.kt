package app.tinyasr.dictate

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Where the transcript goes when the field already has words in it.
 *
 * The defect this pins down: the service used ACTION_SET_TEXT with only the transcript, which
 * replaces the whole field, so dictating into a half-written message deleted the half.
 */
class InsertTest {
    @Test
    fun anEmptyFieldIsJustTheTranscript() {
        assertEquals("hello", textAround("", 0, "hello"))
    }

    @Test
    fun atTheEndOfWhatIsAlreadyThere() {
        assertEquals("Dear Sam, hello", textAround("Dear Sam, ", 10, "hello"))
    }

    @Test
    fun inTheMiddleOfWhatIsAlreadyThere() {
        assertEquals("Dear hello Sam, ", textAround("Dear Sam, ", 5, "hello"))
    }

    @Test
    fun atTheStart() {
        // A space after the words, because "helloDear" is one word to a reader and to a spell
        // checker, and the person dictated two.
        assertEquals("hello Dear Sam, ", textAround("Dear Sam, ", 0, "hello"))
    }

    @Test
    fun aCaretOutsideTheTextFallsBackToTheEnd() {
        assertEquals("Dear Sam, hello", textAround("Dear Sam, ", 999, "hello"))
        assertEquals("hello Dear Sam, ", textAround("Dear Sam, ", -1, "hello"))
    }

    @Test
    fun everyWordThatWasThereIsStillThere() {
        val existing = "one two three"
        val result = textAround(existing, 7, "and a half ")
        assertEquals(true, result.contains("one two"))
        assertEquals(true, result.contains("three"))
        assertEquals("one two and a half three", result)
    }

    @Test
    fun thePaddingTheEngineAddsIsNotTyped() {
        assertEquals("Dear Sam, hello", textAround("Dear Sam, ", 10, "  hello  "))
    }

    @Test
    fun nothingButSpacesChangesNothing() {
        assertEquals("Dear Sam, ", textAround("Dear Sam, ", 10, "   "))
    }
}
