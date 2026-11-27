package com.downloadforge.app.ui.screens

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.ui.components.CapsLabel
import com.downloadforge.app.ui.components.CardDivider
import com.downloadforge.app.ui.components.CheckRow
import com.downloadforge.app.ui.components.DfCard
import com.downloadforge.app.ui.components.SettingRow
import com.downloadforge.app.ui.components.SettingValue
import com.downloadforge.app.ui.theme.Appearance
import com.downloadforge.app.ui.theme.DfControlShape
import com.downloadforge.app.ui.theme.LocalDfColours

data class SettingsUi(
    val appearance: Appearance,
    val dynamicColour: Boolean,
    val connections: Int,
    val speedLimitKbps: Long,
    val folder: String,
    val sortIntoFolders: Boolean,
    val speedInNotification: Boolean,
    val soundWhenFinished: Boolean,
    val updatingExtractor: Boolean,
    val maxParallel: Int = com.downloadforge.app.storage.AppSettings.DEFAULT_MAX_PARALLEL,
)

class SettingsActions(
    val onAppearance: (Appearance) -> Unit = {},
    val onDynamicColour: (Boolean) -> Unit = {},
    val onConnections: (Int) -> Unit = {},
    val onSpeedLimit: (Long) -> Unit = {},
    val onMaxParallel: (Int) -> Unit = {},
    val onFolder: (String) -> Unit = {},
    val onSortIntoFolders: (Boolean) -> Unit = {},
    val onSpeedInNotification: (Boolean) -> Unit = {},
    val onSoundWhenFinished: (Boolean) -> Unit = {},
    val onSignIn: () -> Unit = {},
    val onUpdateExtractor: () -> Unit = {},
)

private enum class Edit { CONNECTIONS, PARALLEL, SPEED, FOLDER }

/**
 * Board "MobSettings". Its "Wi-Fi only" and "Resume after reboot" rows are not shown: the engine
 * has no network rule, and interrupted downloads already resume when the app next starts.
 */
