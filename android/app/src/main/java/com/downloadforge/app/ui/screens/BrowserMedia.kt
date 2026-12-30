package com.downloadforge.app.ui.screens

import android.webkit.URLUtil
import android.webkit.WebView
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.downloadforge.app.R
import com.downloadforge.app.extractor.BrowserLinks
import com.downloadforge.app.extractor.InstagramMedia
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.theme.LocalDfColours
import java.net.URI
import kotlin.math.roundToInt
import kotlin.coroutines.resume
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray

internal enum class MediaKind { VIDEO, AUDIO, IMAGE }
internal data class MediaItem(val url: String, val kind: MediaKind, val height: Int, val silent: Boolean = false)
internal data class MediaScan(
    val items: List<MediaItem> = emptyList(),
    val player: Boolean = false,
    val post: String? = null,
    val postVideo: Boolean = false,
    val videoPage: String? = null,
    val players: List<PlayerAnchor> = emptyList()
) {
    val count get() = items.count { it.kind != MediaKind.IMAGE }

    fun suggestedName(item: MediaItem): String? {
        if (!postVideo || post == null) return null
        val code = InstagramMedia.shortcode(post) ?: return null
        val quality = if (item.height > 0) "_" + item.height + "p" else ""
        return "Instagram_$code$quality.mp4"
    }
}

// On an explicit media request, prefer the active post's declared MP4 files
// over nearby autoplay elements. Never return the page JSON to Android.
private const val POST_FILES = """
    if (!protectedPlayer && location.protocol === 'https:' &&
        /^(www[.]|m[.])?instagram[.]com$/i.test(location.hostname)) {
        const code = '__CODE__', id = '__ID__';
        const clips = [], urls = new Set();
        let remaining = 120000, bytes = 8000000;
        for (const node of document.querySelectorAll('script[type="application/json"]')) {
            const text = node.textContent;
            if ((!text.includes('"video_versions"') && !text.includes('"video_url"')) ||
                (!text.includes(code) && !text.includes(id))) continue;
            bytes -= text.length;
            if (bytes < 0 || remaining <= 0) break;
            const stack = [];
            try { stack.push(JSON.parse(text)); } catch { continue; }
            while (stack.length && remaining-- > 0) {
                const item = stack.pop();
                if (item === null || typeof item !== 'object') continue;
                if (Array.isArray(item.video_versions) || typeof item.video_url === 'string') {
                    // A Reel can use the GraphQL video_url shape instead of video_versions.
                    // An explicit shortcode takes precedence over less specific numeric IDs.
                    const key = item.code || item.shortcode;
                    const matches = key ? key === code :
                        item.pk === id || (typeof item.id === 'string' && item.id.split('_')[0] === id);
                    if (!matches || item.is_video_encrypted || item.is_drm_protected) continue;
                    const variants = Array.isArray(item.video_versions) ? item.video_versions.slice(0, 20) : [];
                    if (typeof item.video_url === 'string') variants.push({
                        url:item.video_url, width:item.dimensions?.width, height:item.dimensions?.height
                    });
                    for (const file of variants) {
                        if (!file || typeof file.url !== 'string' || file.url.length > 16384 ||
                            urls.has(file.url) || clips.length >= 20) continue;
                        let url;
                        try { url = new URL(file.url); } catch { continue; }
                        if (url.protocol !== 'https:' || url.username || url.password || url.port || !/[.](cdninstagram[.]com|fbcdn[.]net)$/i.test(url.hostname) ||
                            !/[.]mp4$/i.test(url.pathname) || url.searchParams.has('bytestart') ||
                            url.searchParams.has('byteend')) continue;
                        urls.add(file.url);
                        clips.push([file.url, 'VIDEO', Math.min(file.width, file.height) || 0, item.has_audio === false]);
                    }
                    continue;
                }
                for (const value of Object.values(item)) {
                    if (value && typeof value === 'object' && stack.length < remaining) stack.push(value);
                }
            }
            if (clips.length) return [clips, false, false, true];
        }
    }
"""

