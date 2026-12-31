package com.downloadforge.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.downloadforge.app.service.QueueSchedule
import com.downloadforge.app.ui.model.DownloadRow
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.Tab
import com.downloadforge.app.ui.screens.AddDownloadContent
import com.downloadforge.app.ui.screens.DetailActions
import com.downloadforge.app.ui.screens.DetailScreen
import com.downloadforge.app.ui.screens.DownloadsActions
import com.downloadforge.app.ui.screens.DownloadsScreen
import com.downloadforge.app.ui.screens.PermissionScreen
import com.downloadforge.app.ui.screens.QueuesScreen
import com.downloadforge.app.ui.screens.SettingsActions
import com.downloadforge.app.ui.screens.SettingsScreen
import com.downloadforge.app.ui.screens.SettingsUi
import com.downloadforge.app.ui.screens.ShareSheet
import com.downloadforge.app.ui.theme.Appearance
import com.downloadforge.app.ui.theme.DfColours
import com.downloadforge.app.ui.theme.DfDarkColours
import com.downloadforge.app.ui.theme.DfLightColours
import com.downloadforge.app.ui.theme.DownloadForgeTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.download_jni.AndroidJobProgress
import uniffi.download_jni.AndroidJobSummary
import uniffi.download_jni.AndroidSegment
import java.time.DayOfWeek
import java.time.LocalDateTime
import kotlin.math.abs

/**
 * P13-5: every Mob* screen in Dark and Light: its texts and actions, and real pixels against the
 * generated tokens (background, the segment blocks, the connection cells, the selected controls).
 */
@RunWith(AndroidJUnit4::class)
class ScreensTest {
    @get:Rule val rule = createComposeRule()

    private val mb = 1024L * 1024L
    private var appearance by mutableStateOf(Appearance.DARK)

    private fun job(id: String, name: String, status: String, done: Long, total: Long, err: String? = null) = AndroidJobSummary(
        id, "https://videos.example.com/$name", name, "/storage/emulated/0/Download/DownloadForge/Video", null,
        total.toULong(), done.toULong(), status, "Video", if (err != null) "NETWORK" else null, err, false
    )

    private val segments = List(16) { i ->
        val len = 100uL
        val done = when { i < 10 -> 100uL; i == 10 -> 50uL; else -> 0uL }
        AndroidSegment(i.toUInt(), i.toULong() * len, (i + 1).toULong() * len, done, i < 10)
    }

    private val rows: List<DownloadRow> = DownloadRows.build(
        listOf(
            job("a", "Timber Hut Build, 4K timelapse.mp4", "downloading", 255 * mb, 412 * mb),
            job("b", "dataset-part-001.zip", "queued", 0, 2150 * mb),
            job("c", "night-drive-mix.mp3", "complete", 142 * mb, 142 * mb),
            job("e", "broken.iso", "error", 31 * mb, 100 * mb, err = "no connection"),
        ),
        mapOf("a" to AndroidJobProgress("a", "downloading", (412 * mb).toULong(), (255 * mb).toULong(), (13 * mb).toULong(), 61.9, "x", null, null, null, segments))
    )

    private fun tokens(): DfColours = if (appearance == Appearance.DARK) DfDarkColours else DfLightColours

    private fun show(content: @Composable () -> Unit) = rule.setContent { DownloadForgeTheme(appearance) { content() } }

    /** Runs [check] in Dark, then switches the same composition to Light and runs it again. */
    private fun bothThemes(check: (DfColours) -> Unit) {
        appearance = Appearance.DARK
        rule.waitForIdle()
        check(DfDarkColours)
        appearance = Appearance.LIGHT
        rule.waitForIdle()
        check(DfLightColours)
    }

    private fun assertColour(expected: Color, actual: Color, what: String) {
        val ok = abs(expected.red - actual.red) < 0.02f && abs(expected.green - actual.green) < 0.02f && abs(expected.blue - actual.blue) < 0.02f
        assertTrue("$what: expected $expected, was $actual", ok)
    }

    private fun pixel(tag: String, fx: Float, fy: Float, index: Int = 0): Color {
        val image = rule.onAllNodesWithTag(tag, useUnmergedTree = true)[index].captureToImage()
        save(image, "$tag-${appearance.key}")
        val map = image.toPixelMap()
        return map[(map.width * fx).toInt().coerceIn(0, map.width - 1), (map.height * fy).toInt().coerceIn(0, map.height - 1)]
    }

