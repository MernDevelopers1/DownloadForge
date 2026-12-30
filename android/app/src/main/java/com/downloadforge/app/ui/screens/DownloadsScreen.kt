package com.downloadforge.app.ui.screens

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import com.downloadforge.app.ui.model.Selection
import com.downloadforge.app.ui.model.SelectionTargets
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
    /** Multi-select: the new set of selected ids (long-press starts it, taps add and remove). */
    val onSelect: (Set<String>) -> Unit = {},
    val onStartSelected: () -> Unit = {},
    val onPauseSelected: () -> Unit = {},
    val onDeleteSelected: () -> Unit = {},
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
    selection: Set<String> = emptySet(),
) {
    val c = LocalDfColours.current
    val shown = DownloadRows.filter(rows, tab, if (searching) query else "")
    val totals = DownloadRows.totals(rows)
    val picked = Selection.rows(rows, selection)
    val selecting = picked.isNotEmpty()
    // In selection mode a tap adds or removes the row; otherwise it opens it. A long-press always selects.
    val tap: (DownloadRow) -> Unit = { row -> if (selecting) actions.onSelect(Selection.toggle(selection, row.id)) else actions.onOpenRow(row) }
    val longPress: (DownloadRow) -> Unit = { row -> actions.onSelect(Selection.toggle(selection, row.id)) }
    Column(modifier.fillMaxSize().background(c.background).testTag("downloads-screen")) {
        if (selecting) {
            SelectionHeader(picked.size, allShownPicked = shown.isNotEmpty() && shown.all { it.id in selection },
                onClear = { actions.onSelect(emptySet()) }, onToggleAll = { actions.onSelect(Selection.toggleAll(selection, shown)) })
        } else Row(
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
                    val check = if (selecting) row.id in selection else null
                    if (row.kind == RowKind.FAILED) {
                        FailedCard(row, onRetry = { actions.onRowAction(row) }, onRemove = { actions.onRemove(row) }, onOpen = { tap(row) },
                            checked = check, onLongPress = { longPress(row) })
                    } else {
                        DownloadCard(row, selected = check ?: (row.id == selectedId), onOpen = { tap(row) }, onAction = { actions.onRowAction(row) },
                            checked = check, onLongPress = { longPress(row) })
                    }
                }
            }
        }
        if (selecting) SelectionBar(Selection.targets(rows, selection), actions)
    }
}

/** Replaces the title while rows are selected: clear, "3 selected", select all. */
@Composable
private fun SelectionHeader(count: Int, allShownPicked: Boolean, onClear: () -> Unit, onToggleAll: () -> Unit) {
    val c = LocalDfColours.current
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 8.dp).testTag("selection-header"),
        verticalAlignment = Alignment.CenterVertically
    ) {
        RoundIconButton(DfIcons.Close, stringResource(R.string.selection_clear), onClear)
        Spacer(Modifier.width(12.dp))
        Text(
            androidx.compose.ui.res.pluralStringResource(R.plurals.selection_count, count, count), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = c.text,
            modifier = Modifier.weight(1f).semantics { heading(); liveRegion = LiveRegionMode.Polite }
        )
        RoundIconButton(
            DfIcons.SelectAll, stringResource(if (allShownPicked) R.string.selection_none else R.string.selection_all), onToggleAll,
            modifier = Modifier.testTag("select-all")
        )
    }
}

/** The actions for the selected rows; each shows how many rows it will act on. */
@Composable
private fun SelectionBar(targets: SelectionTargets, actions: DownloadsActions) {
    val c = LocalDfColours.current
    Row(
        Modifier.fillMaxWidth().background(c.backgroundDeep).padding(horizontal = 8.dp, vertical = 6.dp).testTag("selection-bar"),
        horizontalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        SelectionAction(DfIcons.Play, stringResource(R.string.action_start), targets.start.size, c.text, actions.onStartSelected, "selection-start")
        SelectionAction(DfIcons.Pause, stringResource(R.string.action_pause), targets.pause.size, c.text, actions.onPauseSelected, "selection-pause")
        SelectionAction(DfIcons.Trash, stringResource(R.string.action_delete), targets.delete.size, c.dangerText, actions.onDeleteSelected, "selection-delete")
    }
}