// Read the current document only. No JS bridge, network interception, cookie
// access, media fetching or changes to the website. Treat the result as untrusted.
private const val SCAN = """(() => {
    const files = [], seen = new Map(), players = [];
    let player = false, protectedPlayer = false;
    function add(url, kind, height) {
        if (!url || url.length > 16384) return;
        if (/^blob:/i.test(url)) { player = true; return; }
        if (!/^https?:/i.test(url)) return;
        if (seen.has(url)) return seen.get(url);
        if (files.length >= 20) return;
        seen.set(url, files.length);
        return files.push([url, kind, height || 0]) - 1;
    }
    // Visual viewport coordinates also account for pinch zoom and horizontal panning.
    const vp = window.visualViewport;
    const w = vp ? vp.width : innerWidth, h = vp ? vp.height : innerHeight;
    const x = vp ? vp.offsetLeft : 0, y = vp ? vp.offsetTop : 0;
    function anchor(el, kind, ids, stream) {
        if (players.length >= 8 || w <= 0 || h <= 0 || !el.getClientRects().length) return;
        const r = el.getBoundingClientRect();
        const l = Math.max(0, r.left - x), t = Math.max(0, r.top - y);
        const b = Math.min(h, r.bottom - y), right = Math.min(w, r.right - x);
        if (right-l < 80 || b-t < 30 || r.top < y-4) return;
        const style = getComputedStyle(el);
        if (style.visibility !== 'visible' || Number(style.opacity) < 0.1) return;
        // Social players often render a full-size gesture layer above the video.
        // A modal covering the player is different: don't put a button over it.
        const px = right-24+x, py = t+Math.min(24,(b-t)/2)+y;
        const root = el.getRootNode();
        const hit = (root.elementFromPoint ? root : document).elementFromPoint(px,py);
        if (!hit || el.closest('[hidden],[aria-hidden="true"]')) return;
        const modal = hit.closest('dialog,[role="dialog"],[aria-modal="true"]');
        if (modal && !modal.contains(el)) return;
        if (hit !== el && !el.contains(hit)) {
            let group = el.parentElement;
            for (let depth=0; group && depth<4 && !group.contains(hit); depth++) group=group.parentElement;
            const sibling = group && group !== document.body && group !== document.documentElement && group.contains(hit);
            if (!sibling && !document.elementsFromPoint(px,py).includes(el)) return;
        }
        const links = [];
        if (kind === "FRAME") links.push(el.src);
        else {
            const wrapping = el.closest('a[href]');
            const post = el.closest('article,[role="article"],ytd-rich-item-renderer,ytm-video-with-context-renderer');
            if (wrapping) links.push(wrapping.href);
            else if (post && post.querySelectorAll("video").length === 1) {
                for (const a of Array.from(post.querySelectorAll("a[href]")).slice(0,40)) {
                    if (a.origin === location.origin && /\/(watch|shorts|status|reels?|video|videos|p|tv)(\/|\?|$)/.test(a.href))
                        links.push(a.href);
                    if (links.length >= 8) break;
                }
            }
        }
        players.push([kind,l/w,t/h,right/w,b/h,ids,links.filter(a=>a.length<=512),stream]);
    }
    // Bound work on long feeds. Open shadow trees can contain the real player
    // even when the document only exposes a custom element.
    const roots = [document];
    let budget = 1200;
    for (let i=0; i<roots.length && budget>0 && roots.length<12; i++) {
        const walker = document.createTreeWalker(roots[i], NodeFilter.SHOW_ELEMENT);
        for (let el; budget-- > 0 && roots.length<12 && (el = walker.nextNode());) {
            if (el.shadowRoot) roots.push(el.shadowRoot);
        }
    }
    let visited = 0;
    for (const root of roots) for (const el of root.querySelectorAll("video, audio, iframe[src]")) {
        if (++visited > 120) break;
        if (el.tagName === "IFRAME") {
            if (/^https:\/\/(www\.)?youtube\.com\/embed\//i.test(el.src)) anchor(el,"FRAME",[],false);
            continue;
        }
        if (el.mediaKeys || el.srcObject) { protectedPlayer = true; continue; }
        const kind = el.tagName === "VIDEO" ? "VIDEO" : "AUDIO";
        const current = el.currentSrc || el.src;
        const side = Math.min(el.videoWidth, el.videoHeight) || el.videoHeight;
        const ids = [add(current, kind, side)];
        for (const source of el.querySelectorAll("source")) {
            const quality = Number.parseInt(source.getAttribute("data-height") || source.getAttribute("label"), 10);
            ids.push(add(source.src, kind, source.src === current && side ? side : quality || 0));
            if (ids.length >= 20) break;
        }
        anchor(el, kind, ids.filter(Number.isInteger), /^blob:/i.test(current));
    }
    // Only named video permalinks qualify. Android checks the exact host and ID.
    if (!protectedPlayer && /(^|[.])(youtube|tiktok|facebook|instagram|x|twitter)[.]com$/i.test(location.hostname)) {
        let cards = 0;
        for (const a of document.querySelectorAll('a[href*="/watch?"],a[href*="/shorts/"],a[href*="/video/"],a[href*="/videos/"],a[href*="/reel/"],a[href*="/reels/"]')) {
            if (players.length >= 8 || ++cards > 80) break;
            if (a.origin !== location.origin || a.querySelector('video,iframe')) continue;
            const cover = a.querySelector('img');
            if (cover && cover.clientWidth >= 120 && cover.clientHeight >= 86) anchor(cover,"CARD",[],false);
        }
    }
    /* POST_FILES */
    if (!protectedPlayer) {
        for (const meta of document.querySelectorAll('meta[property^="og:video"],meta[property^="og:audio"]')) {
            if (/[.](mp4|mov|webm|m4v|ogv|m3u8|mpd)([?#]|$)/i.test(meta.content)) add(meta.content, "VIDEO");
            else if (/[.](mp3|m4a|ogg|opus|wav|aac|flac)([?#]|$)/i.test(meta.content)) add(meta.content, "AUDIO");
        }
    }
    if (/(^|[.])instagram[.]com$/i.test(location.hostname)) {
        for (const image of document.querySelectorAll("article img")) {
            if (files.length >= 20) break;
            if (image.naturalWidth >= 320 && image.naturalHeight >= 240 && image.getClientRects().length)
                add(image.currentSrc, "IMAGE");
        }
    }
    return [files, player, protectedPlayer, false, players];
})()"""

