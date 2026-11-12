package com.downloadforge.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Tests the app's own share-intent parsing (the old tests only exercised generated data classes). */
class DownloadForgeUnitTest {

    @Test
    fun takesTheFirstUrlOutOfSharedText() {
        assertEquals(
            "https://releases.ubuntu.com/noble/ubuntu-24.04-desktop-amd64.iso",
            extractSharedUrl("Check this: https://releases.ubuntu.com/noble/ubuntu-24.04-desktop-amd64.iso in your app!")
        )
        assertEquals("http://example.com/a", extractSharedUrl("  http://example.com/a\n"))
    }

    @Test
    fun ignoresTextWithoutAWebUrl() {
        assertNull(extractSharedUrl(null))
        assertNull(extractSharedUrl("   "))
        assertNull(extractSharedUrl("no link here"))
        assertNull(extractSharedUrl("ftp://example.com/file"))
        assertNull(extractSharedUrl("file:///sdcard/secret"))
    }
}
