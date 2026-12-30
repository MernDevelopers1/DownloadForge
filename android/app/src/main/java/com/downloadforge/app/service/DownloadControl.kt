package com.downloadforge.app.service

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.downloadforge.app.DownloadForgeApplication

/** Actions shared by the queue card, the notification and the widget. */
object DownloadControl {
    /** Pauses active and waiting native jobs as one operation. */
    fun pauseAll(): Int = DownloadForgeApplication.instance.engine.pauseAllDownloads().toInt()
}

/** "Pause all" from the notification and the widget: no activity, no foreground service start. */
class ControlReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == ACTION_PAUSE_ALL) DownloadControl.pauseAll()
    }

    companion object {
        const val ACTION_PAUSE_ALL = "com.downloadforge.app.action.PAUSE_ALL"

        fun pauseAllIntent(context: Context): Intent =
            Intent(context, ControlReceiver::class.java).setAction(ACTION_PAUSE_ALL)
    }
}