private fun parseScan(raw: String?, current: String): MediaScan {
    if (raw == null || raw.length > 400000) return MediaScan()
    val result = runCatching { JSONArray(raw) }.getOrNull() ?: return MediaScan()
    val rows = result.optJSONArray(0) ?: return MediaScan()
    var player = result.optBoolean(1)
    val post = if (result.optBoolean(2)) null else InstagramMedia.lookupPost(current)
    val postVideo = result.optBoolean(3) && post != null
    val indexed = mutableMapOf<Int, MediaItem>()
    val items = buildList {
        for (i in 0 until minOf(rows.length(), 20)) {
            val row = rows.optJSONArray(i) ?: continue
            val url = BrowserLinks.networkUrl(row.optString(0)) ?: continue
            val kind = MediaKind.entries.firstOrNull { it.name == row.optString(1) } ?: continue
            if (postVideo) {
                val uri = URI(url)
                val host = uri.host.lowercase()
                if (kind != MediaKind.VIDEO || uri.scheme != "https" || uri.port !in setOf(-1, 443) ||
                    !(host.endsWith(".cdninstagram.com") || host.endsWith(".fbcdn.net")) ||
                    !uri.path.endsWith(".mp4", true)) continue
            }
            if (BrowserLinks.manifest(url)) {
                player = true
                continue
            }
            val height = row.optInt(2).takeIf { it in 1..16384 } ?: 0
            val item = MediaItem(url, kind, height, silent = postVideo && row.optBoolean(3))
            indexed[i] = item
            add(item)
        }
    }
    val videoPage = if (result.optBoolean(2)) null else BrowserLinks.videoPage(current)
    val anchors = playerAnchors(result.optJSONArray(4), current, indexed, videoPage ?: post, result.optBoolean(2))
    return MediaScan(items.distinctBy { it.url }, player, post, postVideo, videoPage, anchors)
}

// A player can update the timestamp or tracking query during a scan. Only a
// recognized, unchanged post on the same origin may retain the page button.
internal fun samePlayerPage(a: String, b: String?): Boolean {
    if (b == null) return false
    if (a == b) return true
    if (!BrowserLinks.sameHttpsOrigin(a, b)) return false
    val target = InstagramMedia.lookupPost(a) ?: BrowserLinks.videoPage(a) ?: return false
    return target == (InstagramMedia.lookupPost(b) ?: BrowserLinks.videoPage(b))
}

internal fun findPageMedia(web: WebView, inspectPost: Boolean = true, onResult: (String, MediaScan) -> Unit) {
    val current = BrowserLinks.networkUrl(web.url) ?: return
    val code = if (inspectPost) InstagramMedia.lookupPost(current)?.let(InstagramMedia::shortcode)
        ?.takeIf { it.length <= 32 } else null
    // The shortcode parser accepts only ASCII letters, digits, hyphen and underscore.
    val script = if (code == null) SCAN else SCAN.replace("/* POST_FILES */",
        POST_FILES.replace("__CODE__", code).replace("__ID__", InstagramMedia.mediaId(code)))
    web.evaluateJavascript(script) { result ->
        if (samePlayerPage(current, web.url)) onResult(current, parseScan(result, current))
    }
}

