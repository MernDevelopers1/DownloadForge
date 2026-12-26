package com.downloadforge.app.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.ui.components.CapsLabel
import com.downloadforge.app.ui.components.ConnectionGrid
import com.downloadforge.app.ui.components.DangerButton
import com.downloadforge.app.ui.components.DfCard
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.components.ExtBadge
import com.downloadforge.app.ui.components.PrimaryButton
import com.downloadforge.app.ui.components.SegmentBar
import com.downloadforge.app.ui.model.DownloadRow
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.RowKind
import com.downloadforge.app.ui.model.RowAction
import com.downloadforge.app.ui.model.Units
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours

class DetailActions(
    val onBack: () -> Unit = {},
    val onPause: () -> Unit = {},
    val onStop: () -> Unit = {},
    val onStart: () -> Unit = {},
    val onRetry: () -> Unit = {},
    val onOpen: () -> Unit = {},
    val onShare: () -> Unit = {},
    val onCopyLink: () -> Unit = {},
    val onDelete: () -> Unit = {},
)

/**
 * Board "MobDetail": the file, a big percentage with speed and time left, one block per
 * connection, four fact cards and two buttons that depend on the state.
 */
@Composable
fun DetailScreen(row: DownloadRow, actions: DetailActions, modifier: Modifier = Modifier, showBack: Boolean = true) {
    val c = LocalDfColours.current
    Column(modifier.fillMaxSize().background(c.background).testTag("detail-screen")) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (showBack) {
                IconButton(onClick = actions.onBack) {
                    Icon(DfIcons.Back, contentDescription = stringResource(R.string.back), tint = c.text)
                }
            } else {
                Spacer(Modifier.width(12.dp))
            }
            Text(
                stringResource(R.string.detail_title), fontSize = 20.sp, fontWeight = FontWeight.Bold, color = c.text,
                modifier = Modifier.weight(1f).semantics { heading() }
            )
            var menu by remember { mutableStateOf(false) }
            Box {
                IconButton(onClick = { menu = true }) {
                    Icon(Icons.Default.MoreVert, contentDescription = stringResource(R.string.more_options), tint = c.text)
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    if (row.kind == RowKind.DONE) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_open)) }, onClick = { menu = false; actions.onOpen() })
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_share)) }, onClick = { menu = false; actions.onShare() })
                    }
                    if (row.url.isNotBlank()) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_copy_link)) }, onClick = { menu = false; actions.onCopyLink() })
                    }
                    DropdownMenuItem(text = { Text(stringResource(R.string.action_delete), color = c.dangerText) }, onClick = { menu = false; actions.onDelete() })
                }
            }
        }
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
                ExtBadge(row.ext, size = 48.dp)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(row.name, fontSize = 18.sp, fontWeight = FontWeight.Bold, color = c.text, maxLines = 3, overflow = TextOverflow.Ellipsis)
                    if (row.host.isNotEmpty()) Text(row.host, fontFamily = DfMono, fontSize = 12.sp, color = c.muted)
                }
            }
            HeroProgress(row)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                FactCard(stringResource(R.string.label_downloaded), Units.size(row.downloadedBytes), Modifier.weight(1f))
                FactCard(
                    stringResource(R.string.label_total),
                    if (row.totalBytes > 0) Units.size(row.totalBytes) else stringResource(R.string.unknown_size),
                    Modifier.weight(1f)
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                val (status, colour) = statusText(row.kind)
                FactCard(stringResource(R.string.label_status), status, Modifier.weight(1f), valueColour = colour)
                FactCard(stringResource(R.string.label_saves_to), folderLabel(row.directory), Modifier.weight(1f), mono = false)
            }
            if (row.kind == RowKind.FAILED) {
                Text(
                    failureText(row),
                    color = c.warningText, fontSize = 14.sp,
                    modifier = Modifier.fillMaxWidth().background(c.warningBg, com.downloadforge.app.ui.theme.DfCardShape).padding(14.dp)
                )
            }
            Spacer(Modifier.height(8.dp))
        }
        if (row.action == RowAction.STOP) {
            Text(
                stringResource(if (row.pending) R.string.cancel_playlist_item_hint else R.string.stop_video_hint),
                color = c.warningText,
                modifier = Modifier.padding(horizontal = 16.dp)
            )
        }
        Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            if (row.action == RowAction.STOP) {
                DangerButton(
                    stringResource(if (row.pending) R.string.action_cancel else R.string.action_stop),
                    actions.onStop,
                    Modifier.weight(1f)
                )
            } else when (row.kind) {
                RowKind.RUNNING -> {
                    DangerButton(stringResource(R.string.action_cancel), actions.onDelete, Modifier.weight(1f))
                    PrimaryButton(stringResource(R.string.action_pause), actions.onPause, Modifier.weight(1.4f))
                }
                RowKind.QUEUED, RowKind.PAUSED -> {
                    DangerButton(stringResource(R.string.action_cancel), actions.onDelete, Modifier.weight(1f))
                    PrimaryButton(stringResource(R.string.action_resume), actions.onStart, Modifier.weight(1.4f))
                }
                RowKind.DONE -> {
                    DangerButton(stringResource(R.string.action_delete), actions.onDelete, Modifier.weight(1f))
                    PrimaryButton(stringResource(R.string.action_open), actions.onOpen, Modifier.weight(1.4f))
                }
                RowKind.FAILED -> {
                    DangerButton(stringResource(R.string.action_remove), actions.onDelete, Modifier.weight(1f))
                    PrimaryButton(stringResource(R.string.action_retry), actions.onRetry, Modifier.weight(1.4f))
                }
            }
        }
    }
}

