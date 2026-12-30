package com.downloadforge.app.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.togetherWith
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.downloadforge.app.R
import com.downloadforge.app.ui.components.CapsLabel
import com.downloadforge.app.ui.components.CardDivider
import com.downloadforge.app.ui.components.ChipTone
import com.downloadforge.app.ui.components.DangerButton
import com.downloadforge.app.ui.components.DfCard
import com.downloadforge.app.ui.components.DfIcons
import com.downloadforge.app.ui.components.PrimaryButton
import com.downloadforge.app.ui.components.RoundIconButton
import com.downloadforge.app.ui.components.SecondaryButton
import com.downloadforge.app.ui.components.StatusChip
import com.downloadforge.app.ui.model.SignInSite
import com.downloadforge.app.ui.theme.DfBrand
import com.downloadforge.app.ui.theme.DfCardShape
import com.downloadforge.app.ui.theme.DfControlShape
import com.downloadforge.app.ui.theme.DfMono
import com.downloadforge.app.ui.theme.LocalDfColours

data class AccountsUi(val signedIn: Set<SignInSite>)

class AccountsActions(
    val onBack: () -> Unit = {},
    val onOpen: (SignInSite) -> Unit = {},
    val onSignOut: (SignInSite) -> Unit = {},
    val onSignOutAll: () -> Unit = {},
)

/** Settings > Sign in to sites: one card per site with its session state. */
@Composable
fun AccountsScreen(ui: AccountsUi, actions: AccountsActions, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Column(modifier.fillMaxSize().background(c.background).testTag("accounts-screen")) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundIconButton(DfIcons.Back, stringResource(R.string.accounts_back), actions.onBack)
            Spacer(Modifier.width(14.dp))
            Text(
                stringResource(R.string.accounts_title), fontSize = 22.sp, fontWeight = FontWeight.Bold, color = c.text,
                modifier = Modifier.semantics { heading() }
            )
        }
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Hero(ui.signedIn.size)
            CapsLabel(stringResource(R.string.accounts_sites), Modifier.padding(top = 12.dp, start = 4.dp, bottom = 2.dp))
            DfCard(Modifier.fillMaxWidth(), padding = PaddingValues(0.dp)) {
                SignInSite.entries.forEachIndexed { i, site ->
                    if (i > 0) CardDivider()
                    SiteRow(site, site in ui.signedIn, actions)
                }
            }
            Privacy()
            if (ui.signedIn.isNotEmpty()) {
                DangerButton(stringResource(R.string.accounts_sign_out_all), actions.onSignOutAll, Modifier.fillMaxWidth().padding(top = 8.dp))
            }
            Spacer(Modifier.height(24.dp))
        }
    }
}

@Composable
private fun Hero(signedIn: Int) {
    val c = LocalDfColours.current
    Box(
        Modifier.fillMaxWidth().clip(DfCardShape)
            .background(Brush.linearGradient(listOf(c.hero, c.selection)))
            .border(1.dp, c.border, DfCardShape)
            .testTag("accounts-hero")
    ) {
        Icon(
            DfIcons.Shield, contentDescription = null, tint = c.primary.copy(alpha = 0.16f),
            modifier = Modifier.size(132.dp).align(Alignment.TopEnd).offset(x = 28.dp, y = (-18).dp)
        )
        Column(Modifier.padding(20.dp)) {
            // The five sites as an overlapping stack, ringed in the card colour.
            Row {
                SignInSite.entries.forEachIndexed { i, site ->
                    Box(
                        Modifier.offset(x = (-10 * i).dp).size(38.dp).clip(RoundedCornerShape(12.dp)).background(c.hero),
                        contentAlignment = Alignment.Center
                    ) { SiteTile(site, 32.dp) }
                }
            }
            Spacer(Modifier.height(16.dp))
            Text(stringResource(R.string.accounts_hero_title), fontSize = 20.sp, fontWeight = FontWeight.Bold, color = c.text)
            Spacer(Modifier.height(6.dp))
            Text(stringResource(R.string.accounts_hero_body), fontSize = 14.sp, lineHeight = 20.sp, color = c.muted)
            Spacer(Modifier.height(14.dp))
            if (signedIn > 0) {
                StatusChip(androidx.compose.ui.res.pluralStringResource(R.plurals.accounts_count, signedIn, signedIn, SignInSite.entries.size), ChipTone.SUCCESS)
            } else {
                StatusChip(stringResource(R.string.accounts_none), ChipTone.NEUTRAL)
            }
        }
    }
}

