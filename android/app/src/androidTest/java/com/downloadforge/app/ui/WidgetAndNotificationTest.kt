package com.downloadforge.app.ui

import android.Manifest
import android.app.NotificationManager
import android.content.Context
import android.view.View
import android.widget.FrameLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import com.downloadforge.app.R
import com.downloadforge.app.service.FinishedNotifier
import com.downloadforge.app.service.NotificationModel
import com.downloadforge.app.widget.WidgetRow
import com.downloadforge.app.widget.WidgetState
import com.downloadforge.app.widget.WidgetUpdater
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Boards "MobWidget" and "MobNotification" on the device. */
@RunWith(AndroidJUnit4::class)
class WidgetAndNotificationTest {
    @get:Rule val notifications: GrantPermissionRule = GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)

    private val context: Context = ApplicationProvider.getApplicationContext()

    private fun inflate(dark: Boolean, state: WidgetState): View =
        WidgetUpdater.downloadsViews(context, state, dark).apply(context, FrameLayout(context))

    @Test
    fun downloadsWidgetShowsTheHeaderAndUpToThreeRows() {
        for (dark in listOf(true, false)) {
            val v = inflate(dark, WidgetState("14.8 MB/s", 3, listOf(WidgetRow("a", "Timber Hut Build.mp4", 62), WidgetRow("b", "ubuntu-26.04.iso", 31))))
            assertEquals("14.8 MB/s · 3 active", v.findViewById<TextView>(R.id.header_sub).text.toString())
            assertEquals("Timber Hut Build.mp4", v.findViewById<TextView>(R.id.row1_name).text.toString())
            assertEquals("62%", v.findViewById<TextView>(R.id.row1_pct).text.toString())
            assertEquals(62, v.findViewById<ProgressBar>(R.id.row1_bar).progress)
            assertEquals(31, v.findViewById<ProgressBar>(R.id.row2_bar).progress)
            assertEquals(View.VISIBLE, v.findViewById<View>(R.id.row2).visibility)
            assertEquals(View.GONE, v.findViewById<View>(R.id.row3).visibility)
            assertEquals(View.GONE, v.findViewById<View>(R.id.widget_idle).visibility)
            // Dark and light use their own token colours (the generated df_tokens.xml).
            val text = v.findViewById<TextView>(R.id.row1_name).currentTextColor
            assertEquals(context.getColor(if (dark) R.color.df_dark_text else R.color.df_light_text), text)
        }
    }

    @Test
    fun idleWidgetSaysNothingIsDownloading() {
        val v = inflate(dark = true, WidgetState("0 B/s", 0, emptyList()))
        assertEquals(View.VISIBLE, v.findViewById<View>(R.id.widget_idle).visibility)
        assertEquals(View.GONE, v.findViewById<View>(R.id.row1).visibility)
    }

    private fun now(id: Int) = (context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager)
        .activeNotifications.firstOrNull { it.id == id }?.notification

    /** notify() is asynchronous: wait up to 3 s for [id] to show (or, with [gone], to go). */
    private fun posted(id: Int, gone: Boolean = false, title: String? = null): android.app.Notification? {
        val end = System.currentTimeMillis() + 3000
        while (System.currentTimeMillis() < end) {
            val n = now(id)
            if (gone && n == null) return null
            if (!gone && n != null && (title == null || n.extras.getString("android.title") == title)) return n
            Thread.sleep(100)
        }
        return now(id)
    }

    @Test
    fun finishedAndFailedNotificationsFollowTheBoard() {
        val jobId = "p13-notification-test"
        val id = NotificationModel.finishedId(jobId)
        try {
            FinishedNotifier.complete(context, jobId, "/storage/emulated/0/Download/DownloadForge/Music/night-drive-mix.mp3")
            val done = posted(id)
            assertNotNull(done)
            assertEquals("Download complete", done!!.extras.getString("android.title"))
            assertEquals("night-drive-mix.mp3 saved to Downloads", done.extras.getCharSequence("android.text").toString())
            assertEquals(listOf("Open", "Share"), done.actions.map { it.title.toString() })

            FinishedNotifier.failed(context, jobId, "dataset-part-001.zip", "no connection")
            val failed = posted(id, title = "Download failed")!!
            assertEquals("Download failed", failed.extras.getString("android.title"))
            assertEquals("dataset-part-001.zip: no connection. Progress saved.", failed.extras.getCharSequence("android.text").toString())
            assertEquals(listOf("Retry"), failed.actions.map { it.title.toString() })

            FinishedNotifier.clear(context, jobId)
            assertNull(posted(id, gone = true))
        } finally {
            FinishedNotifier.clear(context, jobId)
        }
    }
}
