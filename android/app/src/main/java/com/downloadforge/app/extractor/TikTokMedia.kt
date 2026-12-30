package com.downloadforge.app.extractor

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.net.URI
import kotlin.coroutines.resume

/**
 * P12F-5 (F-5): TikTok fallback extraction via hidden in-app platform WebView when yt-dlp
 * is refused (403/429) due to site rate-limiting or anti-bot checks.
 *
 * Parses TikTok's server-rendered rehydration state (__UNIVERSAL_DATA_FOR_REHYDRATION__ or SIGI_STATE)
 * into structured video qualities and headers, allowing the user to explicitly choose their desired
 * resolution (e.g. 576p, 720p, 1080p).
 *
 * Uses a pure Kotlin JSON parser (no Android org.json stubs) so JVM unit tests execute hermetically.
 */
object TikTokMedia {

    /**
     * The WebView loads TikTok as desktop Chrome: the mobile page ("reflow") carries no video data
     * (seen on the phone 2026-11-15). The CDN download then sends this same User-Agent.
     */
    const val WEBVIEW_USER_AGENT =
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"

    const val DEFAULT_USER_AGENT =
        "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36"

    data class VideoFormat(
        val gearName: String?,
        val url: String,
        val width: Int,
        val height: Int,
        val bitrate: Long?,
        val codec: String?,
        val qualityType: Int?
    )

    data class VideoPost(
        val id: String,
        val title: String,
        val author: String,
        val duration: Double?,
        val formats: List<VideoFormat>,
        val cookies: String?,
        val userAgent: String?
    )

    /** A yt-dlp refusal (403/429) of a TikTok link: the in-app WebView takes over (F-5). */
    fun fallbackApplies(url: String, error: String?): Boolean =
        isTikTokUrl(url) && error != null && Regex("HTTP Error (403|429)").containsMatchIn(error)

    /** The WebView's option with the label the user chose ("576p"); never another quality. */
    fun sameQuality(options: List<QualityOptions.Option>, chosenLabel: String?): QualityOptions.Option? =
        chosenLabel?.let { label -> options.firstOrNull { it.direct != null && it.label == label } }

    internal fun trustedPage(url: String): Boolean {
        if (!isTikTokUrl(url)) return false
        val uri = URI(url)
        return uri.scheme.equals("https", true) && uri.rawUserInfo == null && uri.port in setOf(-1, 443)
    }

    fun isTikTokUrl(url: String): Boolean {
        val uri = try { URI(url) } catch (_: Exception) { return false }
        val host = uri.host?.lowercase() ?: return false
        return host == "tiktok.com" || host.endsWith(".tiktok.com")
    }

    /**
     * Pure parser: extracts video details and available resolutions from TikTok HTML or JSON state.
     */
    /**
     * Parses what `WebView.evaluateJavascript` returned for the page's data script: a JSON string
     * literal whose content is the page JSON. Decoding it as JSON keeps every escape right.
     */
    fun parseWebViewResult(result: String?, cookies: String?): VideoPost? {
        if (result.isNullOrBlank() || result == "null") return null
        val text = (JsonParser(result).parse() as? JsonValue.Str)?.value ?: return null
        return parseHtmlOrJson(text, cookies, WEBVIEW_USER_AGENT)
    }

    fun parseHtmlOrJson(
        content: String,
        cookies: String? = null,
        userAgent: String? = DEFAULT_USER_AGENT
    ): VideoPost? {
        if (content.isBlank()) return null

        val jsonStr = when {
            content.trim().startsWith("{") -> content.trim()
            content.contains("__UNIVERSAL_DATA_FOR_REHYDRATION__") -> {
                val match = Regex("""<script\s+id="__UNIVERSAL_DATA_FOR_REHYDRATION__"[^>]*>(.*?)</script>""", RegexOption.DOT_MATCHES_ALL)
                    .find(content)
                match?.groupValues?.get(1)?.trim() ?: return null
            }
            content.contains("SIGI_STATE") -> {
                val match = Regex("""<script\s+id="SIGI_STATE"[^>]*>(.*?)</script>""", RegexOption.DOT_MATCHES_ALL)
                    .find(content)
                match?.groupValues?.get(1)?.trim() ?: return null
            }
            else -> return null
        }

        val parsed = JsonParser(jsonStr).parse() as? JsonValue.Obj ?: return null
        return parseRootJson(parsed, cookies, userAgent)
    }

