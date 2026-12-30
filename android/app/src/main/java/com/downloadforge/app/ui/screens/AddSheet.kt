package com.downloadforge.app.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.ui.components.CapsLabel
import com.downloadforge.app.ui.components.CheckRow
import com.downloadforge.app.ui.components.ChipTone
import com.downloadforge.app.ui.components.DfCard
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.components.ExtBadge
import com.downloadforge.app.ui.components.PrimaryButton
import com.downloadforge.app.ui.components.RoundIconButton
import com.downloadforge.app.ui.components.SecondaryButton
import com.downloadforge.app.ui.components.StatusChip
import com.downloadforge.app.ui.model.LinkPreview
import com.downloadforge.app.ui.theme.DfControlShape
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours

/**
 * Board "MobAdd" (shown in a bottom sheet): link with Paste, the file card, where it is saved,
 * connections, and Start download. [initialUrl] is the pasted link from the widget.
 */
@Composable
fun AddDownloadContent(
    defaultConnections: Int,
    saveTo: String,
    onAdd: (url: String, filename: String?, connections: Int, startNow: Boolean) -> Unit,
    modifier: Modifier = Modifier,
    initialUrl: String = "",
) {
    val c = LocalDfColours.current
    val clipboard = LocalClipboardManager.current
    var url by rememberSaveable { mutableStateOf(initialUrl) }
    var filename by rememberSaveable { mutableStateOf("") }
    var connections by rememberSaveable { mutableIntStateOf(defaultConnections.coerceIn(1, 32)) }
    var startNow by rememberSaveable { mutableStateOf(true) }
    val preview = LinkPreview.of(url)
    val fieldColours = OutlinedTextFieldDefaults.colors(
        focusedBorderColor = c.primary, unfocusedBorderColor = c.border,
        focusedContainerColor = c.background, unfocusedContainerColor = c.background
    )

    Column(
        modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 24.dp)
            .testTag("add-sheet"),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Text(stringResource(R.string.add_download), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = c.text, modifier = Modifier.semantics { heading() })
        CapsLabel(stringResource(R.string.label_link), Modifier.padding(top = 6.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = url, onValueChange = { url = it }, singleLine = true, shape = DfControlShape,
                textStyle = TextStyle(fontFamily = DfMono, fontSize = 13.sp, color = c.text),
                placeholder = { Text(stringResource(R.string.link_hint), fontFamily = DfMono) },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                colors = fieldColours,
                modifier = Modifier.weight(1f).testTag("link-field")
            )
            Spacer(Modifier.width(8.dp))
            SecondaryButton(stringResource(R.string.paste), {
                clipboard.getText()?.text?.trim()?.let { if (it.isNotEmpty()) url = it }
            }, Modifier.widthIn(min = 80.dp))
        }
        if (preview != null) {
            DfCard(Modifier.fillMaxWidth().testTag("link-preview")) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    ExtBadge(preview.ext)
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(preview.name, color = c.text, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (preview.host.isNotEmpty()) Text(preview.host, fontFamily = DfMono, fontSize = 12.sp, color = c.muted, maxLines = 1)
                    }
                    Spacer(Modifier.width(8.dp))
                    if (preview.valid) StatusChip(stringResource(R.string.chip_ready), ChipTone.SUCCESS)
                    else StatusChip(stringResource(R.string.chip_check_link), ChipTone.WARNING)
                }
            }
        }
        val magnet = url.trim().startsWith("magnet:", true)
        if (magnet) {
            Text(stringResource(R.string.magnet_notice, saveTo), color = c.text, fontSize = 14.sp)
        } else {
            CapsLabel(stringResource(R.string.label_file_name), Modifier.padding(top = 6.dp))
            OutlinedTextField(
                value = filename, onValueChange = { filename = it }, singleLine = true, shape = DfControlShape,
                colors = fieldColours, modifier = Modifier.fillMaxWidth().testTag("name-field")
            )
            CapsLabel(stringResource(R.string.label_save_to), Modifier.padding(top = 6.dp))
            DfCard(Modifier.fillMaxWidth()) {
                Text(saveTo, color = c.text, fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.connections), color = c.text, fontSize = 15.sp, modifier = Modifier.weight(1f))
                RoundIconButton(DfIcons.Minus, stringResource(R.string.fewer_connections), { connections = (connections - 1).coerceAtLeast(1) })
                Text(
                    connections.toString(), fontFamily = DfMono, fontSize = 15.sp, color = c.text,
                    modifier = Modifier.width(44.dp).testTag("connections-value"), textAlign = androidx.compose.ui.text.style.TextAlign.Center
                )
                RoundIconButton(DfIcons.Plus, stringResource(R.string.more_connections), { connections = (connections + 1).coerceAtMost(32) })
            }
            CheckRow(stringResource(R.string.start_now), startNow, { startNow = it }, Modifier.padding(horizontal = 0.dp))
        }
        Spacer(Modifier.height(4.dp))
        PrimaryButton(
            stringResource(if (magnet) R.string.start_magnet else if (startNow) R.string.start_download else R.string.add_to_queue),
            { onAdd(url.trim(), if (magnet) null else filename.trim().ifBlank { null }, connections, magnet || startNow) },
            Modifier.fillMaxWidth(),
            enabled = preview?.valid == true
        )
    }
}

/** A short "Downloads / DownloadForge" style path for the SAVE TO card. */
fun shortFolder(path: String, downloads: String): String {
    val parts = path.trimEnd('/').split('/').filter { it.isNotEmpty() }
    val i = parts.indexOf("Download")
    val tail = if (i >= 0) listOf(downloads) + parts.drop(i + 1) else parts.takeLast(2)
    return tail.joinToString(" / ")
}
