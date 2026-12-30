package com.downloadforge.app

import com.downloadforge.app.extractor.InstagramMedia
import com.downloadforge.app.extractor.InstagramMedia.Candidate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class InstagramMediaTest {
    @Test fun progressiveVideoNeverFallsBackToACoverOrByteRange() {
        val image = Candidate("https://s.cdninstagram.com/cover.jpg", 1080, 1920)
        val clip = Candidate("https://video.fbcdn.net/reel.mp4?fixture=1", 1080, 1920)
        val empty = Candidate("", 0, 0)
        fun choose(direct: Candidate) = InstagramMedia.selectMedia(true, emptyList(), direct, listOf(image))
        assertEquals(listOf(clip), choose(clip)?.candidates)
        assertNull(choose(empty))
        assertNull(choose(clip.copy(url = clip.url + "&bytestart=0")))
        assertNull(choose(clip.copy(url = "https://video.fbcdn.net.invalid/reel.mp4")))
        assertEquals(false, InstagramMedia.selectMedia(false, emptyList(), empty, listOf(image))?.isVideo)
    }

    @Test fun lookupOnlyTargetsRealPostPages() {
        val reel = "https://www.instagram.com/reel/Chunk8-jurw/"
        assertEquals(reel, InstagramMedia.lookupPost(reel + "?igsh=example#clip"))
        val post = "https://instagram.com/creator/p/abc_123/"
        assertEquals(post, InstagramMedia.lookupPost(post))
        for (url in listOf(
            "https://www.instagram.com/accounts/login/?next=/reel/example/",
            "https://www.instagram.com/reels/",
            "https://www.instagram.com/p/abc/comments/",
            "https://www.instagram.com.example.org/reel/abc/",
            "https://www.instagram.com/share/reel/abc/",
            "http://www.instagram.com/reel/abc/"
        )) assertEquals(null, InstagramMedia.lookupPost(url))
    }

    @Test fun shareTokensAreResolvedBeforeMediaLookup() {
        val share = "https://www.instagram.com/share/reel/ShareToken/?igsh=x"
        assertNull(InstagramMedia.shortcode(share))
        assertEquals("https://www.instagram.com/share/reel/ShareToken/", InstagramMedia.browserPost(share))
        assertNull(InstagramMedia.browserPost("https://other.test/reel/ShareToken/"))
        assertNull(InstagramMedia.browserPost("https://user@instagram.com/reel/ShareToken/"))
        assertNull(InstagramMedia.browserPost("https://www.instagram.com/accounts/login/"))
        val post = InstagramMedia.resolveShare(share) { "/reel/RealCode/?igsh=x" }
        assertEquals("RealCode", InstagramMedia.shortcode(post))
        assertEquals(share, InstagramMedia.resolveShare(share) { share })
        assertEquals(share, InstagramMedia.resolveShare(share) { "https://example.org/p/Code/" })
        assertEquals(share, InstagramMedia.resolveShare(share) { "/accounts/login/" })
        assertEquals(post, InstagramMedia.resolveShare(post) { error("not a share") })
    }

    @Test fun httpOnlySessionRowsAreNotMistakenForComments() {
        val row = "#HttpOnly_.instagram.com\tTRUE\t/\tTRUE\t2000000000\tsessionid\tfixture"
        assertEquals("sessionid=fixture", InstagramMedia.cookieHeader(row))
        assertEquals("", InstagramMedia.cookieHeader(row.replace(".instagram.com", "other.instagram.com")))
    }

    @Test
    fun shortcodeIsReadFromEveryPostLinkShape() {
        assertEquals("De0d6zjze-2", InstagramMedia.shortcode("https://www.instagram.com/p/De0d6zjze-2/?obrf=MWU0MHk0MXhxMmc3Zg=="))
        assertEquals("DfCzywPB9gC", InstagramMedia.shortcode("https://instagram.com/reel/DfCzywPB9gC"))
        assertEquals("Dfmz93XygN0", InstagramMedia.shortcode("https://www.instagram.com/someone/p/Dfmz93XygN0/"))
        assertEquals("C1_x", InstagramMedia.shortcode("https://m.instagram.com/reels/C1_x/"))
        assertNull(InstagramMedia.shortcode("https://www.instagram.com/someone/"))
        assertNull(InstagramMedia.shortcode("https://evil.example/p/De0d6zjze-2/"))
        assertNull(InstagramMedia.shortcode("https://notinstagram.com/p/De0d6zjze-2/"))
    }

    @Test
    fun mediaIdMatchesTheIdInstagramAccepts() {
        // Instagram's /api/v1/media/<id>/info/ answered 200 for this id (checked in a browser, 2026-11-13).
        assertEquals("4013964752333959094", InstagramMedia.mediaId("De0d6zjze-2"))
        assertEquals("0", InstagramMedia.mediaId("A"))
        assertEquals("63", InstagramMedia.mediaId("_"))
    }

    @Test
    fun theLargestRenditionIsChosen() {
        val c = listOf(Candidate("s", 320, 400), Candidate("l", 1440, 1799), Candidate("m", 640, 799))
        assertEquals("l", InstagramMedia.best(c)!!.url)
        assertNull(InstagramMedia.best(emptyList()))
    }

    @Test
    fun fileNamesAndExtensions() {
        assertEquals("midnight_doodles_De0d6zjze-2.jpg", InstagramMedia.fileName("midnight_doodles", "De0d6zjze-2", 0, 1, "jpg"))
        assertEquals("a_b_X_2.mp4", InstagramMedia.fileName("a/b", "X", 1, 3, "mp4"))
        assertEquals("instagram_X.jpg", InstagramMedia.fileName("", "X", 0, 1, "jpg"))
        assertEquals("jpg", InstagramMedia.extensionOf("https://scontent.cdninstagram.com/v/t51/123_n.jpg?stp=dst-jpg", "x"))
        assertEquals("webp", InstagramMedia.extensionOf("https://scontent.cdninstagram.com/v/a.webp", "jpg"))
        assertEquals("jpg", InstagramMedia.extensionOf("https://scontent.cdninstagram.com/v/noext", "jpg"))
        // Instagram's CDN converts to the `stp=dst-<fmt>` format whatever the path says (a real JPEG
        // came back for this URL shape on 2026-11-13).
        assertEquals("jpg", InstagramMedia.extensionOf("https://scontent.cdninstagram.com/v/t51/1_n.heic?stp=dst-jpg_e35_tt6&_nc_ht=x", "jpg"))
        assertEquals("webp", InstagramMedia.extensionOf("https://scontent.cdninstagram.com/v/t51/1_n.heic?stp=c0.1a_dst-webp_s1080x1080", "jpg"))
        assertEquals("heic", InstagramMedia.extensionOf("https://scontent.cdninstagram.com/v/t51/1_n.heic", "jpg"))
    }

    @Test
    fun onlyInstagramCookiesAreSent() {
        val txt = "# Netscape HTTP Cookie File\n" +
            ".instagram.com\tTRUE\t/\tTRUE\t2000000000\tsessionid\tabc\n" +
            ".instagram.com\tTRUE\t/\tTRUE\t2000000000\tcsrftoken\txyz\n" +
            ".tiktok.com\tTRUE\t/\tTRUE\t2000000000\tsid_tt\tsecret\n" +
            ".evilinstagram.com\tTRUE\t/\tTRUE\t2000000000\tleak\tno\n"
        assertEquals("sessionid=abc; csrftoken=xyz", InstagramMedia.cookieHeader(txt))
    }

    private val photo = InstagramMedia.Media(false, listOf(
        Candidate("https://scontent.cdninstagram.com/s.heic?stp=dst-jpg_s320", 320, 400),
        Candidate("https://scontent.cdninstagram.com/l.heic?stp=dst-jpg_e35", 1440, 1799),
    ))
    private val video = InstagramMedia.Media(true, listOf(
        Candidate("https://scontent.cdninstagram.com/v720.mp4", 720, 1280),
        Candidate("https://scontent.cdninstagram.com/v480.mp4", 480, 854),
    ))

    @Test
    fun photosAndCarouselsDownloadEveryItemAtItsLargestSize() {
        val single = InstagramMedia.items(InstagramMedia.Post("u", "C", listOf(photo)))
        assertEquals(listOf(InstagramMedia.Item("https://scontent.cdninstagram.com/l.heic?stp=dst-jpg_e35", "u_C.jpg")), single)
        val carousel = InstagramMedia.items(InstagramMedia.Post("u", "C", listOf(photo, video)))
        assertEquals(listOf("u_C_1.jpg", "u_C_2.mp4"), carousel.map { it.filename })
        assertNull(InstagramMedia.videoFormats(InstagramMedia.Post("u", "C", listOf(photo))))
        assertNull(InstagramMedia.videoFormats(InstagramMedia.Post("u", "C", listOf(photo, video))))
        // A carousel of videos downloads every video; it is not one video with sizes.
        assertNull(InstagramMedia.videoFormats(InstagramMedia.Post("u", "C", listOf(video, video))))
    }

    @Test
    fun aSingleVideoPostOffersItsSizesInsteadOfPickingOne() {
        val formats = InstagramMedia.videoFormats(InstagramMedia.Post("u", "C", listOf(video)))!!
        val options = com.downloadforge.app.extractor.QualityOptions.build(formats)
        assertEquals(listOf("720p", "480p"), options.map { it.label })
        assertEquals("https://scontent.cdninstagram.com/v720.mp4", options[0].direct!!.url)
        assertTrue(options[0].direct!!.headersJson!!.contains("\"Referer\":\"https://www.instagram.com/\""))
        assertEquals("u_C", InstagramMedia.title(InstagramMedia.Post("u", "C", listOf(video))))
    }
}