    /** Every capture lands in the app's external files (adb pull) for the report and the review. */
    private fun save(image: androidx.compose.ui.graphics.ImageBitmap, name: String) {
        val dir = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir("p13-captures") ?: return
        java.io.File(dir, "$name.png").outputStream().use { image.asAndroidBitmap().compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun downloadsScreenFollowsTheBoardInBothThemes() {
        var tab: Tab? = null
        var action: String? = null
        var removed: String? = null
        show {
            DownloadsScreen(rows, Tab.ALL, "", false, DownloadsActions(
                onTab = { tab = it }, onRowAction = { action = it.id }, onRemove = { removed = it.id }
            ))
        }
        bothThemes { c ->
            rule.onNodeWithText("Downloads").assertIsDisplayed()
            rule.onNodeWithText("TOTAL SPEED").assertIsDisplayed()
            rule.onNodeWithText("1 active").assertIsDisplayed()
            rule.onNodeWithText("1 queued").assertIsDisplayed()
            rule.onNodeWithText("61% · 255 / 412 MB · 13 MB/s").assertIsDisplayed()
            rule.onNodeWithText("Queued · 2.1 GB").assertIsDisplayed()
            rule.onNodeWithText("Saved to Downloads · 142 MB").assertIsDisplayed()
            rule.onNodeWithText("Failed: no connection. 31% saved.").assertIsDisplayed()
            // Background, then the running row's blocks: done (primary), the active edge (secondary), empty (border).
            assertColour(c.background, pixel("downloads-screen", 0.01f, 0.995f), "background")
            assertColour(c.primary, pixel("segment-bar", 0.5f / 16, 0.5f), "done block")
            assertColour(c.secondary, pixel("segment-bar", 9.5f / 16, 0.5f), "active block")
            assertColour(c.border, pixel("segment-bar", 15.5f / 16, 0.5f), "empty block")
            // The failed card is on the warning background.
            assertColour(c.warningBg, pixel("failed-e", 0.5f, 0.03f), "failed card")
        }
        rule.onNodeWithText("Queued").performClick()
        assertEquals(Tab.QUEUED, tab)
        rule.onNodeWithContentDescription("Pause Timber Hut Build, 4K timelapse.mp4").performClick()
        assertEquals("a", action)
        rule.onNodeWithText("Remove").performClick()
        assertEquals("e", removed)
    }

    @Test
    fun downloadsScreenShowsTheEmptyState() {
        show { DownloadsScreen(emptyList(), Tab.ALL, "", false, DownloadsActions()) }
        bothThemes { c ->
            rule.onNodeWithText("No downloads yet").assertIsDisplayed()
            rule.onNodeWithText("Share a link from your browser to DownloadForge, or tap Add to paste one.").assertIsDisplayed()
            assertColour(c.background, pixel("downloads-screen", 0.5f, 0.99f), "background")
        }
    }

    @Test
    fun nonResumableVideoOffersStopInsteadOfPause() {
        var stopped = false
        val video = rows.first { it.id == "a" }.copy(action = com.downloadforge.app.ui.model.RowAction.STOP)
        show { DetailScreen(video, DetailActions(onStop = { stopped = true })) }
        rule.onNodeWithText("Pause").assertDoesNotExist()
        rule.onNodeWithText("Stopping cancels this video download. You cannot resume it.").assertIsDisplayed()
        rule.onNodeWithText("Stop").performClick()
        rule.runOnIdle { check(stopped) }
    }

    @Test
    fun detailScreenShowsOneCellPerConnection() {
        var paused = false
        show { DetailScreen(rows.first { it.id == "a" }, DetailActions(onPause = { paused = true })) }
        bothThemes { c ->
            rule.onNodeWithText("Download detail").assertIsDisplayed()
            rule.onNodeWithText("61%").assertIsDisplayed()
            rule.onNodeWithText("13 MB/s").assertIsDisplayed()
            rule.onNodeWithText("16 CONNECTIONS").assertIsDisplayed()
            rule.onNodeWithText("Downloading").assertIsDisplayed()
            // Row 1 cell 1 is done (primary); row 2 cell 3 (index 10) half full: secondary below, raised above.
            assertColour(c.primary, pixel("connection-grid", 0.5f / 8, 0.25f), "done cell")
            assertColour(c.secondary, pixel("connection-grid", 2.5f / 8, 0.95f), "half cell, lower part")
            assertColour(c.raised, pixel("connection-grid", 2.5f / 8, 0.58f), "half cell, upper part")
            assertColour(c.raised, pixel("connection-grid", 7.5f / 8, 0.75f), "empty cell")
        }
        rule.onNodeWithText("Pause").performClick()
        assertTrue(paused)
    }

    @Test
    fun detailButtonsFollowTheState() {
        var row by mutableStateOf(rows.first { it.id == "c" })
        var opened = false
        var retried = false
        show { DetailScreen(row, DetailActions(onOpen = { opened = true }, onRetry = { retried = true })) }
        rule.onNodeWithText("Finished").assertIsDisplayed()
        rule.onNodeWithText("Open").performClick()
        assertTrue(opened)
        row = rows.first { it.id == "e" }
        rule.waitForIdle()
        rule.onNodeWithText("Remove").assertIsDisplayed()
        rule.onNodeWithText("Retry").performClick()
        assertTrue(retried)
    }

    @Test
    fun addSheetShowsTheFileAndStartsTheDownload() {
        var added: Triple<String, Int, Boolean>? = null
        show {
            AddDownloadContent(8, "Downloads / DownloadForge", { url, _, conns, now -> added = Triple(url, conns, now) })
        }
        rule.onNodeWithText("Start download").assertIsNotEnabled()
        rule.onNodeWithTag("link-field").performTextInput("https://files.example.com/project-files.zip")
        bothThemes { c ->
            rule.onNodeWithText("project-files.zip").assertIsDisplayed()
            rule.onNodeWithText("Ready").assertIsDisplayed()
            rule.onNodeWithText("Downloads / DownloadForge").assertIsDisplayed()
            assertColour(c.surface, pixel("link-preview", 0.97f, 0.5f), "file card")
        }
        rule.onNodeWithContentDescription("More connections").performClick()
        rule.onNodeWithText("Start download").assertIsEnabled().performClick()
        assertEquals(Triple("https://files.example.com/project-files.zip", 9, true), added)
    }

    @Test
    fun addSheetRefusesALinkThatIsNotOne() {
        show { AddDownloadContent(8, "x", { _, _, _, _ -> }) }
        rule.onNodeWithTag("link-field").performTextInput("file:///sdcard/secret")
        rule.onNodeWithText("Check the link").assertIsDisplayed()
        rule.onNodeWithText("Start download").assertIsNotEnabled()
    }

    @Test
    fun queuesScreenControlsTheQueueAndItsSchedule() {
        var schedule by mutableStateOf(QueueSchedule())
        var paused = false
        show {
            QueuesScreen(rows, schedule, { schedule = it }, {}, { paused = true }, now = LocalDateTime.of(2026, 11, 23, 1, 0))
        }
        bothThemes { c ->
            rule.onNodeWithText("Main queue").assertIsDisplayed()
            // Two waiting/running files here; "1 files" was seen on the phone, so plurals are used.
            rule.onNodeWithText("2 files · 2.5 GB").assertIsDisplayed()
            rule.onNodeWithText("Running").assertIsDisplayed()
            rule.onNodeWithTag("start-time", useUnmergedTree = true).assertIsDisplayed()
            assertColour(c.background, pixel("queues-screen", 0.01f, 0.995f), "background")
        }
        rule.onNodeWithText("Pause queue").performClick()
        assertTrue(paused)
        rule.onNodeWithText("Start the queue on a schedule").performClick()
        assertTrue(schedule.enabled)
        rule.onNodeWithContentDescription("Saturday").performClick()
        assertEquals(setOf(DayOfWeek.SATURDAY), schedule.days)
        rule.onNodeWithText("Wi-Fi only").performClick()
        assertTrue(schedule.wifiOnly)
        rule.onNodeWithText("Next start: Sat 02:00").assertIsDisplayed()
    }

    @Test
    fun settingsScreenSwitchesTheAppearance() {
        var ui by mutableStateOf(SettingsUi(Appearance.DARK, false, 8, 0, "/storage/emulated/0/Download/DownloadForge", true, true, false, false))
        var sound: Boolean? = null
        var recover: Boolean? = null
        show {
            SettingsScreen(ui, SettingsActions(
                onAppearance = { appearance = it; ui = ui.copy(appearance = it) },
                onSoundWhenFinished = { sound = it },
                onResumeAtBoot = { recover = it },
            ))
        }
        rule.onNodeWithText("APPEARANCE").assertIsDisplayed()
        rule.onNodeWithText("Connections per download").assertIsDisplayed()
        rule.onNodeWithText("Parallel downloads").assertIsDisplayed()
        rule.onNodeWithText("3").assertIsDisplayed()
        rule.onNodeWithText("Off").assertIsDisplayed()
        rule.onNodeWithText("Downloads / DownloadForge").assertIsDisplayed()
        assertColour(DfDarkColours.primary, pixel("theme-dark", 0.04f, 0.5f), "selected card (dark)")
        // A tap on Light re-themes the screen at once.
        rule.onNodeWithText("Light").performClick()
        rule.mainClock.advanceTimeBy(2_000) // let the ripple fade
        rule.waitForIdle()
        assertEquals(Appearance.LIGHT, appearance)
        // The tapped card may still carry its ripple: check its state, and the untouched Dark card's colour.
        rule.onNodeWithTag("theme-light").assertIsSelected()
        assertColour(DfLightColours.surface, pixel("theme-dark", 0.04f, 0.5f), "unselected card (light)")
        assertColour(DfLightColours.background, pixel("settings-screen", 0.01f, 0.01f), "light background")
        rule.onNodeWithText("Resume interrupted file downloads after reboot").performScrollTo().assertIsDisplayed().performClick()
        rule.runOnIdle { assertEquals(true, recover) }
        rule.onNodeWithText("Play sound when finished").performScrollTo().assertIsDisplayed().performClick()
        rule.runOnIdle { assertEquals(true, sound) }
    }

    @Test
    fun permissionScreenFollowsTheBoard() {
        var allowed = false
        var later = false
        show { PermissionScreen(notificationsGranted = true, backgroundAllowed = false, onAllow = { allowed = true }, onNotNow = { later = true }) }
        bothThemes { c ->
            rule.onNodeWithText("Two quick permissions").assertIsDisplayed()
            rule.onNodeWithText("Allowed").assertIsDisplayed()
            assertColour(c.background, pixel("permission-screen", 0.01f, 0.5f), "background")
        }
        rule.onNodeWithText("Allow").performClick()
        rule.onNodeWithText("Not now").performClick()
        assertTrue(allowed && later)
    }

    @Test
    fun shareSheetFollowsTheBoard() {
        var started = false
        show { ShareSheet("https://files.example.com/project-files.zip", "Chrome", {}, { started = true }) }
        bothThemes { c ->
            rule.onNodeWithText("Download this link?").assertIsDisplayed()
            rule.onNodeWithText("SHARED FROM CHROME").assertIsDisplayed()
            rule.onNodeWithText("Public link").assertIsDisplayed()
            assertColour(c.surface, pixel("share-sheet", 0.995f, 0.5f), "sheet")
        }
        rule.onNodeWithText("Start download").performClick()
        assertTrue(started)
    }

    /**
     * The README and report screenshots: each screen with the sample data above (never the
     * user's own downloads), phone size, Dark and Light. Pulled from the app's external files.
     */
    @Test
    fun capturesTheScreensForTheDocs() {
        var screen by mutableStateOf(0)
        val names = listOf("downloads", "detail", "queues", "settings", "add", "share", "permission")
        show {
            Box(Modifier.requiredSize(384.dp, 820.dp).testTag("doc-frame")) {
                androidx.compose.foundation.layout.Column(
                    Modifier.fillMaxSize().background(com.downloadforge.app.ui.theme.LocalDfColours.current.background)
                ) {
                    when (screen) {
                        0 -> DownloadsScreen(rows, Tab.ALL, "", false, DownloadsActions())
                        1 -> DetailScreen(rows.first { it.id == "a" }, DetailActions())
                        2 -> QueuesScreen(rows, QueueSchedule(true, 2, 0, setOf(DayOfWeek.MONDAY, DayOfWeek.WEDNESDAY, DayOfWeek.FRIDAY), wifiOnly = true), {}, {}, {}, now = LocalDateTime.of(2026, 11, 23, 1, 0))
                        3 -> SettingsScreen(SettingsUi(appearance, false, 8, 0, "/storage/emulated/0/Download/DownloadForge", true, true, false, false), SettingsActions())
                        4 -> AddDownloadContent(8, "Downloads / DownloadForge", { _, _, _, _ -> }, initialUrl = "https://files.example.com/project-files.zip")
                        5 -> Box(Modifier.requiredSize(384.dp, 820.dp), contentAlignment = androidx.compose.ui.Alignment.BottomCenter) {
                            ShareSheet("https://files.example.com/project-files.zip", "Chrome", {}, {})
                        }
                        else -> PermissionScreen(notificationsGranted = true, backgroundAllowed = false, onAllow = {}, onNotNow = {})
                    }
                }
            }
        }
        for (i in names.indices) {
            screen = i
            bothThemes { _ ->
                save(rule.onNodeWithTag("doc-frame").captureToImage(), "doc-${names[i]}-${appearance.key}")
            }
        }
    }

    @Test
    fun theWholeAppTakesTheTabletLayoutFrom600dp() {
        val vm = DownloadViewModel(androidx.test.core.app.ApplicationProvider.getApplicationContext())
        var wide by mutableStateOf(true)
        show {
            Box(Modifier.requiredSize(if (wide) 900.dp else 380.dp, 640.dp)) { DownloadForgeApp(vm, null, {}) }
        }
        // The 900 dp box is wider than the phone, so its edges are off screen: exists, not displayed.
        rule.onNodeWithTag("nav-rail").assertExists()
        rule.onNodeWithTag("detail-pane").assertExists()
        assertEquals(0, rule.onAllNodesWithTag("nav-bar").fetchSemanticsNodes().size)
        wide = false
        rule.waitForIdle()
        rule.onNodeWithTag("nav-bar").assertExists()
        assertEquals(0, rule.onAllNodesWithTag("nav-rail").fetchSemanticsNodes().size)
    }
}