@Composable
private fun statusText(kind: RowKind): Pair<String, Color> {
    val c = LocalDfColours.current
    return when (kind) {
        RowKind.RUNNING -> stringResource(R.string.status_running) to c.active
        RowKind.QUEUED -> stringResource(R.string.status_queued) to c.warningText
        RowKind.PAUSED -> stringResource(R.string.status_paused) to c.warningText
        RowKind.DONE -> stringResource(R.string.status_done) to c.successText
        RowKind.FAILED -> stringResource(R.string.status_failed) to c.dangerText
    }
}

@Composable
private fun HeroProgress(row: DownloadRow) {
    val c = LocalDfColours.current
    DfCard(Modifier.fillMaxWidth().testTag("detail-hero")) {
        Row(verticalAlignment = Alignment.Top) {
            Text(
                buildAnnotatedString {
                    append(row.percent.toString())
                    withStyle(SpanStyle(fontSize = 22.sp, color = c.muted)) { append("%") }
                },
                fontSize = 56.sp, fontWeight = FontWeight.Bold, color = c.text, modifier = Modifier.weight(1f).testTag("detail-percent")
            )
            if (row.kind == RowKind.RUNNING) {
                Column(horizontalAlignment = Alignment.End, modifier = Modifier.padding(top = 10.dp)) {
                    Text(row.speedText, fontFamily = DfMono, fontSize = 18.sp, color = c.active)
                    row.timeLeft?.let { CapsLabel(stringResource(R.string.time_left, it)) }
                }
            }
        }
        Spacer(Modifier.height(12.dp))
        val cells = DownloadRows.cells(row.segments)
        if (cells.isNotEmpty()) {
            ConnectionGrid(cells)
            Spacer(Modifier.height(12.dp))
            CapsLabel(stringResource(R.string.n_connections, cells.size))
        } else {
            SegmentBar(row.blocks)
        }
    }
}

@Composable
private fun FactCard(label: String, value: String, modifier: Modifier = Modifier, valueColour: Color = LocalDfColours.current.text, mono: Boolean = true) {
    DfCard(modifier.height(84.dp)) {
        CapsLabel(label)
        Spacer(Modifier.height(6.dp))
        Text(
            value, color = valueColour, fontSize = if (mono) 15.sp else 14.sp, fontWeight = FontWeight.SemiBold,
            fontFamily = if (mono) DfMono else null, maxLines = 2, overflow = TextOverflow.Ellipsis
        )
    }
}
