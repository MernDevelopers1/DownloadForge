package com.downloadforge.app

import com.downloadforge.app.extractor.FileCategories
import org.junit.Assert.assertEquals
import org.junit.Test

/** User request 2026-11-15: like IDM (and the desktop), each type goes to its own folder. */
class FileCategoriesTest {
    private val base = "/storage/emulated/0/Download/DownloadForge"

    @Test
    fun filesGoToTheirTypeFolder() {
        assertEquals("$base/Video", FileCategories.dirFor(base, "Clip [720p].mp4", null))
        assertEquals("$base/Music", FileCategories.dirFor(base, "Song.m4a", null))
        assertEquals("$base/Documents", FileCategories.dirFor(base, "report.PDF", null))
        assertEquals("$base/Compressed", FileCategories.dirFor(base, "backup.tar.gz", null))
        assertEquals("$base/Programs", FileCategories.dirFor(base, "app-release.apk", null))
        assertEquals("$base/General", FileCategories.dirFor(base, "photo.jpg", null))
    }

    @Test
    fun sortingOffKeepsEverythingInTheSaveFolder() {
        FileCategories.enabled = { false }
        try {
            assertEquals(base, FileCategories.dirFor(base, "clip.mp4", null))
            assertEquals(base, FileCategories.dirFor(base, null, "https://cdn.example/files/tool.zip"))
            assertEquals(base, FileCategories.typeDir(base, "Video"))
        } finally {
            FileCategories.enabled = { true }
        }
        assertEquals("$base/Video", FileCategories.typeDir(base, "Video"))
    }

    @Test
    fun withoutANameTheUrlDecides() {
        assertEquals("$base/Compressed", FileCategories.dirFor(base, null, "https://cdn.example/files/tool.zip?token=1"))
        assertEquals("$base/General", FileCategories.dirFor(base, null, "https://example.com/download?id=3"))
        assertEquals("$base/General", FileCategories.dirFor(base, "Ep. 1 Pilot", null))
    }
}
