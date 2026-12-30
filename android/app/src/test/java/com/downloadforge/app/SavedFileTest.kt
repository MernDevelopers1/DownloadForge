package com.downloadforge.app

import com.downloadforge.app.storage.SavedFile
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class SavedFileTest {
    @get:Rule val folder = TemporaryFolder()

    @Test fun sameNameInDifferentFoldersRemainsVisible() {
        val first = File(folder.newFolder("a"), "sample.mp4")
        val second = File(folder.newFolder("b"), "sample.mp4")
        assertFalse(SavedFile.samePath(first.path, second.path))
        assertTrue(SavedFile.samePath(first.path, first.absolutePath))
        assertFalse(SavedFile.samePath(null, first.path))
    }

    @Test fun historyCannotDeleteAnotherFileAtTheSamePath() {
        val original = folder.newFile("sample.mp4").apply { writeText("first") }
        val saved = SavedFile.identity(original)
        assertNotNull(saved)
        assertTrue(SavedFile.matches(original, saved))
        assertFalse(SavedFile.matches(original, null))
        val priorTime = original.lastModified()
        assertTrue(original.renameTo(File(folder.root, "prior.mp4")))
        original.writeText("other")
        original.setLastModified(priorTime)
        assertFalse(SavedFile.matches(original, saved))
        assertEquals("other", original.readText())
    }
}
