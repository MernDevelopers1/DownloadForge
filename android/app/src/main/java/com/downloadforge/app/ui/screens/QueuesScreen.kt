package com.downloadforge.app.ui.screens

import android.text.format.DateFormat
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.service.QueueSchedule
import com.downloadforge.app.ui.components.CapsLabel
import com.downloadforge.app.ui.components.CardDivider
import com.downloadforge.app.ui.components.CheckRow
import com.downloadforge.app.ui.components.ChipTone
import com.downloadforge.app.ui.components.DayChip
import com.downloadforge.app.ui.components.DfCard
import com.downloadforge.app.ui.components.PrimaryButton
import com.downloadforge.app.ui.components.StatusChip
import com.downloadforge.app.ui.model.DownloadRow
import com.downloadforge.app.ui.model.RowKind
import com.downloadforge.app.ui.model.Units
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours
import java.time.DayOfWeek
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale

/**
 * Board "MobQueues": the main queue (the waiting downloads) with Start / Pause, and its schedule.
 * The board's "Sync queue" card is not shown: Android has no synchronization queue.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QueuesScreen(
    rows: List<DownloadRow>,
    schedule: QueueSchedule,
    onSchedule: (QueueSchedule) -> Unit,
    onStartQueue: () -> Unit,
    onPauseQueue: () -> Unit,
    modifier: Modifier = Modifier,
    now: LocalDateTime = LocalDateTime.now(),
) {
    val c = LocalDfColours.current
    val running = rows.count { it.kind == RowKind.RUNNING }
    val waiting = rows.filter { it.kind == RowKind.QUEUED || it.kind == RowKind.PAUSED }
    val inQueue = rows.filter { it.kind == RowKind.RUNNING || it.kind == RowKind.QUEUED || it.kind == RowKind.PAUSED }
    var pickTime by remember { mutableStateOf(false) }

    Column(
        modifier.fillMaxSize().background(c.background).verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp).testTag("queues-screen"),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text(
            stringResource(R.string.queues_title), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = c.text,
            modifier = Modifier.padding(top = 20.dp, bottom = 4.dp).semantics { heading() }
        )
        DfCard(Modifier.fillMaxWidth().testTag("main-queue")) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.main_queue), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = c.text)
                    Text(
                        androidx.compose.ui.res.pluralStringResource(R.plurals.queue_summary, inQueue.size, inQueue.size, Units.size(inQueue.sumOf { it.totalBytes.coerceAtLeast(0) })),
                        fontFamily = DfMono, fontSize = 12.sp, color = c.muted
                    )
                }
                if (running > 0) StatusChip(stringResource(R.string.chip_running), ChipTone.SUCCESS)
                else StatusChip(stringResource(R.string.chip_idle), ChipTone.NEUTRAL)
            }
            Spacer(Modifier.height(12.dp))
            if (running > 0) {
                PrimaryButton(stringResource(R.string.pause_queue), onPauseQueue, Modifier.fillMaxWidth())
            } else {
                PrimaryButton(stringResource(R.string.start_queue), onStartQueue, Modifier.fillMaxWidth(), enabled = waiting.isNotEmpty())
            }
        }

        DfCard(Modifier.fillMaxWidth().testTag("schedule-card"), padding = androidx.compose.foundation.layout.PaddingValues(vertical = 12.dp)) {
            CapsLabel(stringResource(R.string.label_schedule), Modifier.padding(horizontal = 16.dp))
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp)
                    .toggleable(value = schedule.enabled, role = Role.Switch) { onSchedule(schedule.copy(enabled = it)) }
                    .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(stringResource(R.string.scheduled_start), color = c.text, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Switch(
                    checked = schedule.enabled, onCheckedChange = null,
                    // Off: a muted thumb and outline on raised, visible in both themes (phone check).
                    colors = SwitchDefaults.colors(
                        checkedTrackColor = c.primary, checkedThumbColor = c.onPrimary,
                        uncheckedTrackColor = c.raised, uncheckedThumbColor = c.muted, uncheckedBorderColor = c.muted
                    )
                )
            }
            CardDivider()
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable { pickTime = true }.padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(stringResource(R.string.start_at), color = c.text, fontSize = 15.sp, modifier = Modifier.weight(1f))
                Text(
                    String.format(Locale.ROOT, "%02d:%02d", schedule.hour, schedule.minute),
                    fontFamily = DfMono, fontSize = 16.sp, fontWeight = FontWeight.Bold, color = c.text,
                    modifier = Modifier.testTag("start-time")
                )
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                val letters = listOf(R.string.day_mon, R.string.day_tue, R.string.day_wed, R.string.day_thu, R.string.day_fri, R.string.day_sat, R.string.day_sun)
                for ((i, day) in DayOfWeek.entries.withIndex()) {
                    val on = day in schedule.days
                    DayChip(
                        stringResource(letters[i]), on,
                        day.getDisplayName(java.time.format.TextStyle.FULL, Locale.getDefault()),
                        { onSchedule(schedule.copy(days = if (on) schedule.days - day else schedule.days + day)) }
                    )
                }
            }
            CheckRow(stringResource(R.string.only_while_charging), schedule.whileCharging, { onSchedule(schedule.copy(whileCharging = it)) })
            CheckRow(stringResource(R.string.wifi_only), schedule.wifiOnly, { onSchedule(schedule.copy(wifiOnly = it)) })
            CardDivider()
            if (schedule.enabled) {
                val next = schedule.nextRun(now)
                Text(
                    stringResource(R.string.next_start, next.format(DateTimeFormatter.ofPattern("EEE HH:mm", Locale.getDefault()))),
                    fontFamily = DfMono, fontSize = 12.sp, color = c.muted,
                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp).testTag("next-start")
                )
            }
            Spacer(Modifier.height(8.dp))
            if (!schedule.repeats) {
                Text(stringResource(R.string.schedule_once), fontSize = 12.sp, color = c.muted, modifier = Modifier.padding(horizontal = 16.dp))
            }
        }
        Spacer(Modifier.height(16.dp))
    }

    if (pickTime) {
        val state = rememberTimePickerState(schedule.hour, schedule.minute, DateFormat.is24HourFormat(LocalContext.current))
        AlertDialog(
            onDismissRequest = { pickTime = false },
            title = { Text(stringResource(R.string.pick_time)) },
            text = { TimePicker(state = state) },
            confirmButton = {
                TextButton(onClick = {
                    pickTime = false
                    onSchedule(schedule.copy(hour = state.hour, minute = state.minute))
                }) { Text(stringResource(R.string.ok)) }
            },
            dismissButton = { TextButton(onClick = { pickTime = false }) { Text(stringResource(R.string.action_cancel)) } }
        )
    }
}
