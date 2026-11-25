package com.downloadforge.app.ui

import com.downloadforge.app.ui.model.LinkPreview
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Board "MobAdd" / "MobShare": the file card shown for a typed or shared link. */
class LinkPreviewTest {
    @Test
    fun nameAndBadgeComeFromThePath() {
        val p = LinkPreview.of(" https://files.example.com/dl/project%20files.zip?token=1 ")!!
        assertEquals("project files.zip", p.name); assertEquals("ZIP", p.ext); assertEquals("files.example.com", p.host)
        assertTrue(p.valid)
    }

    @Test
    fun aLinkWithoutAFileNameUsesTheHost() {
        val p = LinkPreview.of("https://www.youtube.com/watch?v=abc")!!
        assertEquals("watch", p.name); assertEquals("FILE", p.ext); assertEquals("youtube.com", p.host)
        assertEquals("example.org", LinkPreview.of("http://example.org/")!!.name)
        assertTrue(LinkPreview.of("ftp://mirror.example.net/pub/a.iso")!!.valid)
    }

    @Test
    fun onlyWebAndFtpLinksAreReady() {
        assertNull(LinkPreview.of("   "))
        assertFalse(LinkPreview.of("not a link")!!.valid)
        assertFalse(LinkPreview.of("file:///sdcard/secret")!!.valid)
        assertFalse(LinkPreview.of("https://")!!.valid)
        // Parses as a URI but has no host: still not a link to download.
        assertFalse(LinkPreview.of("http:///file.zip")!!.valid)
    }

    @Test
    fun saveToShowsAShortFolder() {
        assertEquals("Downloads / DownloadForge", com.downloadforge.app.ui.screens.shortFolder("/storage/emulated/0/Download/DownloadForge", "Downloads"))
        assertEquals("ڈاؤن لوڈز", com.downloadforge.app.ui.screens.shortFolder("/storage/emulated/0/Download/", "ڈاؤن لوڈز"))
        assertEquals("0 / Movies", com.downloadforge.app.ui.screens.shortFolder("/storage/emulated/0/Movies", "Downloads"))
    }
}
