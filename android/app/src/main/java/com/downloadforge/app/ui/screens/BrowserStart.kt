package com.downloadforge.app.ui.screens

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.extractor.BrowserLinks
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.theme.*
import java.net.URI
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import com.downloadforge.app.ui.model.SignInSite

// A shortcut stores exactly the public origin. Never save query strings or signed links.
internal fun shortcutOrigin(raw: String): String? {
    val text = raw.trim()
    if (!text.contains('.') || text.any { it.isWhitespace() }) return null
    val uri = URI(BrowserLinks.address(text) ?: return null)
    if (uri.host == null || uri.rawUserInfo != null) return null
    return "${uri.scheme.lowercase()}://${uri.rawAuthority.lowercase()}/"
}

private data class Site(val label: String, val url: String, val tile: SignInSite? = null)
private val favorites = listOf(
    Site("Instagram", "https://www.instagram.com/", SignInSite.INSTAGRAM),
    Site("YouTube", "https://www.youtube.com/", SignInSite.YOUTUBE),
    Site("TikTok", "https://www.tiktok.com/", SignInSite.TIKTOK),
    Site("Facebook", "https://www.facebook.com/", SignInSite.FACEBOOK),
    Site("X", "https://x.com/", SignInSite.X),
    Site("Git", "https://git-scm.com/install/windows"),
    Site("ChatGPT", "https://chatgpt.com/")
)

@Composable
internal fun BrowserStart(
    navigate: (String) -> Unit,
    addressField: @Composable () -> Unit,
    onHelp: () -> Unit
) {
    val c = LocalDfColours.current
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("browser_sites", 0) }
    var saved by remember {
        mutableStateOf(prefs.getString("origins", "").orEmpty().lines().mapNotNull(::shortcutOrigin).distinct())
    }
    var adding by remember { mutableStateOf(false) }
    var editing by remember { mutableStateOf(false) }
    fun save(values: List<String>) {
        saved = values
        prefs.edit().putString("origins", values.joinToString("\n")).apply()
        if (values.isEmpty()) editing = false
    }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 18.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Column(Modifier.widthIn(max = 520.dp).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Spacer(Modifier.height(10.dp))
            BrowserEmblem()
            Text(buildAnnotatedString {
                append("Download")
                withStyle(SpanStyle(color = c.active)) { append("Forge") }
            }, color = c.text, fontWeight = FontWeight.Bold, fontSize = 29.sp, letterSpacing = (-1).sp)
            Spacer(Modifier.height(22.dp))
            addressField()
            Spacer(Modifier.height(22.dp))
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Quick access", Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                if (saved.isNotEmpty()) TextButton(onClick = { editing = !editing }) {
                    Text(if (editing) "Done" else "Edit", color = c.active)
                }
            }
            val all = favorites + saved.map { Site(URI(it).host.removePrefix("www."), it) } + Site("Add site", "")
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val columns = if (maxWidth < 300.dp || androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.25f) 3 else 4
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    all.chunked(columns).forEach { group ->
                        Row(Modifier.fillMaxWidth()) {
                            group.forEach { site ->
                                val remove = editing && site.url in saved
                                Column(
                                    Modifier.weight(1f).clip(DfCardShape).clickable {
                                        when {
                                            remove -> save(saved - site.url)
                                            site.url.isEmpty() -> adding = true
                                            else -> navigate(site.url)
                                        }
                                    }.padding(vertical = 7.dp),
                                    horizontalAlignment = Alignment.CenterHorizontally
                                ) {
                                    if (site.tile != null) SiteTile(site.tile, 48.dp)
                                    else Box(Modifier.size(48.dp).background(when {
                                        remove -> c.warningBg
                                        site.url.isEmpty() -> c.selection
                                        site.label == "Git" -> DfBrand.instagramStart.copy(alpha = 0.18f)
                                        site.label == "ChatGPT" -> c.successBg
                                        else -> c.raised
                                    }, RoundedCornerShape(14.dp)), contentAlignment = Alignment.Center) {
                                        when {
                                            remove -> Icon(DfIcons.Trash, "Remove ${site.label}", tint = c.dangerText)
                                            site.url.isEmpty() -> Icon(DfIcons.Plus, null, tint = c.active)
                                            site.label == "Git" -> Text("git", fontWeight = FontWeight.Bold, fontSize = 21.sp, color = c.text)
                                            site.label == "ChatGPT" -> Icon(DfIcons.Chat, null, tint = c.successText)
                                            else -> Text(site.label.take(1).uppercase(), fontWeight = FontWeight.Bold, fontSize = 21.sp)
                                        }
                                    }
                                    Spacer(Modifier.height(7.dp))
                                    Text(site.label, fontSize = 12.sp, lineHeight = 16.sp, maxLines = 1,
                                        overflow = TextOverflow.Ellipsis, color = if (remove) c.dangerText else c.text)
                                }
                            }
                            repeat(columns - group.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                }
            }
            Spacer(Modifier.height(22.dp))
            Row(Modifier.fillMaxWidth().clip(DfCardShape).background(c.surface)
                .border(1.dp, c.border, DfCardShape).clickable(onClick = onHelp).padding(14.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(40.dp).background(c.selection, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(DfIcons.Download, null, tint = c.active)
                }
                Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    Text("Download from a website", fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    Text("Files, images and videos", color = c.muted, fontSize = 13.sp)
                }
                Icon(DfIcons.Chevron, null, tint = c.muted)
            }
            Spacer(Modifier.height(20.dp))
        }
    }
    if (adding) {
        var name by remember { mutableStateOf("") }
        val origin = shortcutOrigin(name)
        val duplicate = origin != null && (origin in saved || favorites.any { shortcutOrigin(it.url) == origin })
        AlertDialog(onDismissRequest = { adding = false }, title = { Text("Add site") },
            text = {
                OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true,
                    modifier = Modifier.testTag("shortcut-url"), label = { Text("Website address") },
                    placeholder = { Text("example.org") },
                    supportingText = { Text(when {
                        duplicate -> "Already in Quick access"
                        origin != null -> "Save $origin"
                        else -> "Only the website address is saved."
                    }) })
            },
            confirmButton = { TextButton(enabled = origin != null && !duplicate, onClick = {
                if (origin != null) save(saved + origin)
                adding = false
            }) { Text("Save") } },
            dismissButton = { TextButton(onClick = { adding = false }) { Text(stringResource(R.string.action_cancel)) } })
    }
}

