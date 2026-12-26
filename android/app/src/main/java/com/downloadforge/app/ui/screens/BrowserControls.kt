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
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.focus.onFocusChanged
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
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType

internal class BrowserTab(start: String? = null) {
    var url by mutableStateOf(BrowserLinks.networkUrl(start))
    var history: android.os.Bundle? = null
    var pendingUrl by mutableStateOf<String?>(null)
}

internal class BrowserTabs(start: String? = null) {
    val items = mutableStateListOf(BrowserTab(start))
    var current by mutableStateOf(items.first())
        private set
    fun select(tab: BrowserTab) { if (tab in items) current = tab }
    val canOpen get() = items.size < 8

    fun open(url: String? = null) {
        val target = if (url == null) null else BrowserLinks.networkUrl(url) ?: return
        if (canOpen) {
            current = BrowserTab(target).also(items::add)
        } else if (target != null) {
            // An external link should never evict a tab. Prefer an unused start
            // page, otherwise navigate in place so Back can return to this site.
            val tab = items.firstOrNull { it.url == null && it.pendingUrl == null } ?: current
            tab.pendingUrl = target
            current = tab
        }
    }

    fun home() {
        val home = BrowserTab()
        items[items.indexOf(current)] = home
        current = home
    }
    fun close(tab: BrowserTab) {
        val index = items.indexOf(tab)
        if (index < 0) return
        if (items.size == 1) { home(); return }
        items.removeAt(index)
        if (current === tab) current = items[index.coerceAtMost(items.lastIndex)]
    }
}

@Composable
internal fun TabButton(tabs: BrowserTabs, onClick: () -> Unit) {
    val c = LocalDfColours.current
    IconButton(onClick = onClick, modifier = Modifier.testTag("browser-tabs").semantics { contentDescription = "Open tabs" }) {
        Box(Modifier.size(23.dp).border(2.dp, c.text, RoundedCornerShape(6.dp)), contentAlignment = Alignment.Center) {
            Text(tabs.items.size.toString(), fontWeight = FontWeight.Bold, fontSize = 13.sp, lineHeight = 15.sp)
        }
    }
}

@Composable
internal fun AddressBar(
    text: String, change: (String) -> Unit, home: Boolean, go: () -> Unit,
    modifier: Modifier = Modifier
) {
    val c = LocalDfColours.current
    var editing by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(28.dp)
    Row(
        modifier.heightIn(min = if (home) 58.dp else 48.dp).background(c.surface, shape)
            .border(1.dp, if (home) c.secondary.copy(alpha = .75f) else c.border, shape)
            .padding(start = 15.dp, end = 5.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (home) Icon(DfIcons.Search, null, tint = c.active, modifier = Modifier.size(21.dp))
        else Icon(DfIcons.Browser, "Website address", tint = c.active, modifier = Modifier.size(18.dp))
        BasicTextField(
            value = text, onValueChange = change, singleLine = true,
            modifier = Modifier.weight(1f).padding(start = 9.dp).heightIn(min = 48.dp).onFocusChanged { editing = it.isFocused }.testTag("browser-address"),
            textStyle = MaterialTheme.typography.bodyMedium.copy(color = c.text, fontSize = if (home) 15.sp else 14.sp),
            cursorBrush = SolidColor(c.active),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { go() }),
            decorationBox = { field ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (text.isEmpty()) Text(stringResource(R.string.browser_address), color = c.muted,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = if (home) 15.sp else 14.sp)
                    field()
                }
            }
        )
        if ((home || editing) && text.isNotEmpty()) IconButton(onClick = { change("") }) {
            Icon(DfIcons.Close, stringResource(R.string.browser_clear), tint = c.muted, modifier = Modifier.size(18.dp))
        }
        if (home || editing) Button(onClick = go, shape = shape, contentPadding = PaddingValues(horizontal = 10.dp),
            modifier = Modifier.defaultMinSize(minWidth = 48.dp).heightIn(min = 40.dp)) {
            Text(stringResource(R.string.browser_go), fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
internal fun PageTools(back: () -> Unit, forward: () -> Unit, canForward: Boolean, home: () -> Unit,
                       enabled: Boolean, media: () -> Unit, downloads: () -> Unit) {
    val c = LocalDfColours.current
    HorizontalDivider(color = c.border)
    Row(Modifier.fillMaxWidth().background(c.surface).padding(horizontal = 4.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = back) { Icon(DfIcons.Back, stringResource(R.string.browser_back)) }
        IconButton(onClick = forward, enabled = canForward) { Icon(DfIcons.Forward, stringResource(R.string.browser_forward)) }
        IconButton(onClick = home) { Icon(DfIcons.Home, "Browser home") }
        Button(onClick = media, enabled = enabled, modifier = Modifier.weight(1f).heightIn(min = 46.dp),
            contentPadding = PaddingValues(horizontal = 6.dp)) {
            Text(stringResource(R.string.browser_media), fontWeight = FontWeight.SemiBold)
        }
        IconButton(onClick = downloads) { Icon(DfIcons.Download, "View downloads") }
    }
}

@Composable
internal fun ToolRow(icon: ImageVector, title: String, detail: String, onClick: (() -> Unit)? = null) {
    val c = LocalDfColours.current
    Row(Modifier.fillMaxWidth().clip(DfCardShape)
        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
        .padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(44.dp).background(c.selection, DfControlShape), contentAlignment = Alignment.Center) {
            Icon(icon, null, tint = c.active)
        }
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(title, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(detail, color = c.muted, fontSize = 13.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
        if (onClick != null) Icon(DfIcons.Chevron, null, tint = c.muted)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun BrowserPanel(title: String, dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val c = LocalDfColours.current
    ModalBottomSheet(onDismissRequest = dismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = c.surface, contentColor = c.text) {
        Column(Modifier.fillMaxWidth().imePadding().verticalScroll(rememberScrollState())
            .padding(start = 20.dp, end = 20.dp, bottom = 20.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, Modifier.weight(1f), fontWeight = FontWeight.Bold, fontSize = 21.sp)
                IconButton(onClick = dismiss) { Icon(DfIcons.Close, "Close panel") }
            }
            content()
        }
    }
}

@Composable
internal fun TabList(tabs: BrowserTabs, dismiss: () -> Unit) {
    val c = LocalDfColours.current
    BrowserPanel("Open tabs", dismiss) {
        tabs.items.toList().forEach { item ->
            val title = item.url?.let { URI(it).host } ?: "Start page"
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp).clip(DfCardShape)
                .background(if (item === tabs.current) c.selection else c.raised),
                verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).clickable { tabs.select(item); dismiss() }.padding(16.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Icon(if (item.url == null) DfIcons.Home else DfIcons.Browser, null, tint = c.active)
                    Text(title, Modifier.padding(start = 12.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                IconButton(onClick = { tabs.close(item) }) { Icon(DfIcons.Close, "Close $title") }
            }
        }
        Spacer(Modifier.height(12.dp))
        Button(onClick = { tabs.open(); dismiss() }, enabled = tabs.canOpen,
            modifier = Modifier.fillMaxWidth().heightIn(min = 50.dp)) {
            Text(if (tabs.canOpen) "New tab" else "Close a tab to open another")
        }
    }
}
