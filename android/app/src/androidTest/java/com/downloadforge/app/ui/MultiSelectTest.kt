package com.downloadforge.app.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.Tab
import com.downloadforge.app.ui.screens.DownloadsActions
import com.downloadforge.app.ui.screens.DownloadsScreen
import com.downloadforge.app.ui.theme.Appearance
import com.downloadforge.app.ui.theme.DownloadForgeTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary

/** Multi-select on the Downloads list: long-press starts it, taps toggle, the bar acts on the picks. */
@RunWith(AndroidJUnit4::class)
class MultiSelectTest {
    @get:Rule val rule = createComposeRule()

    private val mb = 1024L * 1024L

    private fun job(id: String, status: String, done: Long, total: Long, err: String? = null) = AndroidJobSummary(
        id, "https://files.example.com/$id.zip", "$id.zip", "/storage/emulated/0/Download/DownloadForge", null,
        total.toULong(), done.toULong(), status, "Compressed", if (err != null) "NETWORK" else null, err, false
    )

    private val rows = DownloadRows.build(
        listOf(
            job("run", "downloading", 5 * mb, 10 * mb),
            job("paused", "paused", 3 * mb, 10 * mb),
            job("done", "complete", 10 * mb, 10 * mb),
            job("failed", "error", 1 * mb, 10 * mb, err = "no connection"),
        ),
        mapOf("run" to AndroidJobProgress("run", "downloading", (10 * mb).toULong(), (5 * mb).toULong(), mb.toULong(), 50.0, "x", null, null, null, emptyList()))
    )

    @Test
    fun longPressSelectsTapsToggleAndTheBarActsOnThePicks() {
        var selection by mutableStateOf(emptySet<String>())
        var opened: String? = null
        var started = 0
        var paused = 0
        var deleted = 0
        rule.setContent {
            DownloadForgeTheme(Appearance.DARK) {
                DownloadsScreen(rows, Tab.ALL, "", false, DownloadsActions(
                    onOpenRow = { opened = it.id },
                    onSelect = { selection = it },
                    onStartSelected = { started++ },
                    onPauseSelected = { paused++ },
                    onDeleteSelected = { deleted++ },
                ), selection = selection)
            }
        }
        // A plain tap opens the row; no selection yet.
        rule.onNodeWithTag("row-done").performClick()
        assertEquals("done", opened)
        assertEquals(emptySet<String>(), selection)

        // Long-press starts selecting: the header and the bar replace the title and the row buttons.
        opened = null
        rule.onNodeWithTag("row-paused").performTouchInput { longClick() }
        assertEquals(setOf("paused"), selection)
        rule.onNodeWithText("1 selected").assertIsDisplayed()
        rule.onNodeWithTag("row-paused").assertIsSelected()
        rule.onNodeWithText("Start (1)").assertIsDisplayed()
        rule.onNodeWithTag("selection-pause").assertIsNotEnabled()

        // While selecting, a tap adds a row instead of opening it.
        rule.onNodeWithTag("row-run").performClick()
        assertNull(opened)
        assertEquals(setOf("paused", "run"), selection)
        rule.onNodeWithText("Pause (1)").assertIsDisplayed()
        rule.onNodeWithText("Delete (2)").assertIsDisplayed()

        // Select all, then the bar's actions.
        rule.onNodeWithTag("select-all").performClick()
        assertEquals(setOf("run", "paused", "done", "failed"), selection)
        rule.onNodeWithText("4 selected").assertIsDisplayed()
        rule.onNodeWithText("Start (2)").performClick() // paused + failed (retried)
        rule.onNodeWithText("Pause (1)").performClick()
        rule.onNodeWithText("Delete (4)").performClick()
        assertEquals(1, started); assertEquals(1, paused); assertEquals(1, deleted)

        // Select all again clears; the clear button leaves selection mode.
        rule.onNodeWithTag("select-all").performClick()
        assertEquals(emptySet<String>(), selection)
        rule.onNodeWithText("Downloads").assertIsDisplayed()
    }
}