@Composable
private fun RowScope.SelectionAction(icon: ImageVector, label: String, count: Int, colour: Color, onClick: () -> Unit, tag: String) {
    val c = LocalDfColours.current
    val enabled = count > 0
    val tint = if (enabled) colour else c.muted.copy(alpha = 0.5f)
    Column(
        Modifier.weight(1f).heightIn(min = 56.dp).clip(DfControlShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(vertical = 6.dp).testTag(tag),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(22.dp))
        Spacer(Modifier.height(4.dp))
        Text(if (enabled) "$label ($count)" else label, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = tint)
    }
}

/** In selection mode the file badge becomes a check box: filled when the row is picked. */
@Composable
private fun BadgeOrCheck(row: DownloadRow, checked: Boolean?) {
    val c = LocalDfColours.current
    if (checked == null) {
        ExtBadge(row.ext)
    } else {
        Box(
            Modifier.size(40.dp).clip(DfControlShape)
                .background(if (checked) c.primary else c.raised)
                .border(1.5.dp, if (checked) c.primary else c.muted, DfControlShape),
            contentAlignment = Alignment.Center
        ) {
            if (checked) Icon(DfIcons.Done, contentDescription = null, tint = c.onPrimary, modifier = Modifier.size(22.dp))
        }
    }
}

/** Tap and long-press, plus what TalkBack says: "selected"/"not selected" while selecting. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Modifier.rowGestures(checked: Boolean?, onOpen: () -> Unit, onLongPress: () -> Unit): Modifier {
    val haptics = LocalHapticFeedback.current
    val selectLabel = stringResource(R.string.selection_select)
    return this
        .combinedClickable(
            onClick = onOpen,
            onLongClickLabel = selectLabel,
            onLongClick = { haptics.performHapticFeedback(HapticFeedbackType.LongPress); onLongPress() },
        )
        .then(if (checked != null) Modifier.semantics { selected = checked } else Modifier)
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
            Text(androidx.compose.ui.res.pluralStringResource(R.plurals.n_active, totals.active, totals.active), fontFamily = DfMono, fontSize = 12.sp, color = c.text)
            Text(androidx.compose.ui.res.pluralStringResource(R.plurals.n_queued, totals.queued, totals.queued), fontFamily = DfMono, fontSize = 12.sp, color = c.muted)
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
fun DownloadCard(
    row: DownloadRow, selected: Boolean, onOpen: () -> Unit, onAction: () -> Unit,
    checked: Boolean? = null, onLongPress: () -> Unit = {},
) {
    val c = LocalDfColours.current
    Column(
        Modifier.fillMaxWidth().clip(DfCardShape)
            .background(if (selected) c.selection else c.surface)
            .border(1.dp, if (selected) c.primary else c.border, DfCardShape)
            .rowGestures(checked, onOpen, onLongPress)
            .padding(14.dp)
            .testTag("row-${row.id}")
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            BadgeOrCheck(row, checked)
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
            // While selecting, the bar below acts on the rows; the row's own button is hidden.
            if (checked == null) RoundIconButton(icon, "${stringResource(label)} ${row.name}", onAction)
        }
        Spacer(Modifier.height(12.dp))
        SegmentBar(row.blocks)
    }
}

/** Board "MobEmpty": the failed download stays on top in the warning colours. */
@Composable
fun FailedCard(
    row: DownloadRow, onRetry: () -> Unit, onRemove: () -> Unit, onOpen: () -> Unit,
    checked: Boolean? = null, onLongPress: () -> Unit = {},
) {
    val c = LocalDfColours.current
    Column(
        Modifier.fillMaxWidth().clip(DfCardShape).background(if (checked == true) c.selection else c.warningBg)
            .border(1.dp, if (checked == true) c.primary else c.warningText, DfCardShape)
            .rowGestures(checked, onOpen, onLongPress).padding(14.dp)
            .testTag("failed-${row.id}")
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            BadgeOrCheck(row, checked)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(row.name, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(rowMeta(row), fontSize = 12.sp, color = if (checked == true) c.text else c.warningText, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (checked == null) {
            Spacer(Modifier.height(12.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PrimaryButton(stringResource(R.string.action_retry), onRetry, Modifier.weight(1f))
                SecondaryButton(stringResource(R.string.action_remove), onRemove, Modifier.weight(1f))
            }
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
