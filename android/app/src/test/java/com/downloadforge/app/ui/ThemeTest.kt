package com.downloadforge.app.ui

import com.downloadforge.app.FakePrefs
import com.downloadforge.app.storage.AppSettings
import com.downloadforge.app.ui.theme.Appearance
import com.downloadforge.app.ui.theme.DfDarkColours
import com.downloadforge.app.ui.theme.DfLightColours
import com.downloadforge.app.ui.theme.dfColorScheme
import com.downloadforge.app.ui.theme.dfColours
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** P13-0 Android: the theme comes from the generated tokens and the stored appearance. */
class ThemeTest {

    @Test
    fun appearanceKeysRoundTripAndUnknownMeansSystem() {
        for (a in Appearance.entries) assertEquals(a, Appearance.fromKey(a.key))
        assertEquals(Appearance.SYSTEM, Appearance.fromKey(null))
        assertEquals(Appearance.SYSTEM, Appearance.fromKey("purple"))
        assertEquals(listOf("dark", "light", "system"), Appearance.entries.map { it.key })
    }

    @Test
    fun systemFollowsTheOsAndDarkAndLightDoNot() {
        assertTrue(Appearance.SYSTEM.isDark(systemDark = true))
        assertFalse(Appearance.SYSTEM.isDark(systemDark = false))
        assertTrue(Appearance.DARK.isDark(systemDark = false))
        assertFalse(Appearance.LIGHT.isDark(systemDark = true))
    }

    @Test
    fun tokenSetFollowsTheAppearance() {
        assertSame(DfDarkColours, dfColours(dark = true))
        assertSame(DfLightColours, dfColours(dark = false))
    }

    @Test
    fun materialColourSchemeIsMappedFromTheTokens() {
        for ((dark, c) in listOf(true to DfDarkColours, false to DfLightColours)) {
            val s = dfColorScheme(c, dark)
            assertEquals(c.primary, s.primary)
            assertEquals(c.onPrimary, s.onPrimary)
            assertEquals(c.secondary, s.secondary)
            assertEquals(c.background, s.background)
            assertEquals(c.text, s.onBackground)
            assertEquals(c.surface, s.surface)
            assertEquals(c.text, s.onSurface)
            assertEquals(c.raised, s.surfaceVariant)
            assertEquals(c.muted, s.onSurfaceVariant)
            assertEquals(c.border, s.outline)
            assertEquals(c.dangerText, s.error)
            // Navigation bar (board: bg2) and dialogs/sheets.
            assertEquals(c.backgroundDeep, s.surfaceContainer)
            assertEquals(c.surface, s.surfaceContainerHigh)
            assertEquals(c.surface, s.surfaceContainerLow)
            assertEquals(c.selection, s.secondaryContainer)
            assertEquals(c.active, s.onSecondaryContainer)
        }
    }

    @Test
    fun settingsKeepTheAppearanceAcrossARestartAndPublishChanges() {
        val prefs = FakePrefs()
        val settings = AppSettings(prefs)
        assertEquals(Appearance.SYSTEM, settings.appearance.value)
        settings.setAppearance(Appearance.LIGHT)
        assertEquals(Appearance.LIGHT, settings.appearance.value)
        assertEquals("light", prefs.values["appearance"])
        assertEquals(Appearance.LIGHT, AppSettings(prefs).appearance.value)
    }

    @Test
    fun wallpaperColoursAreOffByDefault() {
        val settings = AppSettings(FakePrefs())
        assertFalse(settings.dynamicColour.value)
        settings.setDynamicColour(true)
        assertTrue(settings.dynamicColour.value)
    }
}
