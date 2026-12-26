package com.downloadforge.app

import com.downloadforge.app.extractor.FileCategories
import org.junit.Assert.assertEquals
import org.junit.Test

/** User request 2026-11-15: like IDM (and the desktop), each type goes to its own folder. */
class FileCategoriesTest {
    private val base = "/storage/emulated/0/Download/DownloadForge"

    @Test
    fun filesGoToTheirTypeFolder() {
        assertEquals(java.io.File(base, "Video").path, FileCategories.dirFor(base, "Clip [720p].mp4", null))
        assertEquals(java.io.File(base, "Music").path, FileCategories.dirFor(base, "Song.m4a", null))
        assertEquals(java.io.File(base, "Documents").path, FileCategories.dirFor(base, "report.PDF", null))
        assertEquals(java.io.File(base, "Compressed").path, FileCategories.dirFor(base, "backup.tar.gz", null))
        assertEquals(java.io.File(base, "Programs").path, FileCategories.dirFor(base, "app-release.apk", null))
        assertEquals(java.io.File(base, "General").path, FileCategories.dirFor(base, "photo.jpg", null))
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
        assertEquals(java.io.File(base, "Video").path, FileCategories.typeDir(base, "Video"))
    }

    @Test
    fun withoutANameTheUrlDecides() {
        assertEquals(java.io.File(base, "Compressed").path, FileCategories.dirFor(base, null, "https://cdn.example/files/tool.zip?token=1"))
        assertEquals(java.io.File(base, "General").path, FileCategories.dirFor(base, null, "https://example.com/download?id=3"))
        assertEquals(java.io.File(base, "General").path, FileCategories.dirFor(base, "Ep. 1 Pilot", null))
    }
}