// Rescan for players inserted after load. Only one read is in flight, and
// leaving the tab, locking the phone or backgrounding the app stops polling.
@Composable
internal fun BoxScope.MediaDownloadButton(
    web: WebView, page: String, selectPlayer: (PlayerAnchor) -> Unit, open: () -> Unit
) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val target = remember(page) { InstagramMedia.lookupPost(page) ?: BrowserLinks.videoPage(page) ?: page }
    var scan by remember(web, target) { mutableStateOf(MediaScan()) }
    var scroll by remember(web, page) { mutableIntStateOf(0) }
    DisposableEffect(web) {
        web.setOnScrollChangeListener { _, _, _, _, _ -> scroll++ }
        onDispose { web.setOnScrollChangeListener(null) }
    }
    LaunchedEffect(web, page, lifecycle, scroll) {
        if (scroll > 0) {
            scan = scan.copy(players = emptyList())
            delay(110)
        }
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (isActive) {
                if (!samePlayerPage(page, web.url)) {
                    scan = MediaScan()
                    delay(350)
                    continue
                }
                val next = withTimeoutOrNull(3000) {
                    suspendCancellableCoroutine<MediaScan> { continuation ->
                        findPageMedia(web, inspectPost = false) { _, result ->
                            if (continuation.isActive) continuation.resume(result)
                        }
                    }
                }
                scan = next ?: MediaScan(post = scan.post, videoPage = scan.videoPage)
                delay(if (scan.players.isEmpty()) 1800 else 850)
            }
        }
    }
    PlayerButtons(scan.players) { selected ->
        // Revalidate after scrolling, SPA navigation or a feed replacing a player.
        if (samePlayerPage(page, web.url)) findPageMedia(web, inspectPost = false) { current, latest ->
            if (samePlayerPage(page, current)) {
                scan = latest
                latest.players.firstOrNull { it.matches(selected) }?.let(selectPlayer)
            }
        }
    }
    val lookupOnly = scan.count == 0 && !scan.player
    if (lookupOnly && scan.post == null && scan.videoPage == null) return
    val c = LocalDfColours.current
    BoxWithConstraints(Modifier.align(Alignment.BottomEnd).fillMaxHeight().padding(16.dp)) {
        val limit = with(LocalDensity.current) { (maxHeight - 56.dp).toPx().coerceAtLeast(0f) }
        var offset by remember { mutableFloatStateOf(0f) }
        FloatingActionButton(
            onClick = open, shape = CircleShape, containerColor = c.primary, contentColor = c.onPrimary,
            modifier = Modifier.align(Alignment.BottomEnd)
                .offset { IntOffset(0, offset.coerceIn(-limit, 0f).roundToInt()) }
                .pointerInput(limit) {
                    detectVerticalDragGestures { change, dy ->
                        change.consume()
                        offset = (offset + dy).coerceIn(-limit, 0f)
                    }
                }.testTag("media-download")
        ) {
            BadgedBox(badge = {
                if (scan.videoPage == null && scan.count > 1) Badge(containerColor = c.surface, contentColor = c.text) {
                    Text(scan.count.toString())
                }
            }) {
                val action = when {
                    scan.videoPage != null -> "Choose video quality"
                    lookupOnly -> "Check Instagram post"
                    else -> "Download media"
                }
                Icon(DfIcons.Download, action,
                    modifier = Modifier.size(27.dp))
            }
        }
    }
}

@Composable
internal fun MediaChoices(scan: MediaScan, dismiss: () -> Unit, review: (String) -> Unit, more: () -> Unit) {
    val checkPost = scan.post != null && scan.count == 0
    BrowserPanel(if (checkPost) "Instagram post" else "Download media", dismiss) {
        val c = LocalDfColours.current
        val hint = when {
            checkPost -> "Instagram has not shown a direct video yet. Check this post for formats, or sign in on Instagram and play it first."
            scan.items.isEmpty() -> "This player streams media. Check the page for available formats."
            else -> "Choose a file to review before downloading."
        }
        Text(hint, color = c.muted, fontSize = 14.sp)
        scan.items.forEach { item ->
            val (icon, label) = when (item.kind) {
                MediaKind.VIDEO -> DfIcons.Play to "Video"
                MediaKind.AUDIO -> DfIcons.Note to "Audio"
                MediaKind.IMAGE -> DfIcons.Camera to "Image"
            }
            val uri = URI(item.url)
            val name = scan.suggestedName(item) ?: BrowserLinks.safeName(URLUtil.guessFileName(item.url, null, null)) ?: "Media file"
            val format = uri.path.orEmpty().substringAfterLast('.', "").takeIf {
                it.matches(Regex("[a-zA-Z0-9]{2,5}"))
            }?.uppercase()
            val title = listOfNotNull(
                label, format, item.height.takeIf { it > 0 }?.let { "${it}p" },
                if (item.silent) "No audio" else null
            ).joinToString("  /  ")
            ToolRow(icon, title, "${uri.host}  /  $name") { review(item.url) }
        }
        OutlinedButton(onClick = more, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text(if (checkPost) "Check Instagram post" else stringResource(R.string.browser_more))
        }
    }
}
