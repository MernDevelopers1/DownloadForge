package com.downloadforge.app.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.ui.components.CapsLabel
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.components.DfLogo
import com.downloadforge.app.ui.components.ExtBadge
import com.downloadforge.app.ui.components.FilterPill
import com.downloadforge.app.ui.components.PrimaryButton
import com.downloadforge.app.ui.components.RoundIconButton
import com.downloadforge.app.ui.components.SecondaryButton
import com.downloadforge.app.ui.components.SegmentBar
import com.downloadforge.app.ui.model.DownloadRow
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.RowAction
import com.downloadforge.app.ui.model.RowKind
import com.downloadforge.app.ui.model.Tab
import com.downloadforge.app.ui.model.Totals
import com.downloadforge.app.ui.model.Units
import com.downloadforge.app.ui.theme.DfCardShape
import com.downloadforge.app.ui.theme.DfControlShape
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours

/** What the Downloads list does on a tap; the screen itself holds no state. */
class DownloadsActions(
    val onTab: (Tab) -> Unit = {},
    val onQuery: (String) -> Unit = {},
    val onSearch: (Boolean) -> Unit = {},
    val onOpenRow: (DownloadRow) -> Unit = {},
    val onRowAction: (DownloadRow) -> Unit = {},
    val onRemove: (DownloadRow) -> Unit = {},
)

/** Board "MobDownloads": header, total-speed card, filter chips, one card per download. */
@Composable
fun DownloadsScreen(
    rows: List<DownloadRow>,
    tab: Tab,
    query: String,
    searching: Boolean,
    actions: DownloadsActions,
    modifier: Modifier = Modifier,
    selectedId: String? = null,
    showLogo: Boolean = true,
) {
    val c = LocalDfColours.current
    val shown = DownloadRows.filter(rows, tab, if (searching) query else "")
    val totals = DownloadRows.totals(rows)
    Column(modifier.fillMaxSize().background(c.background).testTag("downloads-screen")) {
        Row(
            Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (searching) {
                OutlinedTextField(
                    value = query, onValueChange = actions.onQuery, singleLine = true,
                    placeholder = { Text(stringResource(R.string.search_hint)) },
                    shape = DfControlShape,
                    colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = c.primary, unfocusedBorderColor = c.border),
                    modifier = Modifier.weight(1f).testTag("search-field")
                )
                Spacer(Modifier.width(12.dp))
                RoundIconButton(DfIcons.Close, stringResource(R.string.close_search), { actions.onSearch(false) })
            } else {
                if (showLogo) {
                    DfLogo(36.dp)
                    Spacer(Modifier.width(12.dp))
                }
                Text(
                    stringResource(R.string.downloads_title), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = c.text,
                    modifier = Modifier.weight(1f).semantics { heading() }
                )
                RoundIconButton(DfIcons.Search, stringResource(R.string.search), { actions.onSearch(true) })
            }
        }
        TotalSpeedCard(totals, Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            val names = mapOf(Tab.ALL to R.string.tab_all, Tab.ACTIVE to R.string.tab_active, Tab.QUEUED to R.string.tab_queued, Tab.DONE to R.string.tab_done)
            for (t in Tab.entries) FilterPill(stringResource(names.getValue(t)), t == tab, { actions.onTab(t) })
        }
        if (shown.isEmpty()) {
            EmptyState(
                title = stringResource(
                    when {
                        rows.isEmpty() -> R.string.empty_title
                        tab != Tab.ALL || searching -> R.string.empty_title_filtered
                        else -> R.string.empty_title_other
                    }
                ),
                modifier = Modifier.weight(1f)
            )
        } else {
            // A new download lands on top: show it (user request 2026-11-25, watch its progress).
            val listState = androidx.compose.foundation.lazy.rememberLazyListState()
            val topId = shown.first().id
            androidx.compose.runtime.LaunchedEffect(topId) { listState.animateScrollToItem(0) }
            LazyColumn(
                Modifier.weight(1f).testTag("download-list"),
                state = listState,
                // Room under the last card for the Add button (board: it floats over the list).
                contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 96.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                items(shown, key = { it.id }) { row ->
                    if (row.kind == RowKind.FAILED) {
                        FailedCard(row, onRetry = { actions.onRowAction(row) }, onRemove = { actions.onRemove(row) }, onOpen = { actions.onOpenRow(row) })
                    } else {
                        DownloadCard(row, selected = row.id == selectedId, onOpen = { actions.onOpenRow(row) }, onAction = { actions.onRowAction(row) })
                    }
                }
            }
        }
    }
}

