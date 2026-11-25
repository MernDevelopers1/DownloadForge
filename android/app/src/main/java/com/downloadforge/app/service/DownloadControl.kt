package com.downloadforge.app.service

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.downloadforge.app.DownloadForgeApplication

/** Actions shared by the queue card, the notification and the widget. */
object DownloadControl {
    private val running = setOf("probing", "downloading", "assembling")

    /** Pauses every running engine download; returns how many were paused. */
    fun pauseAll(context: Context): Int {
        val engine = DownloadForgeApplication.instance.engine
        var n = 0
        for (job in engine.listDownloads()) {
            if (job.status !in running) continue
            try {
                engine.pauseDownload(job.id)
                n++
            } catch (e: Exception) {
                android.util.Log.w("DownloadControl", "pause ${job.id}: ${e.message}")
            }
        }
        return n
    }
}

/** "Pause all" from the notification and the widget: no activity, no foreground service start. */
class ControlReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == ACTION_PAUSE_ALL) DownloadControl.pauseAll(context)
    }

    companion object {
        const val ACTION_PAUSE_ALL = "com.downloadforge.app.action.PAUSE_ALL"

        fun pauseAllIntent(context: Context): Intent =
            Intent(context, ControlReceiver::class.java).setAction(ACTION_PAUSE_ALL)
    }
}