@Composable
private fun SiteRow(site: SignInSite, signedIn: Boolean, actions: AccountsActions) {
    val c = LocalDfColours.current
    var menu by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 72.dp)
            .clickable(role = Role.Button) { if (signedIn) menu = true else actions.onOpen(site) }
            .padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp)
            .testTag("site-${site.name.lowercase()}"),
        verticalAlignment = Alignment.CenterVertically
    ) {
        SiteTile(site, 44.dp)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(site.title, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = c.text)
            Text(stringResource(site.blurb()), fontSize = 13.sp, lineHeight = 17.sp, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        Spacer(Modifier.width(8.dp))
        if (signedIn) {
            StatusChip(stringResource(R.string.accounts_signed_in), ChipTone.SUCCESS)
            Box {
                IconButton(onClick = { menu = true }) {
                    Icon(DfIcons.More, stringResource(R.string.accounts_more, site.title), tint = c.muted, modifier = Modifier.size(20.dp))
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.accounts_open_site, site.title), color = c.text) },
                        onClick = { menu = false; actions.onOpen(site) }
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.accounts_sign_out), color = c.dangerText) },
                        onClick = { menu = false; actions.onSignOut(site) }
                    )
                }
            }
        } else {
            // text on selection is a checked pair; the chevron is the accent (non-text, 3:1).
            Row(
                Modifier.clip(DfControlShape).background(c.selection).padding(start = 14.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(stringResource(R.string.accounts_sign_in), fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = c.text)
                Icon(DfIcons.Chevron, contentDescription = null, tint = c.active, modifier = Modifier.size(18.dp))
            }
            Spacer(Modifier.width(8.dp))
        }
    }
}

@Composable
private fun Privacy() {
    val c = LocalDfColours.current
    Row(Modifier.fillMaxWidth().padding(top = 8.dp, start = 4.dp, end = 4.dp), verticalAlignment = Alignment.Top) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(c.raised), contentAlignment = Alignment.Center) {
            Icon(DfIcons.Lock, contentDescription = null, tint = c.successText, modifier = Modifier.size(18.dp))
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.accounts_privacy_title), fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = c.text)
            Text(stringResource(R.string.accounts_privacy), fontSize = 13.sp, lineHeight = 18.sp, color = c.muted)
        }
    }
}

private fun SignInSite.blurb(): Int = when (this) {
    SignInSite.INSTAGRAM -> R.string.site_instagram_blurb
    SignInSite.TIKTOK -> R.string.site_tiktok_blurb
    SignInSite.FACEBOOK -> R.string.site_facebook_blurb
    SignInSite.YOUTUBE -> R.string.site_youtube_blurb
    SignInSite.X -> R.string.site_x_blurb
}

/** A site's tile: its brand colour with a plain glyph (not the site's logo). */
@Composable
fun SiteTile(site: SignInSite, size: Dp, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    val shape = RoundedCornerShape(size * 0.28f)
    val base = modifier.size(size).clip(shape)
    val glyph = size * 0.56f
    when (site) {
        SignInSite.INSTAGRAM -> Box(
            base.background(Brush.linearGradient(listOf(DfBrand.instagramStart, DfBrand.instagramMid, DfBrand.instagramEnd))),
            contentAlignment = Alignment.Center
        ) { Icon(DfIcons.Camera, null, tint = DfBrand.onBrand, modifier = Modifier.size(glyph)) }
        SignInSite.TIKTOK -> Box(base.background(DfBrand.tiktok).border(1.dp, c.border, shape), contentAlignment = Alignment.Center) {
            val shift = size * 0.03f
            Icon(DfIcons.Note, null, tint = DfBrand.tiktokCyan, modifier = Modifier.size(glyph).offset(-shift, -shift))
            Icon(DfIcons.Note, null, tint = DfBrand.tiktokPink, modifier = Modifier.size(glyph).offset(shift, shift))
            Icon(DfIcons.Note, null, tint = DfBrand.onBrand, modifier = Modifier.size(glyph))
        }
        SignInSite.FACEBOOK -> Box(base.background(DfBrand.facebook), contentAlignment = Alignment.Center) {
            Text("f", color = DfBrand.onBrand, fontSize = (size.value * 0.62f).sp, fontWeight = FontWeight.Black, modifier = Modifier.offset(y = size * 0.04f))
        }
        SignInSite.YOUTUBE -> Box(base.background(DfBrand.youtube), contentAlignment = Alignment.Center) {
            Icon(DfIcons.Play, null, tint = DfBrand.onBrand, modifier = Modifier.size(glyph))
        }
        SignInSite.X -> Box(base.background(DfBrand.x).border(1.dp, c.border, shape), contentAlignment = Alignment.Center) {
            Text("X", color = DfBrand.onBrand, fontSize = (size.value * 0.46f).sp, fontWeight = FontWeight.Black)
        }
    }
}