@Composable
fun TotalSpeedCard(totals: Totals, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    val speed = Units.speed(totals.speedBytes)
    Row(
        modifier.fillMaxWidth().clip(DfCardShape)
            .background(Brush.linearGradient(listOf(c.hero, c.surface)))
            .border(1.dp, c.border, DfCardShape).padding(16.dp).testTag("total-speed"),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f)) {
            CapsLabel(stringResource(R.string.total_speed))
            val number = speed.substringBeforeLast(' ')
            val unit = speed.substringAfterLast(' ')
            Text(
                buildAnnotatedString {
                    append(number)
                    withStyle(SpanStyle(fontSize = 15.sp, color = c.muted)) { append(" $unit") }
                },
                fontSize = 30.sp, fontWeight = FontWeight.Bold, color = c.active
            )
        }
        Column(horizontalAlignment = Alignment.End) {
            Text(stringResource(R.string.n_active, totals.active), fontFamily = DfMono, fontSize = 12.sp, color = c.text)
            Text(stringResource(R.string.n_queued, totals.queued), fontFamily = DfMono, fontSize = 12.sp, color = c.muted)
        }
    }
}

/** The mono line under a name: sizes and speed, "Queued · 2.1 GB", "Saved to Downloads · 142 MB". */
@Composable
fun rowMeta(row: DownloadRow): String = when (row.kind) {
    RowKind.RUNNING -> stringResource(R.string.meta_running, row.progressText, row.speedText)
    RowKind.QUEUED -> when {
        row.pending -> stringResource(R.string.meta_pending)
        row.sizeText.isEmpty() -> stringResource(R.string.meta_queued_only)
        else -> stringResource(R.string.meta_queued, row.sizeText)
    }
    RowKind.PAUSED -> stringResource(R.string.meta_paused, row.progressText)
    RowKind.DONE -> stringResource(R.string.meta_done, folderLabel(row.directory), row.sizeText)
    RowKind.FAILED -> failureText(row)
}

/** "Failed: no connection. 31% saved." or, with nothing saved, "Failed: no connection." */
@Composable
fun failureText(row: DownloadRow): String {
    val error = row.error ?: stringResource(R.string.failed_unknown)
    return row.savedPercent?.let { stringResource(R.string.failed_line, error, it) } ?: stringResource(R.string.failed_line_short, error)
}

@Composable
fun folderLabel(directory: String): String = DownloadRows.folderName(directory) ?: stringResource(R.string.folder_downloads)

@Composable
fun DownloadCard(row: DownloadRow, selected: Boolean, onOpen: () -> Unit, onAction: () -> Unit) {
    val c = LocalDfColours.current
    Column(
        Modifier.fillMaxWidth().clip(DfCardShape)
            .background(if (selected) c.selection else c.surface)
            .border(1.dp, if (selected) c.primary else c.border, DfCardShape)
            .clickable(onClick = onOpen)
            .padding(14.dp)
            .testTag("row-${row.id}")
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            ExtBadge(row.ext)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(row.name, fontSize = 15.sp, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(rowMeta(row), fontFamily = DfMono, fontSize = 12.sp, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.width(8.dp))
            val (icon, label) = when (row.action) {
                RowAction.PAUSE -> DfIcons.Pause to R.string.action_pause
                RowAction.START -> DfIcons.Play to R.string.action_start
                RowAction.OPEN -> DfIcons.Done to R.string.action_open
                RowAction.RETRY -> DfIcons.Retry to R.string.action_retry
                RowAction.STOP -> DfIcons.Close to R.string.action_cancel
            }
            RoundIconButton(icon, "${stringResource(label)} ${row.name}", onAction)
        }
        Spacer(Modifier.height(12.dp))
        SegmentBar(row.blocks)
    }
}

/** Board "MobEmpty": the failed download stays on top in the warning colours. */
@Composable
fun FailedCard(row: DownloadRow, onRetry: () -> Unit, onRemove: () -> Unit, onOpen: () -> Unit) {
    val c = LocalDfColours.current
    Column(
        Modifier.fillMaxWidth().clip(DfCardShape).background(c.warningBg)
            .border(1.dp, c.warningText, DfCardShape).clickable(onClick = onOpen).padding(14.dp)
            .testTag("failed-${row.id}")
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            ExtBadge(row.ext)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(row.name, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(rowMeta(row), fontSize = 12.sp, color = c.warningText, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PrimaryButton(stringResource(R.string.action_retry), onRetry, Modifier.weight(1f))
            SecondaryButton(stringResource(R.string.action_remove), onRemove, Modifier.weight(1f))
        }
    }
}

@Composable
fun EmptyState(title: String, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Column(
        modifier.fillMaxWidth().padding(horizontal = 32.dp).testTag("empty-state"),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        Icon(DfIcons.Download, contentDescription = null, tint = c.active, modifier = Modifier.size(64.dp))
        Spacer(Modifier.height(16.dp))
        Text(title, fontSize = 22.sp, fontWeight = FontWeight.Bold, color = c.text, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Text(stringResource(R.string.empty_text), fontSize = 14.sp, color = c.muted, textAlign = TextAlign.Center)
        Box(Modifier.height(48.dp))
    }
}
