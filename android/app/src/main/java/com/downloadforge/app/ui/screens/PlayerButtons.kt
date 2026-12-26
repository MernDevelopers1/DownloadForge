package com.downloadforge.app.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.downloadforge.app.extractor.BrowserLinks
import com.downloadforge.app.extractor.InstagramMedia
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.theme.LocalDfColours
import org.json.JSONArray
import kotlin.math.abs
import kotlin.math.roundToInt

/** A visible player, with bounds relative to WebView's visual viewport. */
internal data class PlayerAnchor(
    val bounds: Rect,
    val audio: Boolean,
    val files: List<MediaItem>,
    val lookup: String?,
) {
    fun matches(other: PlayerAnchor): Boolean =
        audio == other.audio && lookup == other.lookup &&
            (lookup != null || files.map { it.url } == other.files.map { it.url }) &&
            abs(bounds.right - other.bounds.right) < .05f && abs(bounds.top - other.bounds.top) < .05f
}

internal fun playerAnchors(
    rows: JSONArray?, current: String, indexed: Map<Int, MediaItem>, page: String?, hasProtectedPlayer: Boolean
): List<PlayerAnchor> = buildList {
    if (rows == null) return@buildList
    val count = (0 until minOf(8, rows.length())).count { rows.optJSONArray(it)?.optString(0) == "VIDEO" }
    for (i in 0 until minOf(8, rows.length())) {
        val row = rows.optJSONArray(i) ?: continue
        val type = row.optString(0)
        if (type !in setOf("VIDEO", "AUDIO", "FRAME", "CARD")) continue
        val coords = (1..4).map { row.optDouble(it).toFloat() }
        if (!coords.all { it in 0f..1f }) continue
        val bounds = Rect(coords[0], coords[1], coords[2], coords[3])
        if (bounds.isEmpty) continue
        val ids = row.optJSONArray(5) ?: continue
        val files = (0 until minOf(20, ids.length())).mapNotNull { indexed[ids.optInt(it, -1)] }
            .filter { it.kind.name == type }.distinctBy { it.url }
        val links = row.optJSONArray(6) ?: continue
        val posts = (0 until minOf(8, links.length())).mapNotNull { j ->
            val url = BrowserLinks.networkUrl(links.optString(j)) ?: return@mapNotNull null
            if (type == "FRAME") {
                BrowserLinks.videoPage(url)?.takeIf { it.startsWith("https://www.youtube.com/watch?") }
            } else if (BrowserLinks.sameHttpsOrigin(current, url)) {
                BrowserLinks.videoPage(url) ?: InstagramMedia.lookupPost(url)
            } else null
        }.distinct()
        // Never associate a group of different posts with a single player.
        if (posts.size > 1) continue
        val lookup = when {
            hasProtectedPlayer || type == "AUDIO" -> null
            posts.isNotEmpty() -> posts.single()
            type != "VIDEO" -> null
            page != null && count == 1 -> page
            files.isEmpty() && count == 1 && (row.optBoolean(7) || ids.length() > 0) -> current
            else -> null
        }
        if (lookup == null && files.isEmpty()) continue
        if (page != null && type == "VIDEO" && lookup == null) continue
        add(PlayerAnchor(bounds, type == "AUDIO", files, lookup))
    }
}

@Composable
internal fun PlayerButtons(players: List<PlayerAnchor>, select: (PlayerAnchor) -> Unit) {
    if (players.isEmpty()) return
    val colours = LocalDfColours.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val width = constraints.maxWidth
        val height = constraints.maxHeight
        val target = with(androidx.compose.ui.platform.LocalDensity.current) { 48.dp.roundToPx() }
        val margin = target / 8
        val placed = mutableListOf<IntOffset>()
        players.forEachIndexed { index, player ->
            val bounds = player.bounds
            val top = (bounds.top * height).roundToInt()
            val right = (bounds.right * width).roundToInt()
            if (bounds.width * width < target * 2) return@forEachIndexed
            // Keep the video transport controls and the audio seek bar usable.
            val y = if (player.audio) top - target else top + margin
            if (y < 0 || y + target > height || (!player.audio && bounds.height * height < target * 1.8f)) {
                return@forEachIndexed
            }
            val pos = IntOffset(right - target - margin, y)
            if (placed.any { abs(it.x - pos.x) < target && abs(it.y - pos.y) < target }) return@forEachIndexed
            placed.add(pos)
            val kind = if (player.audio) "audio" else "video"
            IconButton(
                onClick = { select(player) },
                modifier = Modifier.absoluteOffset { pos }.size(48.dp).testTag("player-download-$index")
            ) {
                Surface(
                    shape = CircleShape, color = colours.primary, shadowElevation = 3.dp,
                    border = BorderStroke(1.dp, colours.onPrimary.copy(alpha = .65f))
                ) {
                    Icon(
                        DfIcons.Download, "Download $kind ${index + 1}",
                        modifier = Modifier.size(38.dp).padding(8.dp), tint = colours.onPrimary
                    )
                }
            }
        }
    }
}
