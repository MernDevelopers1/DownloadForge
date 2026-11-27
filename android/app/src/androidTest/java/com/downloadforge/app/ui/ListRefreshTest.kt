package com.downloadforge.app.ui

import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.downloadforge.app.DownloadForgeApplication
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * User report 2026-11-25 (phone run): a job added outside the screen (a playlist batch, the
 * TikTok fallback, a queued add) sent no engine event, so the list never showed it.
 * Coming back to the app reloads the list.
 */
@RunWith(AndroidJUnit4::class)
class ListRefreshTest {
    @Test
    fun aJobAddedOutsideTheScreenShowsWhenTheAppComesBack() {
        val app = ApplicationProvider.getApplicationContext<android.app.Application>()
        val vm = InstrumentationRegistry.getInstrumentation().let { inst ->
            var v: DownloadViewModel? = null
            inst.runOnMainSync { v = DownloadViewModel(app) }
            v!!
        }
        val engine = DownloadForgeApplication.instance.engine
        val dir = app.filesDir.resolve("list-refresh-test").apply { mkdirs() }
        // Let the first load finish, then add a job behind the screen's back (no start, no event).
        Thread.sleep(1500)
        // The engine probes the link when it is added: use the testkit server (adb reverse).
        val url = InstrumentationRegistry.getArguments().getString("testkit_url")
        org.junit.Assume.assumeTrue("needs -e testkit_url (device_server + adb reverse)", url != null)
        val id = engine.addDownload(url!!, "list-refresh.bin", dir.path, 1u, false)
        try {
            Thread.sleep(1000)
            assertTrue("seen before the screen came back", vm.downloads.value.none { it.id == id })
            vm.onScreenShown()
            val end = System.currentTimeMillis() + 5000
            while (System.currentTimeMillis() < end && vm.downloads.value.none { it.id == id }) Thread.sleep(100)
            assertTrue("a job added outside the screen is listed", vm.downloads.value.any { it.id == id })
        } finally {
            engine.removeDownload(id, true)
        }
    }
}
