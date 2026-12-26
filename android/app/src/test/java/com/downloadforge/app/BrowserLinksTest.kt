package com.downloadforge.app

import com.downloadforge.app.extractor.BrowserLinks
import com.downloadforge.app.ui.screens.samePlayerPage
import org.junit.Assert.*
import org.junit.Test

class BrowserLinksTest {
    @Test fun playerKeepsItsPostAcrossTrackingChangesOnly() {
        val reel = "https://www.instagram.com/reel/Ac_1/"
        assertTrue(samePlayerPage(reel, reel + "?source=web"))
        assertFalse(samePlayerPage(reel, "https://www.instagram.com/reel/Ac_2/"))
        assertFalse(samePlayerPage(reel, "https://www.instagram.com/accounts/login/"))
        val yt = "https://www.youtube.com/watch?v=HOfdboHvshg"
        assertTrue(samePlayerPage(yt, yt + "&t=20"))
        assertFalse(samePlayerPage(yt, "https://www.youtube.com/watch?v=jNQXAC9IVRw"))
        assertFalse(samePlayerPage(yt, "https://youtu.be/HOfdboHvshg"))
        assertFalse(samePlayerPage("https://example.org/watch?v=1", "https://example.org/watch?v=2"))
    }

    @Test fun exactVideosUseTheQualityPicker() {
        val yt = "https://www.youtube.com/watch?v=HOfdboHvshg"
        assertEquals(yt, BrowserLinks.videoPage("https://m.youtube.com/watch?list=abc&v=HOfdboHvshg&t=8"))
        assertEquals(yt, BrowserLinks.videoPage("https://youtu.be/HOfdboHvshg?si=test"))
        assertEquals(yt, BrowserLinks.videoPage("https://www.youtube.com/shorts/HOfdboHvshg"))
        assertEquals("https://www.facebook.com/watch/?v=123", BrowserLinks.videoPage("https://m.facebook.com/watch/?v=123&ref=home"))
        assertEquals("https://www.facebook.com/reel/123/", BrowserLinks.videoPage("https://facebook.com/reel/123"))
        assertEquals("https://www.tiktok.com/@nasa/video/123", BrowserLinks.videoPage("https://www.tiktok.com/@nasa/video/123?lang=en"))
        assertEquals("https://x.com/SpaceX/status/456", BrowserLinks.videoPage("https://twitter.com/SpaceX/status/456?s=20"))
    }

    @Test fun feedsLoginPagesAndLookalikeHostsCannotTriggerVideoLookup() {
        for (link in listOf(
            "https://www.youtube.com/", "https://x.com/home", "https://x.com/i/flow/login",
            "https://www.tiktok.com/@nasa", "https://www.facebook.com/watch/",
            "https://www.facebook.com/login/?next=/cnn/videos/123/",
            "https://youtube.com.evil.example/watch?v=HOfdboHvshg",
            "https://x.com:4000/user/status/123", "https://x.com/user/status/abc",
            "https://x.com@other.example/user/status/123", "http://youtu.be/HOfdboHvshg"
        )) assertNull(link, BrowserLinks.videoPage(link))
    }

    @Test fun incomingLinksKeepExistingTabsAtCapacity() {
        val tabs = com.downloadforge.app.ui.screens.BrowserTabs()
        val blank = tabs.current
        repeat(7) { tabs.open("https://example.org/$it") }
        val original = tabs.items.toList()
        assertFalse(tabs.canOpen)
        tabs.open("https://example.org/first")
        assertSame(blank, tabs.current)
        assertEquals("https://example.org/first", blank.pendingUrl)
        blank.url = blank.pendingUrl
        blank.pendingUrl = null
        tabs.select(original.last())
        tabs.open("https://example.org/second")
        assertEquals("https://example.org/6", tabs.current.url)
        assertEquals("https://example.org/second", tabs.current.pendingUrl)
        tabs.open()
        assertEquals(original, tabs.items)
        tabs.close(tabs.current)
        assertTrue(tabs.canOpen)
    }

    @Test fun shortcutsStoreOnlyPublicOrigins() {
        val origin = com.downloadforge.app.ui.screens.shortcutOrigin("https://example.org/path?private=1#anchor")
        assertEquals("https://example.org/", origin)
        assertNull(com.downloadforge.app.ui.screens.shortcutOrigin("file:///tmp/private.txt"))
        assertNull(com.downloadforge.app.ui.screens.shortcutOrigin("https://127.0.0.1/a"))
    }
    @Test fun installerPagesRequireAChoiceAndInstallerFilesKeepTheirName() {
        assertTrue(BrowserLinks.installerPage("https://git-scm.com/install/windows"))
        assertTrue(BrowserLinks.installerPage("https://chatgpt.com/download/?source=example"))
        assertFalse(BrowserLinks.installerPage("https://chatgpt.com.example.org/download/"))
        assertFalse(BrowserLinks.installerPage("https://chatgpt.com/download/Setup.exe"))
        val asset = "https://release-assets.githubusercontent.com/assets/opaque"
        val mime = "application/octet-stream"
        assertEquals("Git-Setup.exe", BrowserLinks.downloadName(asset,
            "attachment; filename=Git-Setup.exe", mime, "opaque.mp4"))
        assertEquals("ChatGPT Setup.exe", BrowserLinks.downloadName(asset,
            "attachment; filename=fallback.bin; filename*=UTF-8''ChatGPT%20Setup.exe", mime, "opaque.bin"))
        assertEquals("Git.exe", BrowserLinks.downloadName("https://example.org/Git.exe?v=2", null, mime, "Git.bin"))
        assertEquals("page.html", BrowserLinks.downloadName(asset, null, "text/html", "page.html"))
    }

    @Test fun acceptsWebAddressesAndSearches() {
        assertEquals("https://example.org/a?q=x", BrowserLinks.address(" example.org/a?q=x "))
        assertEquals("https://www.google.com/search?q=public+domain", BrowserLinks.address("public domain"))
        assertEquals("image.jpg", BrowserLinks.safeName("../../image.jpg"))
        assertNull(BrowserLinks.safeName(".."))
        assertTrue(BrowserLinks.manifest("https://example.org/live.M3U8?x=1"))
    }

    @Test fun refusesDeviceAndExecutableUrls() {
        for (url in listOf("javascript:alert(1)", "file:///tmp/test", "data:text/plain,no",
            "intent://host/path", "blob:https://example.org/a", "http://127.0.0.1/a",
            "https://user:pass@example.org", "https://10.1.2.3", "https://localhost/")) {
            assertNull(url, BrowserLinks.networkUrl(url))
            assertNull(url, BrowserLinks.address(url))
        }
    }

    @Test fun onlySameHttpsOriginGetsBrowserContext() {
        val page = "https://example.org/"
        assertTrue(BrowserLinks.sameHttpsOrigin(page, "https://example.org/file"))
        for (target in listOf("http://example.org", "https://example.org:444", "https://example.org.evil.test")) {
            assertFalse(BrowserLinks.sameHttpsOrigin(page, target))
        }
    }
}
