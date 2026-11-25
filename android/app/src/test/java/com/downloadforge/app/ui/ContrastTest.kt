package com.downloadforge.app.ui

import androidx.compose.ui.graphics.Color
import com.downloadforge.app.ui.theme.DfDarkColours
import com.downloadforge.app.ui.theme.DfLightColours
import com.downloadforge.app.ui.theme.navRoles
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.pow

/** P13-6 accessibility: the colour roles the Android screens really use, in both themes (WCAG). */
class ContrastTest {
    private fun lum(c: Color): Double {
        fun ch(v: Float) = if (v <= 0.04045f) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
        return 0.2126 * ch(c.red) + 0.7152 * ch(c.green) + 0.0722 * ch(c.blue)
    }

    private fun ratio(a: Color, b: Color): Double {
        val (hi, lo) = listOf(lum(a), lum(b)).sortedDescending()
        return (hi + 0.05) / (lo + 0.05)
    }

    private fun check(what: String, fg: Color, bg: Color, min: Double) {
        val r = ratio(fg, bg)
        assertTrue("$what: %.2f < $min".format(r), r >= min)
    }

    @Test
    fun navigationLabelsAndIconsAreReadableInBothThemes() {
        for ((name, c) in listOf("dark" to DfDarkColours, "light" to DfLightColours)) {
            val n = navRoles(c)
            check("$name selected label", n.selectedLabel, n.container, 4.5)
            check("$name unselected label", n.unselected, n.container, 4.5)
            // Icons are not text: WCAG 1.4.11 asks 3:1 against what is behind them.
            check("$name selected icon", n.selectedIcon, n.indicator, 3.0)
        }
    }

    @Test
    fun cardTextsAreReadableInBothThemes() {
        for ((name, c) in listOf("dark" to DfDarkColours, "light" to DfLightColours)) {
            check("$name failed card name", c.text, c.warningBg, 4.5)
            check("$name failed card line", c.warningText, c.warningBg, 4.5)
            check("$name badge", c.warningText, c.raised, 4.5)
            check("$name meta on a selected card", c.muted, c.selection, 4.5)
            check("$name caps on the hero", c.muted, c.hero, 4.5)
            check("$name button", c.onPrimary, c.primary, 4.5)
            // The total speed is 30 sp bold: large text, 3:1.
            check("$name total speed", c.active, c.hero, 3.0)
        }
    }
}
