package com.downloadforge.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Movie
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.theme.DfControlShape
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours

/** One row per quality, like the browser menu; nothing is downloaded until a row is tapped. */
@Composable
fun QualityDialog(
    prompt: DownloadViewModel.QualityPrompt,
    onPick: (com.downloadforge.app.extractor.QualityOptions.Option) -> Unit,
    onDismiss: () -> Unit
) {
    val c = LocalDfColours.current
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Text("Choose quality", fontWeight = FontWeight.Bold)
                Text(prompt.probe.title, color = c.muted, fontSize = 13.sp, maxLines = 2)
            }
        },
        text = {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.heightIn(max = 420.dp)) {
                items(prompt.probe.options) { option ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth().clip(DfControlShape).background(c.raised)
                            .clickable { onPick(option) }.padding(horizontal = 14.dp, vertical = 12.dp)
                    ) {
                        Icon(if (option.audioOnly) Icons.Default.MusicNote else Icons.Default.Movie, contentDescription = null, tint = c.active, modifier = Modifier.size(22.dp))
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(option.label, color = c.text, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                            Text(option.detail, color = c.muted, fontFamily = DfMono, fontSize = 12.sp)
                        }
                        Icon(DfIcons.Download, contentDescription = "Download ${option.label}", tint = c.active)
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } }
    )
}

@Composable
fun PlaylistDialog(
    prompt: DownloadViewModel.PlaylistPrompt,
    onConfirm: (Set<Int>, String, Boolean) -> Unit,
    onDismiss: () -> Unit
) {
    val c = LocalDfColours.current
    val total = prompt.playlist.entries.size
    val available = remember(prompt) {
        prompt.playlist.entries.mapIndexedNotNull { i, e -> if (e.unavailableReason.isNullOrBlank()) i + 1 else null }.toSet()
    }
    var rangeText by remember { mutableStateOf("") }
    var selectedIndices by remember { mutableStateOf(available) }
    var numberFiles by remember { mutableStateOf(true) }
    var selectedQuality by remember { mutableStateOf<String?>(null) }
    val qualityRules = listOf("2160p", "1440p", "1080p", "720p", "480p", "360p", "Audio only")

    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Text("Download playlist", fontWeight = FontWeight.Bold)
                Text(prompt.playlist.title, color = c.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text("$total videos • ${selectedIndices.size} selected", color = c.muted, fontFamily = DfMono, fontSize = 12.sp)
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.heightIn(max = 480.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = rangeText,
                        onValueChange = {
                            rangeText = it
                            val parsed = com.downloadforge.app.extractor.PlaylistOptions.parseRangeString(it, total)
                            if (parsed.isNotEmpty()) selectedIndices = parsed.filter { idx -> idx in available }.toSet()
                        },
                        placeholder = { Text("e.g. 1-10, 15", fontSize = 12.sp) },
                        modifier = Modifier.weight(1f), singleLine = true, shape = DfControlShape
                    )
                    TextButton(onClick = { selectedIndices = available }) { Text("All", fontSize = 12.sp) }
                    TextButton(onClick = { selectedIndices = emptySet() }) { Text("None", color = c.muted, fontSize = 12.sp) }
                }
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.clickable { numberFiles = !numberFiles }) {
                    Checkbox(checked = numberFiles, onCheckedChange = { numberFiles = it }, colors = CheckboxDefaults.colors(checkedColor = c.primary))
                    Text("Number files (001 - Title)", color = c.text, fontSize = 13.sp)
                }
                Text("Quality rule (applied to all videos):", color = c.muted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.heightIn(max = 200.dp)) {
                    items(qualityRules) { rule ->
                        val isSelected = selectedQuality == rule
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth().clip(DfControlShape)
                                .border(1.dp, if (isSelected) c.primary else c.border, DfControlShape)
                                .background(if (isSelected) c.selection else c.surface)
                                .clickable { selectedQuality = rule }.padding(horizontal = 12.dp, vertical = 8.dp)
                        ) {
                            RadioButton(selected = isSelected, onClick = { selectedQuality = rule }, colors = RadioButtonDefaults.colors(selectedColor = c.primary))
                            Spacer(Modifier.width(8.dp))
                            Text(rule, color = c.text, fontWeight = if (isSelected) FontWeight.Bold else FontWeight.Normal)
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { selectedQuality?.let { q -> if (selectedIndices.isNotEmpty()) onConfirm(selectedIndices, q, numberFiles) } },
                enabled = selectedQuality != null && selectedIndices.isNotEmpty()
            ) { Text("Download (${selectedIndices.size})", fontWeight = FontWeight.Bold) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } }
    )
}
