package com.downloadforge.app

import com.downloadforge.app.extractor.RoutingRules
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RoutingRulesTest {
    @Test
    fun directFilesGoStraightToTheEngine() {
        assertTrue(RoutingRules.isDirectFile("https://example.com/files/setup.zip"))
        assertTrue(RoutingRules.isDirectFile("https://cdn.example.com/a/b/clip.MP4?token=1"))
        assertTrue(RoutingRules.isDirectFile("https://example.com/notes.txt"))
        assertTrue(RoutingRules.isDirectFile("https://example.com/data.csv"))
        assertFalse(RoutingRules.isDirectFile("https://www.tiktok.com/@a/video/123"))
        assertFalse(RoutingRules.isDirectFile("https://vimeo.com/76979871"))
        assertFalse(RoutingRules.isDirectFile("not a url"))
    }

    @Test
    fun aRefusedStreamFallsBackToYtDlpButOtherErrorsDoNot() {
        assertTrue(RoutingRules.engineRefused("v1=Engine prepare: HTTP error: Server returned HTTP status 403"))
        assertTrue(RoutingRules.engineRefused("Server returned HTTP status 401"))
        assertTrue(RoutingRules.engineRefused("HTTP status 429"))
        assertFalse(RoutingRules.engineRefused("Blocked: private address"))
        assertFalse(RoutingRules.engineRefused(null))
    }

    @Test
    fun networkFailuresAreNotTreatedAsSiteErrors() {
        // Both seen on the phone on 2026-11-13; each made the app download a quality nobody chose.
        assertTrue(RoutingRules.isNetworkError("ERROR: [Instagram] DfeHgX3hakI: Video info extraction failed: [Errno 7] No address associated with hostname (caused by TransportError('[Errno 7] No address associated with hostname'))"))
        assertTrue(RoutingRules.isNetworkError("ERROR: [TikTok] 77: Unable to download webpage: The read operation timed out (caused by TransportError('The read operation timed out'))"))
        assertTrue(RoutingRules.isNetworkError("[Errno 101] Network is unreachable"))
        assertFalse(RoutingRules.isNetworkError("ERROR: [Instagram] X: There is no video in this post"))
        assertFalse(RoutingRules.isNetworkError("ERROR: [TikTok] 1: Unable to extract webpage video data"))
        assertFalse(RoutingRules.isNetworkError(null))
    }

    @Test
    fun yt_dlp_errorsAreClassified() {
        assertTrue(RoutingRules.needsLogin("ERROR: [Instagram] X: Requested content is not available, rate-limit reached or login required. Use --cookies"))
        assertFalse(RoutingRules.needsLogin("ERROR: [TikTok] 1: Unable to extract webpage video data"))
        assertTrue(RoutingRules.unsupportedSite("ERROR: Unsupported URL: https://example.com/page"))
        assertFalse(RoutingRules.unsupportedSite("ERROR: [youtube] x: Video unavailable"))
    }

    @Test
    fun cookiesBecomeANetscapeFileYtDlpAccepts() {
        val text = RoutingRules.netscapeCookies(
            mapOf("instagram.com" to "sessionid=abc; csrftoken=x=y", "tiktok.com" to "", "youtube.com" to null),
            expiresEpochSeconds = 2000000000L
        )
        val lines = text.trim().lines()
        assertEquals("# Netscape HTTP Cookie File", lines[0])
        assertTrue(lines.contains(".instagram.com\tTRUE\t/\tTRUE\t2000000000\tsessionid\tabc"))
        // A value may itself contain '='.
        assertTrue(lines.contains(".instagram.com\tTRUE\t/\tTRUE\t2000000000\tcsrftoken\tx=y"))
        assertEquals(3, lines.size)
    }

    @Test
    fun privateHostsNeverReachYtDlpFromAShare() {
        assertTrue(RoutingRules.isPrivateHost("http://127.0.0.1:8080/x"))
        assertTrue(RoutingRules.isPrivateHost("http://localhost/x"))
        assertTrue(RoutingRules.isPrivateHost("http://192.168.1.10/cam"))
        assertTrue(RoutingRules.isPrivateHost("http://10.0.0.5/"))
        assertTrue(RoutingRules.isPrivateHost("http://172.20.1.1/"))
        assertTrue(RoutingRules.isPrivateHost("http://[::1]/"))
        assertTrue(RoutingRules.isPrivateHost("http://printer.local/"))
        assertTrue(RoutingRules.isPrivateHost("ftp://example.com/"))
        assertFalse(RoutingRules.isPrivateHost("https://www.tiktok.com/@a/video/1"))
        assertFalse(RoutingRules.isPrivateHost("https://172.217.1.1/"))
    }

    @Test
    fun formatsPreferH264AndAACAndSupportHeightBounds() {
        assertEquals("bv*[vcodec^=avc1]+ba[ext=m4a]/bv*+ba/b", RoutingRules.preferredFormat(null))
        assertEquals("bv*[height<=1080][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b", RoutingRules.preferredFormat(1080))
        assertEquals("bv*[height<=360][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=360]+ba/b[height<=360]/bv*+ba/b", RoutingRules.preferredFormat(360))
    }
}
