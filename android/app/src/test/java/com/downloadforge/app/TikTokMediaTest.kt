package com.downloadforge.app

import com.downloadforge.app.extractor.QualityOptions
import com.downloadforge.app.extractor.TikTokMedia
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TikTokMediaTest {

    @Test
    fun detectsTikTokUrls() {
        assertTrue(TikTokMedia.isTikTokUrl("https://www.tiktok.com/@nasa/video/7706264639297850637"))
        assertTrue(TikTokMedia.isTikTokUrl("https://tiktok.com/@someone/video/1234567890"))
        assertTrue(TikTokMedia.isTikTokUrl("https://vm.tiktok.com/ZM8ABCDEF/"))
        assertTrue(TikTokMedia.isTikTokUrl("https://vt.tiktok.com/ZS9GHIJKL/"))
        assertFalse(TikTokMedia.isTikTokUrl("https://www.instagram.com/p/De0d6zjze-2/"))
        assertFalse(TikTokMedia.isTikTokUrl("https://youtube.com/watch?v=123"))
        assertFalse(TikTokMedia.isTikTokUrl("not a url"))
        assertTrue(TikTokMedia.trustedPage("https://vm.tiktok.com/example"))
        assertFalse(TikTokMedia.trustedPage("http://tiktok.com"))
        assertFalse(TikTokMedia.trustedPage("https://tiktok.com.example.org"))
        assertFalse(TikTokMedia.trustedPage("https://example.org@www.tiktok.com"))
        assertFalse(TikTokMedia.trustedPage("https://www.tiktok.com:8080"))
        assertFalse(TikTokMedia.trustedPage("intent://www.tiktok.com"))
    }

    // Fixture recorded from TikTok video @nasa/video/7706264639297850637
    private val nasaTikTokFixture = """
        {
          "__DEFAULT_SCOPE__": {
            "webapp.videoDetail": {
              "itemInfo": {
                "itemStruct": {
                  "id": "7706264639297850637",
                  "desc": "Artemis II astronauts prepare for launch",
                  "author": {
                    "uniqueId": "nasa",
                    "nickname": "NASA"
                  },
                  "video": {
                    "id": "7706264639297850637",
                    "height": 1024,
                    "width": 576,
                    "duration": 42.5,
                    "ratio": "540p",
                    "playAddr": "https://v16-webapp-prime.tiktok.com/video/tos/useast2a/play_default.mp4",
                    "bitrateInfo": [
                      {
                        "GearName": "lower_540_0",
                        "Bitrate": 450000,
                        "QualityType": 20,
                        "CodecType": "h264",
                        "PlayAddr": {
                          "Width": 576,
                          "Height": 1024,
                          "UrlList": [
                            "https://v16-webapp-prime.tiktok.com/video/tos/useast2a/tos-useast2a-pve-0068/576p.mp4"
                          ]
                        }
                      },
                      {
                        "GearName": "normal_720_0",
                        "Bitrate": 850000,
                        "QualityType": 24,
                        "CodecType": "h264",
                        "PlayAddr": {
                          "Width": 720,
                          "Height": 1280,
                          "UrlList": [
                            "https://v16-webapp-prime.tiktok.com/video/tos/useast2a/tos-useast2a-pve-0068/720p.mp4"
                          ]
                        }
                      }
                    ]
                  }
                }
              }
            }
          }
        }
    """.trimIndent()

    @Test
    fun parsesNasaTikTokFixtureAndExtractsExact576pQuality() {
        val post = TikTokMedia.parseHtmlOrJson(
            content = nasaTikTokFixture,
            cookies = "sessionid=test_session; tt_webid=12345",
            userAgent = TikTokMedia.DEFAULT_USER_AGENT
        )
        assertNotNull(post)
        assertEquals("7706264639297850637", post!!.id)
        assertEquals("nasa", post.author)
        assertEquals(42.5, post.duration!!, 0.01)
        assertEquals(2, post.formats.size)

        assertTrue(TikTokMedia.matchesPost("https://www.tiktok.com/@nasa/video/7706264639297850637", post))
        assertTrue(!TikTokMedia.matchesPost("https://www.tiktok.com/@nasa/video/123", post))
        assertTrue(!TikTokMedia.matchesPost("https://x.com/nasa/status/7706264639297850637", post))
        val formats = TikTokMedia.toQualityFormats(post)
        assertEquals(2, formats.size)

        val options = QualityOptions.build(formats)
        // Resolutions: 720p (720x1280) and 576p (576x1024)
        val labels = options.map { it.label }
        assertTrue("Options must contain 576p", labels.contains("576p"))
        assertTrue("Options must contain 720p", labels.contains("720p"))

        // When 576p is selected, verify direct format and headers
        val opt576 = options.first { it.label == "576p" }
        assertNotNull(opt576.direct)
        assertEquals("https://v16-webapp-prime.tiktok.com/video/tos/useast2a/tos-useast2a-pve-0068/576p.mp4", opt576.direct!!.url)
        assertEquals(576, opt576.direct!!.shortSide)
        assertTrue(opt576.direct!!.headersJson!!.contains("\"Referer\":\"https://www.tiktok.com/\""))
        assertTrue(opt576.direct!!.headersJson!!.contains("\"Cookie\":\"sessionid=test_session; tt_webid=12345\""))
        assertTrue(opt576.direct!!.headersJson!!.contains("User-Agent"))
    }

    @Test
    fun embeddedUniversalDataInHtmlIsExtracted() {
        val html = """
            <!DOCTYPE html>
            <html>
            <head><title>TikTok</title></head>
            <body>
            <script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">
            $nasaTikTokFixture
            </script>
            </body>
            </html>
        """.trimIndent()

        val post = TikTokMedia.parseHtmlOrJson(html)
        assertNotNull(post)
        assertEquals("7706264639297850637", post!!.id)
    }

    @Test
    fun sigiStateInHtmlIsExtracted() {
        val sigiFixture = """
            {
              "ItemModule": {
                "7706264639297850637": {
                  "id": "7706264639297850637",
                  "desc": "Artemis caption",
                  "author": "nasa",
                  "video": {
                    "width": 576,
                    "height": 1024,
                    "duration": 30.0,
                    "playAddr": "https://example.com/play.mp4"
                  }
                }
              }
            }
        """.trimIndent()

        val html = """
            <script id="SIGI_STATE" type="application/json">
            $sigiFixture
            </script>
        """.trimIndent()

        val post = TikTokMedia.parseHtmlOrJson(html)
        assertNotNull(post)
        assertEquals("7706264639297850637", post!!.id)
        assertEquals(1, post.formats.size)
        assertEquals(576, post.formats[0].width)
        assertEquals(1024, post.formats[0].height)
    }

    @Test
    fun invalidOrEmptyPageReturnsNullWithoutAutoPicking() {
        assertNull(TikTokMedia.parseHtmlOrJson(""))
        assertNull(TikTokMedia.parseHtmlOrJson("<html><body>No video data here</body></html>"))
        assertNull(TikTokMedia.parseHtmlOrJson("{ \"random\": 123 }"))
    }
}