@Composable
private fun BrowserEmblem() {
    val c = LocalDfColours.current
    Box(Modifier.fillMaxWidth().height(108.dp), contentAlignment = Alignment.Center) {
        Canvas(Modifier.fillMaxSize()) {
            val r = 39.dp.toPx()
            val o = center
            drawCircle(Brush.radialGradient(listOf(c.primary.copy(alpha = .26f), c.primary.copy(alpha = 0f)), o, r*2.6f), r*2.6f)
            for (i in -8..8) for (j in -2..2) {
                if (kotlin.math.abs(i) >= 3 && (i + 2*j) % 3 == 0) drawCircle(c.active.copy(alpha = .34f),
                    1.1.dp.toPx(), o + Offset(i*r*.48f,j*r*.44f))
            }
            drawCircle(Brush.linearGradient(listOf(c.secondary, c.primary, c.hero), o-Offset(r,r), o+Offset(r,r)), r)
            val line = Stroke(1.dp.toPx())
            val white = c.onPrimary.copy(alpha = .36f)
            for (w in listOf(.44f,.8f)) drawOval(white, o-Offset(r*w,r), Size(2*r*w,2*r), style=line)
            for (y in listOf(-.53f,0f,.53f)) {
                val w = r * kotlin.math.sqrt(1-y*y)
                drawLine(white, o+Offset(-w,r*y), o+Offset(w,r*y), 1.dp.toPx())
            }
            rotate(-19f) {
                val left = o-Offset(r*1.83f,r*.48f)
                val box = Size(r*3.66f,r*.96f)
                drawArc(c.secondary, -13f, 207f, false, left, box, style=Stroke(1.7.dp.toPx()))
                drawCircle(c.active, 3.dp.toPx(), o+Offset(-r*1.83f,0f))
                drawCircle(c.secondary, 2.dp.toPx(), o+Offset(r*1.83f,0f))
            }
        }
        Box(Modifier.offset(28.dp,26.dp).size(32.dp).background(c.text, CircleShape)
            .border(2.dp,c.background,CircleShape), contentAlignment = Alignment.Center) {
            Icon(DfIcons.Download, null, tint=c.background, modifier=Modifier.size(19.dp))
        }
    }
}