@Composable
fun SettingsScreen(ui: SettingsUi, actions: SettingsActions, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    var editing by remember { mutableStateOf<Edit?>(null) }
    Column(
        modifier.fillMaxSize().background(c.background).verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp).testTag("settings-screen"),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text(
            stringResource(R.string.settings_title), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = c.text,
            modifier = Modifier.padding(top = 20.dp, bottom = 4.dp).semantics { heading() }
        )
        Section(stringResource(R.string.label_appearance))
        Row(
            Modifier.fillMaxWidth().clip(com.downloadforge.app.ui.theme.DfCardShape).background(c.surface).padding(6.dp)
                .selectableGroup().testTag("appearance-picker"),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            val names = mapOf(Appearance.DARK to R.string.theme_dark, Appearance.LIGHT to R.string.theme_light, Appearance.SYSTEM to R.string.theme_system)
            for (a in Appearance.entries) {
                val on = a == ui.appearance
                Box(
                    Modifier.weight(1f).heightIn(min = 48.dp).clip(DfControlShape)
                        .background(if (on) c.primary else c.surface)
                        .selectable(selected = on, role = Role.RadioButton) { actions.onAppearance(a) }
                        .testTag("theme-${a.key}"),
                    contentAlignment = Alignment.Center
                ) {
                    Text(stringResource(names.getValue(a)), color = if (on) c.onPrimary else c.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
                }
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            Group {
                CheckRow(stringResource(R.string.wallpaper_colours), ui.dynamicColour, actions.onDynamicColour)
                Text(stringResource(R.string.wallpaper_colours_note), fontSize = 12.sp, color = c.muted, modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp))
            }
        }

        Section(stringResource(R.string.label_transfers))
        Group {
            SettingRow(stringResource(R.string.connections_per_download), onClick = { editing = Edit.CONNECTIONS }) { SettingValue(ui.connections.toString()) }
            CardDivider()
            SettingRow(stringResource(R.string.parallel_downloads), onClick = { editing = Edit.PARALLEL }) { SettingValue(ui.maxParallel.toString()) }
            CardDivider()
            SettingRow(stringResource(R.string.speed_limit), onClick = { editing = Edit.SPEED }) {
                SettingValue(if (ui.speedLimitKbps > 0) stringResource(R.string.speed_kbps, ui.speedLimitKbps.toInt()) else stringResource(R.string.speed_off))
            }
        }

        Section(stringResource(R.string.label_storage))
        Group {
            SettingRow(stringResource(R.string.save_location), onClick = { editing = Edit.FOLDER }) {
                Box(Modifier.width(170.dp), contentAlignment = Alignment.CenterEnd) { SettingValue(shortFolder(ui.folder, stringResource(R.string.folder_downloads))) }
            }
            CardDivider()
            CheckRow(stringResource(R.string.sort_into_folders), ui.sortIntoFolders, actions.onSortIntoFolders)
        }

        Section(stringResource(R.string.label_notifications))
        Group {
            CheckRow(stringResource(R.string.speed_in_notification), ui.speedInNotification, actions.onSpeedInNotification)
            CardDivider()
            CheckRow(stringResource(R.string.sound_when_finished), ui.soundWhenFinished, actions.onSoundWhenFinished)
        }

        Section(stringResource(R.string.label_video_sites))
        Group {
            SettingRow(stringResource(R.string.sign_in_to_sites), onClick = actions.onSignIn)
            Text(stringResource(R.string.sign_in_note), fontSize = 12.sp, color = c.muted, modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp))
            CardDivider()
            SettingRow(
                stringResource(if (ui.updatingExtractor) R.string.updating_extractor else R.string.update_extractor),
                onClick = if (ui.updatingExtractor) null else actions.onUpdateExtractor
            ) {
                if (ui.updatingExtractor) CircularProgressIndicator(Modifier.size(18.dp), color = c.primary, strokeWidth = 2.dp)
            }
        }

        Section(stringResource(R.string.label_sharing))
        Text(stringResource(R.string.sharing_note), fontSize = 13.sp, color = c.muted, modifier = Modifier.padding(horizontal = 4.dp))
        Spacer(Modifier.height(24.dp))
    }

    when (editing) {
        Edit.CONNECTIONS -> NumberDialog(stringResource(R.string.connections_per_download), ui.connections.toLong(), null, { editing = null }) {
            actions.onConnections(it.toInt().coerceIn(1, 32))
        }
        Edit.PARALLEL -> NumberDialog(
            stringResource(R.string.parallel_downloads), ui.maxParallel.toLong(),
            stringResource(R.string.parallel_downloads_hint, com.downloadforge.app.storage.AppSettings.MAX_PARALLEL), { editing = null }
        ) {
            actions.onMaxParallel(it.toInt().coerceIn(1, com.downloadforge.app.storage.AppSettings.MAX_PARALLEL))
        }
        Edit.SPEED -> NumberDialog(stringResource(R.string.speed_limit), ui.speedLimitKbps, stringResource(R.string.speed_limit_hint), { editing = null }) {
            actions.onSpeedLimit(it)
        }
        Edit.FOLDER -> TextDialog(stringResource(R.string.save_location), ui.folder, { editing = null }) { actions.onFolder(it) }
        null -> {}
    }
}

@Composable
private fun Section(title: String) = CapsLabel(title, Modifier.padding(top = 12.dp, start = 4.dp))

@Composable
private fun Group(content: @Composable () -> Unit) {
    DfCard(Modifier.fillMaxWidth(), padding = PaddingValues(0.dp)) { content() }
}

@Composable
private fun NumberDialog(title: String, value: Long, hint: String?, onDismiss: () -> Unit, onSave: (Long) -> Unit) {
    var text by remember { mutableStateOf(if (value > 0) value.toString() else "") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            OutlinedTextField(
                value = text, onValueChange = { text = it.filter(Char::isDigit).take(7) }, singleLine = true,
                // Under the field, not as its label: a long hint ran over the outline (2026-11-27).
                supportingText = hint?.let { { Text(it) } },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                textStyle = androidx.compose.ui.text.TextStyle(textAlign = TextAlign.Start),
                modifier = Modifier.testTag("number-field")
            )
        },
        confirmButton = { TextButton(onClick = { onSave(text.toLongOrNull() ?: 0L); onDismiss() }) { Text(stringResource(R.string.save)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } }
    )
}

@Composable
private fun TextDialog(title: String, value: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var text by remember { mutableStateOf(value) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { OutlinedTextField(value = text, onValueChange = { text = it }, maxLines = 3) },
        confirmButton = { TextButton(onClick = { if (text.isNotBlank()) onSave(text.trim()); onDismiss() }) { Text(stringResource(R.string.save)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } }
    )
}
