package com.downloadforge.app.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.shape.RoundedCornerShape
import com.downloadforge.app.R

/** The token set in use; custom drawing (segment blocks, badges, chips) reads it from here. */
val LocalDfColours = staticCompositionLocalOf { DfDarkColours }

/** Whether the dark tokens are in use (for the status bar icons). */
val LocalDfDark = staticCompositionLocalOf { true }

/** Source Code Pro for speeds, sizes and URLs (bundled, OFL; user decision 2026-11-25). */
val DfMono = FontFamily(Font(R.font.source_code_pro, FontWeight.Medium))

val DfControlShape = RoundedCornerShape(DF_RADIUS_CONTROL_DP.dp)
val DfCardShape = RoundedCornerShape(DF_RADIUS_CARD_DP.dp)

/** Caps labels ("TOTAL SPEED", "SAVE TO"): mono, spaced, muted. */
val DfCapsStyle = TextStyle(fontFamily = DfMono, fontSize = 11.sp, letterSpacing = 0.08.sp * 11)
val DfMonoStyle = TextStyle(fontFamily = DfMono, fontSize = 12.sp)

/** The navigation bar and rail roles (board: bg2 bar, accent icon on the selection pill). */
data class NavRoles(val container: androidx.compose.ui.graphics.Color, val selectedIcon: androidx.compose.ui.graphics.Color, val selectedLabel: androidx.compose.ui.graphics.Color, val indicator: androidx.compose.ui.graphics.Color, val unselected: androidx.compose.ui.graphics.Color)

/**
 * P13-6: the selected label is `text`, not the board's accent: `active` on `backgroundDeep` is
 * 4.31:1 in Light (below AA). The icon keeps the accent (3:1 for non-text is enough).
 */
fun navRoles(c: DfColours) = NavRoles(c.backgroundDeep, c.active, c.text, c.selection, c.muted)

/** Material 3 colours from the design tokens (plan P13-5). */
fun dfColorScheme(c: DfColours, dark: Boolean): ColorScheme {
    val base = if (dark) darkColorScheme() else lightColorScheme()
    return base.copy(
        primary = c.primary,
        onPrimary = c.onPrimary,
        primaryContainer = c.selection,
        onPrimaryContainer = c.text,
        inversePrimary = c.secondary,
        secondary = c.secondary,
        onSecondary = c.backgroundDeep,
        secondaryContainer = c.selection,
        onSecondaryContainer = c.active,
        tertiary = c.active,
        onTertiary = c.onPrimary,
        background = c.background,
        onBackground = c.text,
        surface = c.surface,
        onSurface = c.text,
        surfaceVariant = c.raised,
        onSurfaceVariant = c.muted,
        surfaceTint = c.primary,
        inverseSurface = c.text,
        inverseOnSurface = c.background,
        error = c.dangerText,
        onError = c.background,
        errorContainer = c.warningBg,
        onErrorContainer = c.warningText,
        outline = c.border,
        outlineVariant = c.border,
        surfaceBright = c.raised,
        surfaceDim = c.backgroundDeep,
        surfaceContainerLowest = c.background,
        surfaceContainerLow = c.surface,
        surfaceContainer = c.backgroundDeep,
        surfaceContainerHigh = c.surface,
        surfaceContainerHighest = c.raised,
    )
}

/**
 * The app theme: Dark, Light or System (isSystemInDarkTheme), from the generated Tokens.kt.
 * Wallpaper colours (Android 12+) replace only the Material roles, never the tokens.
 */
@Composable
fun DownloadForgeTheme(
    appearance: Appearance = Appearance.SYSTEM,
    dynamicColour: Boolean = false,
    content: @Composable () -> Unit
) {
    val dark = appearance.isDark(isSystemInDarkTheme())
    val tokens = dfColours(dark)
    val scheme = if (dynamicColour && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        val ctx = LocalContext.current
        if (dark) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
    } else {
        dfColorScheme(tokens, dark)
    }
    CompositionLocalProvider(LocalDfColours provides tokens, LocalDfDark provides dark) {
        MaterialTheme(colorScheme = scheme, typography = Typography(), content = content)
    }
}
