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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.ui.components.CapsLabel
import com.downloadforge.app.ui.components.ChipTone
import com.downloadforge.app.ui.components.DfCard
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.components.DfLogo
import com.downloadforge.app.ui.components.PrimaryButton
import com.downloadforge.app.ui.components.SecondaryButton
import com.downloadforge.app.ui.components.StatusChip
import com.downloadforge.app.ui.theme.DfControlShape
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours

/**
 * Board "MobPermission": shown once at the first start. Allow asks for the notification
 * permission, then opens the app's battery page when background work is still restricted.
 */
@Composable
fun PermissionScreen(
    notificationsGranted: Boolean,
    backgroundAllowed: Boolean,
    onAllow: () -> Unit,
    onNotNow: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalDfColours.current
    Column(
        modifier.testTag("permission-screen").fillMaxSize().background(c.background).statusBarsPadding().navigationBarsPadding()
            .padding(24.dp)
    ) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Spacer(Modifier.height(24.dp))
            DfLogo(88.dp)
            Text(
                stringResource(R.string.permissions_title), fontSize = 28.sp, fontWeight = FontWeight.Bold, color = c.text,
                modifier = Modifier.semantics { heading() }
            )
            Text(stringResource(R.string.permissions_text), fontSize = 15.sp, color = c.muted)
            PermissionCard(DfIcons.Bell, stringResource(R.string.perm_notifications), stringResource(R.string.perm_notifications_text), notificationsGranted)
            PermissionCard(DfIcons.Download, stringResource(R.string.perm_background), stringResource(R.string.perm_background_text), backgroundAllowed)
        }
        PrimaryButton(stringResource(R.string.allow), onAllow, Modifier.fillMaxWidth())
        TextButton(onClick = onNotNow, modifier = Modifier.fillMaxWidth().padding(top = 8.dp)) {
            Text(stringResource(R.string.not_now), color = c.muted, fontSize = 16.sp)
        }
    }
}

@Composable
private fun PermissionCard(icon: ImageVector, title: String, text: String, granted: Boolean) {
    val c = LocalDfColours.current
    DfCard(Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(44.dp).clip(DfControlShape).background(c.raised), contentAlignment = Alignment.Center) {
                Icon(icon, contentDescription = null, tint = c.active, modifier = Modifier.size(22.dp))
            }
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(title, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = c.text)
                Text(text, fontSize = 13.sp, color = c.muted)
            }
            if (granted) {
                Spacer(Modifier.width(8.dp))
                StatusChip(stringResource(R.string.perm_allowed), ChipTone.SUCCESS)
            }
        }
    }
}

/**
 * Board "MobShare": the sheet over the browser after "Share > DownloadForge". Start download
 * hands the link to the app, which looks it up (and asks for a quality on video sites).
 */
@Composable
fun ShareSheet(url: String, source: String?, onCancel: () -> Unit, onStart: () -> Unit, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Column(
        modifier.fillMaxWidth().clip(RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)).background(c.surface)
            .navigationBarsPadding().padding(20.dp).testTag("share-sheet"),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        Box(Modifier.align(Alignment.CenterHorizontally).width(40.dp).height(4.dp).clip(RoundedCornerShape(2.dp)).background(c.border))
        Row(verticalAlignment = Alignment.CenterVertically) {
            DfLogo(44.dp)
            Spacer(Modifier.width(12.dp))
            Column {
                Text(stringResource(R.string.share_title), fontSize = 20.sp, fontWeight = FontWeight.Bold, color = c.text, modifier = Modifier.semantics { heading() })
                CapsLabel(if (source != null) stringResource(R.string.shared_from, source.uppercase()) else stringResource(R.string.shared_link))
            }
        }
        DfCard(Modifier.fillMaxWidth()) {
            Text(url, fontFamily = DfMono, fontSize = 13.sp, color = c.text, maxLines = 4, modifier = Modifier.testTag("shared-url"))
            Spacer(Modifier.height(10.dp))
            StatusChip(stringResource(R.string.chip_public_link), ChipTone.SUCCESS)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            SecondaryButton(stringResource(R.string.action_cancel), onCancel, Modifier.weight(1f))
            PrimaryButton(stringResource(R.string.start_download), onStart, Modifier.weight(1.6f))
        }
    }
}
