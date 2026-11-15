package com.downloadforge.app

import com.downloadforge.app.extractor.QualityOptions
import com.downloadforge.app.extractor.QualityOptions.Format
import com.downloadforge.app.extractor.TikTokMedia
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Review fix (Phase 12F, F-5): the WebView fallback downloads the quality the user chose, only. */
class TikTokFallbackTest {
    private fun f(h: Int, w: Int) = Format("t$h", "https://v16.tiktokcdn.com/$h.mp4", "mp4", "https", w, h,
        null, null, "h264", "aac", null, null, "{}")

    @Test
    fun fallbackTakesTheChosenQualityOrNothing() {
        val options = QualityOptions.build(listOf(f(1024, 576), f(1280, 720), f(1920, 1080)))
        val chosen = TikTokMedia.sameQuality(options, "576p")
        assertEquals("576p", chosen?.label)
        assertEquals("https://v16.tiktokcdn.com/1024.mp4", chosen?.direct?.url)
        // Not offered by the WebView: no other quality instead.
        assertNull(TikTokMedia.sameQuality(options, "480p"))
        assertNull(TikTokMedia.sameQuality(options, null))
    }

    @Test
    fun onlyRefusalsOfTikTokStartTheFallback() {
        val u = "https://www.tiktok.com/@nasa/video/7706264639297850637"
        assertEquals(true, TikTokMedia.fallbackApplies(u, "ERROR: Unable to download webpage: HTTP Error 403: Forbidden"))
        assertEquals(true, TikTokMedia.fallbackApplies(u, "HTTP Error 429: Too Many Requests"))
        assertEquals(false, TikTokMedia.fallbackApplies(u, "ERROR: Video unavailable"))
        assertEquals(false, TikTokMedia.fallbackApplies("https://www.youtube.com/watch?v=x", "HTTP Error 403: Forbidden"))
    }

    /**
     * What `evaluateJavascript` hands back: the page's JSON text, itself encoded as a JSON string.
     * TikTok writes "/" as "\u002F" inside its page JSON; the old hand-written unquoting kept the
     * escapes wrong and the parse failed on the phone (2026-11-15, "WebView parse: failed").
     */
    @Test
    fun webViewResultIsDecodedLikeAJsonString() {
        val page = "{\"__DEFAULT_SCOPE__\":{\"webapp.video-detail\":{\"itemInfo\":{\"itemStruct\":{" +
            "\"id\":\"7706264639297850637\",\"desc\":\"Line one\\nline \\\"two\\\"\"," +
            "\"author\":{\"uniqueId\":\"nasa\"},\"video\":{\"duration\":86,\"bitrateInfo\":[" +
            "{\"GearName\":\"lower_540_0\",\"Bitrate\":450000,\"CodecType\":\"h264\",\"PlayAddr\":{\"Width\":1024,\"Height\":576," +
            "\"UrlList\":[\"https:\\u002F\\u002Fv16-webapp-prime.tiktok.com\\u002Fvideo\\u002F576p.mp4?a=1\\u0026b=2\"]}}]}}}}}}"
        val jsResult = "\"" + page.replace("\\", "\\\\").replace("\"", "\\\"") + "\""
        val post = TikTokMedia.parseWebViewResult(jsResult, "tt_webid=1")
        val options = QualityOptions.build(TikTokMedia.toQualityFormats(post!!))
        val chosen = TikTokMedia.sameQuality(options, "576p")
        assertEquals("https://v16-webapp-prime.tiktok.com/video/576p.mp4?a=1&b=2", chosen?.direct?.url)
    }
}