    private fun parseRootJson(root: JsonValue.Obj, cookies: String?, userAgent: String?): VideoPost? {
        var itemStruct: JsonValue.Obj? = null
        val defaultScope = root.obj("__DEFAULT_SCOPE__")
        if (defaultScope != null) {
            // The live page uses "webapp.video-detail" (as yt-dlp reads it); keep the older key too.
            val videoDetail = defaultScope.obj("webapp.video-detail") ?: defaultScope.obj("webapp.videoDetail")
            itemStruct = videoDetail?.obj("itemInfo")?.obj("itemStruct")
        }

        if (itemStruct == null) {
            val itemModule = root.obj("ItemModule")
            if (itemModule != null && itemModule.map.isNotEmpty()) {
                val firstKey = itemModule.map.keys.first()
                itemStruct = itemModule.obj(firstKey)
            }
        }

        if (itemStruct == null) {
            itemStruct = root.obj("itemStruct")
        }

        if (itemStruct == null) return null

        val id = itemStruct.str("id") ?: ""
        val desc = (itemStruct.str("desc") ?: "").replace(Regex("[^\\p{L}\\p{N}._ -]"), "_").trim()
        val authorObj = itemStruct.obj("author")
        val author = authorObj?.str("uniqueId")?.ifBlank { null }
            ?: authorObj?.str("nickname")
            ?: itemStruct.str("author")
            ?: "tiktok"

        val title = if (desc.isNotBlank()) "${author}_$desc".take(80) else "${author}_$id"

        val video = itemStruct.obj("video") ?: return null
        val duration = video.num("duration")
        val defaultWidth = video.int("width") ?: 576
        val defaultHeight = video.int("height") ?: 1024

        val formats = mutableListOf<VideoFormat>()

        val bitrateInfo = video.arr("bitrateInfo")
        if (bitrateInfo != null && bitrateInfo.list.isNotEmpty()) {
            for (item in bitrateInfo.list) {
                val b = item as? JsonValue.Obj ?: continue
                val playAddr = b.obj("PlayAddr")
                val urlList = playAddr?.arr("UrlList")
                val url = firstPlayableUrl(urlList) ?: continue
                val width = playAddr?.int("Width") ?: defaultWidth
                val height = playAddr?.int("Height") ?: defaultHeight
                val gearName = b.str("GearName") ?: "${height}p"
                val bitrate = b.long("Bitrate")
                val codec = b.str("CodecType") ?: "h264"
                val qualityType = b.int("QualityType")

                formats.add(
                    VideoFormat(
                        gearName = gearName,
                        url = url,
                        width = width,
                        height = height,
                        bitrate = bitrate,
                        codec = codec,
                        qualityType = qualityType
                    )
                )
            }
        }

        if (formats.isEmpty()) {
            val playAddr = video.str("playAddr")?.ifBlank { null }
            val downloadAddr = video.str("downloadAddr")?.ifBlank { null }
            val fallbackUrl = playAddr ?: downloadAddr
            if (fallbackUrl != null) {
                formats.add(
                    VideoFormat(
                        gearName = "standard",
                        url = fallbackUrl,
                        width = defaultWidth,
                        height = defaultHeight,
                        bitrate = null,
                        codec = "h264",
                        qualityType = null
                    )
                )
            }
        }

        if (formats.isEmpty()) return null

        return VideoPost(
            id = id,
            title = title,
            author = author,
            duration = duration,
            formats = formats,
            cookies = cookies,
            userAgent = userAgent
        )
    }

    private fun firstPlayableUrl(urlList: JsonValue.Arr?): String? {
        if (urlList == null) return null
        for (item in urlList.list) {
            val u = (item as? JsonValue.Str)?.value ?: continue
            if (u.isNotBlank() && (u.startsWith("http://") || u.startsWith("https://"))) {
                return u
            }
        }
        return null
    }

    /**
     * Converts VideoPost into QualityOptions.Format instances compatible with engine download.
     */
    fun toQualityFormats(post: VideoPost): List<QualityOptions.Format> {
        val parts = mutableListOf<String>()
        val ua = post.userAgent ?: DEFAULT_USER_AGENT
        parts.add("\"User-Agent\":\"$ua\"")
        parts.add("\"Referer\":\"https://www.tiktok.com/\"")
        if (!post.cookies.isNullOrBlank()) {
            val escapedCookie = post.cookies.replace("\"", "\\\"")
            parts.add("\"Cookie\":\"$escapedCookie\"")
        }
        val headersJson = "{" + parts.joinToString(",") + "}"

        return post.formats.map { f ->
            QualityOptions.Format(
                id = "tiktok-${f.gearName ?: f.height}",
                url = f.url,
                ext = "mp4",
                protocol = "https",
                width = f.width,
                height = f.height,
                fps = null,
                note = f.gearName,
                vcodec = f.codec ?: "h264",
                acodec = "aac",
                sizeBytes = null,
                tbr = f.bitrate?.let { it.toDouble() / 1000.0 },
                headersJson = headersJson
            )
        }
    }