// ---- The sign-in browser: these two bars frame a plain WebView (see CookieLoginActivity) ----

data class SignInBrowserUi(val host: String, val secure: Boolean, val progress: Int, val signedIn: Boolean)

class SignInBrowserActions(val onClose: () -> Unit = {}, val onReload: () -> Unit = {}, val onDone: () -> Unit = {})

/** Above the site's page: close, the site, its host with the lock, reload, the load progress. */
@Composable
fun SignInTopBar(site: SignInSite, ui: SignInBrowserUi, actions: SignInBrowserActions, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Column(Modifier.fillMaxWidth().background(c.backgroundDeep).then(modifier).testTag("signin-top-bar")) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            RoundIconButton(DfIcons.Close, stringResource(R.string.signin_close), actions.onClose, size = 40.dp)
            Spacer(Modifier.width(12.dp))
            SiteTile(site, 32.dp)
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.signin_title, site.title), fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        DfIcons.Lock, stringResource(if (ui.secure) R.string.signin_secure else R.string.signin_not_secure),
                        tint = if (ui.secure) c.successText else c.warningText, modifier = Modifier.size(12.dp)
                    )
                    Spacer(Modifier.width(4.dp))
                    Text(ui.host, fontFamily = DfMono, fontSize = 12.sp, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Spacer(Modifier.width(8.dp))
            RoundIconButton(DfIcons.Retry, stringResource(R.string.signin_reload), actions.onReload, size = 40.dp)
        }
        Box(Modifier.fillMaxWidth().height(2.dp)) {
            if (ui.progress in 0..99) {
                LinearProgressIndicator(
                    progress = { ui.progress / 100f }, color = c.primary, trackColor = c.border,
                    modifier = Modifier.fillMaxWidth().height(2.dp)
                )
            }
        }
    }
}

/** Below the site's page: the hint, or "Signed in" once the session cookie appears. */
@Composable
fun SignInBottomBar(site: SignInSite, signedIn: Boolean, onDone: () -> Unit, modifier: Modifier = Modifier) {
    val c = LocalDfColours.current
    Box(Modifier.fillMaxWidth().background(if (signedIn) c.successBg else c.backgroundDeep).then(modifier).testTag("signin-bottom-bar")) {
        AnimatedContent(
            targetState = signedIn,
            transitionSpec = { (fadeIn() + slideInVertically { it / 2 }) togetherWith fadeOut() },
            label = "signin-state"
        ) { done ->
            if (done) Success(site, onDone) else Hint(onDone)
        }
    }
}

@Composable
private fun Hint(onDone: () -> Unit) {
    val c = LocalDfColours.current
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(R.string.signin_hint), fontSize = 13.sp, lineHeight = 18.sp, color = c.muted, modifier = Modifier.weight(1f))
        Spacer(Modifier.width(12.dp))
        SecondaryButton(stringResource(R.string.signin_done), onDone)
    }
}

@Composable
private fun Success(site: SignInSite, onDone: () -> Unit) {
    val c = LocalDfColours.current
    Box(Modifier.fillMaxWidth().testTag("signin-success")) {
        Row(Modifier.padding(horizontal = 16.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(40.dp).clip(CircleShape).background(c.successText), contentAlignment = Alignment.Center) {
                Icon(DfIcons.Done, contentDescription = null, tint = c.successBg, modifier = Modifier.size(22.dp))
            }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.signin_success, site.title), fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = c.successText)
                Text(stringResource(R.string.signin_success_body), fontSize = 13.sp, color = c.successText)
            }
            Spacer(Modifier.width(12.dp))
            PrimaryButton(stringResource(R.string.signin_done), onDone)
        }
    }
}
