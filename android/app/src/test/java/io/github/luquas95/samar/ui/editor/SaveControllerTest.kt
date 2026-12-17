package io.github.luquas95.samar.ui.editor

import io.github.luquas95.samar.core.CreatedNote
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.ExternalState
import io.github.luquas95.samar.core.NoteContent
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.SaveResult
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Soubory v paměti; [conflict] simuluje cizí změnu, [failing] chybu zápisu. */
private class FakeFiles : NoteFiles {
    val notes = HashMap<String, String>()
    var conflict: ExternalState? = null
    var failing = false
    var writes = 0

    override suspend fun readNote(path: String): NoteContent =
        NoteContent(path, notes[path] ?: throw SamarException(ErrorCode.NOT_FOUND, "nenalezeno"), bom = false, crlf = false)

    override suspend fun saveNote(path: String, text: String, overwrite: Boolean): SaveResult {
        if (failing) throw SamarException(ErrorCode.INVALID_ARGUMENT, "chyba")
        val state = conflict
        if (state != null && !overwrite) return SaveResult(saved = false, conflict = state)
        writes++
        notes[path] = text
        return SaveResult(saved = true)
    }

    override suspend fun checkExternal(path: String): ExternalState = conflict ?: ExternalState.UNCHANGED

    override suspend fun createNote(path: String): CreatedNote {
        if (notes.containsKey(path)) throw SamarException(ErrorCode.ALREADY_EXISTS, "existuje")
        notes[path] = ""
        return CreatedNote(path)
    }
}

class SaveControllerTest {
    @Test
    fun notDirtyBeforeLoad() =
        runTest {
            val files = FakeFiles().apply { notes["a.md"] = "x" }
            val controller = SaveController(files, "a.md")
            assertFalse(controller.isDirty("y"))
            assertEquals("x", controller.load().text)
            assertFalse(controller.isDirty("x"))
            assertTrue(controller.isDirty("y"))
        }

    @Test
    fun savesOnlyChanges() =
        runTest {
            val files = FakeFiles().apply { notes["a.md"] = "x" }
            val controller = SaveController(files, "a.md")
            controller.load()
            assertEquals(SaveOutcome.Unchanged, controller.save("x"))
            assertEquals(SaveOutcome.Saved, controller.save("y"))
            assertEquals("y", files.notes["a.md"])
            assertEquals("y", controller.savedText)
            assertEquals(1, files.writes)
        }

    @Test
    fun conflictIsReportedAndOverwriteWins() =
        runTest {
            val files = FakeFiles().apply { notes["a.md"] = "x" }
            val controller = SaveController(files, "a.md")
            controller.load()
            files.conflict = ExternalState.MODIFIED
            assertEquals(SaveOutcome.Conflict(ExternalState.MODIFIED), controller.save("y"))
            assertEquals("x", controller.savedText)
            assertEquals(SaveOutcome.Saved, controller.save("y", overwrite = true))
            assertEquals("y", files.notes["a.md"])
        }

    @Test
    fun deletedConflict() =
        runTest {
            val files = FakeFiles().apply { notes["a.md"] = "x" }
            val controller = SaveController(files, "a.md")
            controller.load()
            files.conflict = ExternalState.DELETED
            assertEquals(SaveOutcome.Conflict(ExternalState.DELETED), controller.save("y"))
            assertEquals(ExternalState.DELETED, controller.checkExternal())
        }

    @Test
    fun failureKeepsText() =
        runTest {
            val files = FakeFiles().apply { notes["a.md"] = "x" }
            val controller = SaveController(files, "a.md")
            controller.load()
            files.failing = true
            val outcome = controller.save("y")
            assertTrue(outcome is SaveOutcome.Failed)
            assertTrue(controller.isDirty("y"))
        }

    @Test
    fun conflictCopyNextToNote() =
        runTest {
            val files = FakeFiles().apply { notes["projekty/a.md"] = "x" }
            val controller = SaveController(files, "projekty/a.md")
            val copy = controller.saveConflictCopy("můj text", "2026-01-02 03-04")
            assertEquals("projekty/a (konflikt 2026-01-02 03-04).md", copy)
            assertEquals("můj text", files.notes[copy])
            // Druhá kopie se stejným časem už existuje: nic se nepřepíše.
            assertNull(controller.saveConflictCopy("jiný", "2026-01-02 03-04"))
            assertEquals("můj text", files.notes[copy])
        }
}