    /** Reject recommendations and redirects to another post. */
    internal fun matchesPost(url: String, post: VideoPost): Boolean {
        val page = BrowserLinks.videoPage(url) ?: return false
        return isTikTokUrl(page) && page.substringAfterLast('/') == post.id
    }

    /**
     * Fallback probe using the platform in-app WebView on Android.
     */
    suspend fun probeWithWebView(context: Context, url: String): Probe? {
        if (!trustedPage(url)) return null
        return withContext(Dispatchers.Main) {
            suspendCancellableCoroutine { continuation ->
                var webView: WebView? = null
                val handler = Handler(Looper.getMainLooper())
                var finished = false

                val cleanup = {
                    try {
                        webView?.stopLoading()
                        webView?.destroy()
                    } catch (_: Exception) {}
                    webView = null
                }

                val timeoutRunnable = Runnable {
                    if (!finished) {
                        android.util.Log.w("DFTikTok", "WebView timed out")
                        finished = true
                        cleanup()
                        if (continuation.isActive) continuation.resume(null)
                    }
                }
                handler.postDelayed(timeoutRunnable, 15000)

                continuation.invokeOnCancellation {
                    handler.post {
                        finished = true
                        handler.removeCallbacks(timeoutRunnable)
                        cleanup()
                    }
                }

                try {
                    val view = WebView(context.applicationContext)
                    webView = view
                    val settings = view.settings
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    settings.allowFileAccess = false
                    settings.allowContentAccess = false
                    settings.mixedContentMode = android.webkit.WebSettings.MIXED_CONTENT_NEVER_ALLOW
                    settings.userAgentString = WEBVIEW_USER_AGENT

                    view.webViewClient = object : WebViewClient() {
                        // TikTok's mobile page tries to open its app (snssdk1233://): stay on the page.
                        override fun shouldOverrideUrlLoading(v: WebView?, request: android.webkit.WebResourceRequest?): Boolean {
                            return !trustedPage(request?.url?.toString() ?: return true)
                        }
                        override fun onPageFinished(v: WebView?, pageUrl: String?) {
                            if (finished) return
                            val js = "(function(){ return document.getElementById('__UNIVERSAL_DATA_FOR_REHYDRATION__')?.textContent || document.getElementById('SIGI_STATE')?.textContent || ''; })();"
                            if (pageUrl == null || !trustedPage(pageUrl)) return
                            lateinit var poll: Runnable
                            poll = Runnable {
                                if (finished || view.url != pageUrl) return@Runnable
                                view.evaluateJavascript(js) { result ->
                                    if (finished || view.url != pageUrl) return@evaluateJavascript
                                    if (result == null || result == "null" || result.length <= 20) {
                                        handler.postDelayed(poll, 1000)
                                        return@evaluateJavascript
                                    }
                                    finished = true
                                    handler.removeCallbacks(timeoutRunnable)
                                    val post = parseWebViewResult(result, null)?.takeIf {
                                        matchesPost(BrowserLinks.videoPage(url) ?: pageUrl, it)
                                    }
                                    cleanup()
                                    if (post != null) {
                                        val formats = toQualityFormats(post).mapNotNull { format ->
                                            val target = BrowserLinks.networkUrl(format.url) ?: return@mapNotNull null
                                            if (!target.startsWith("https://")) return@mapNotNull null
                                            // Ask Android only for cookies scoped to the actual playback URL.
                                            val cookie = if (isTikTokUrl(target)) CookieManager.getInstance().getCookie(target) else null
                                            if (cookie.isNullOrBlank()) format else format.copy(headersJson =
                                                org.json.JSONObject(format.headersJson!!).put("Cookie", cookie).toString())
                                        }
                                        val options = QualityOptions.forPage(url, formats)
                                        if (options.isNotEmpty() && continuation.isActive) {
                                            continuation.resume(Probe(url, post.title, options))
                                            return@evaluateJavascript
                                        }
                                    }
                                    if (continuation.isActive) continuation.resume(null)
                                }
                            }
                            handler.post(poll)
                        }
                    }
                    view.loadUrl(url)
                } catch (_: Exception) {
                    if (!finished) {
                        finished = true
                        handler.removeCallbacks(timeoutRunnable)
                        cleanup()
                        if (continuation.isActive) continuation.resume(null)
                    }
                }
            }
        }
    }

    // Pure Kotlin JSON AST and recursive descent parser
    sealed class JsonValue {
        data class Obj(val map: Map<String, JsonValue>) : JsonValue()
        data class Arr(val list: List<JsonValue>) : JsonValue()
        data class Str(val value: String) : JsonValue()
        data class Num(val value: Double) : JsonValue()
        data class Bool(val value: Boolean) : JsonValue()
        object NullVal : JsonValue()

        fun obj(key: String): Obj? = (this as? Obj)?.map?.get(key) as? Obj
        fun arr(key: String): Arr? = (this as? Obj)?.map?.get(key) as? Arr
        fun str(key: String): String? = ((this as? Obj)?.map?.get(key) as? Str)?.value
        fun num(key: String): Double? = ((this as? Obj)?.map?.get(key) as? Num)?.value
        fun int(key: String): Int? = num(key)?.toInt()
        fun long(key: String): Long? = num(key)?.toLong()
    }

    private class JsonParser(private val s: String) {
        private var i = 0

        fun parse(): JsonValue? {
            skip()
            if (i >= s.length) return null
            return parseVal()
        }

        private fun skip() {
            while (i < s.length && s[i].isWhitespace()) i++
        }

        private fun parseVal(): JsonValue? {
            skip()
            if (i >= s.length) return null
            return when (s[i]) {
                '{' -> parseObj()
                '[' -> parseArr()
                '"' -> parseStr()
                't', 'f' -> parseBool()
                'n' -> parseNull()
                else -> parseNum()
            }
        }

        private fun parseObj(): JsonValue.Obj? {
            i++ // '{'
            val map = mutableMapOf<String, JsonValue>()
            skip()
            if (i < s.length && s[i] == '}') { i++; return JsonValue.Obj(map) }
            while (i < s.length) {
                skip()
                if (i >= s.length || s[i] != '"') return null
                val key = parseStr()?.value ?: return null
                skip()
                if (i >= s.length || s[i] != ':') return null
                i++ // ':'
                val v = parseVal() ?: return null
                map[key] = v
                skip()
                if (i < s.length && s[i] == ',') { i++; continue }
                if (i < s.length && s[i] == '}') { i++; break }
            }
            return JsonValue.Obj(map)
        }

        private fun parseArr(): JsonValue.Arr? {
            i++ // '['
            val list = mutableListOf<JsonValue>()
            skip()
            if (i < s.length && s[i] == ']') { i++; return JsonValue.Arr(list) }
            while (i < s.length) {
                val v = parseVal() ?: return null
                list.add(v)
                skip()
                if (i < s.length && s[i] == ',') { i++; continue }
                if (i < s.length && s[i] == ']') { i++; break }
            }
            return JsonValue.Arr(list)
        }

        private fun parseStr(): JsonValue.Str? {
            i++ // '"'
            val sb = StringBuilder()
            while (i < s.length) {
                val c = s[i++]
                if (c == '"') return JsonValue.Str(sb.toString())
                if (c == '\\' && i < s.length) {
                    when (val esc = s[i++]) {
                        '"' -> sb.append('"')
                        '\\' -> sb.append('\\')
                        '/' -> sb.append('/')
                        'b' -> sb.append('\b')
                        'f' -> sb.append('\u000c')
                        'n' -> sb.append('\n')
                        'r' -> sb.append('\r')
                        't' -> sb.append('\t')
                        'u' -> {
                            if (i + 4 <= s.length) {
                                val hex = s.substring(i, i + 4)
                                i += 4
                                hex.toIntOrNull(16)?.let { sb.append(it.toChar()) }
                            }
                        }
                        else -> sb.append(esc)
                    }
                } else {
                    sb.append(c)
                }
            }
            return JsonValue.Str(sb.toString())
        }

        private fun parseNum(): JsonValue.Num? {
            val start = i
            if (i < s.length && (s[i] == '-' || s[i] == '+')) i++
            while (i < s.length && (s[i].isDigit() || s[i] == '.' || s[i] == 'e' || s[i] == 'E' || s[i] == '+' || s[i] == '-')) {
                i++
            }
            val numStr = s.substring(start, i)
            val d = numStr.toDoubleOrNull() ?: return null
            return JsonValue.Num(d)
        }

        private fun parseBool(): JsonValue.Bool? {
            if (s.startsWith("true", i)) { i += 4; return JsonValue.Bool(true) }
            if (s.startsWith("false", i)) { i += 5; return JsonValue.Bool(false) }
            return null
        }

        private fun parseNull(): JsonValue? {
            if (s.startsWith("null", i)) { i += 4; return JsonValue.NullVal }
            return null
        }
    }
}
