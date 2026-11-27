package com.downloadforge.app.service

import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.compose.ui.graphics.toArgb
import androidx.core.app.NotificationCompat
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.R
import com.downloadforge.app.storage.AppSettings
import com.downloadforge.app.ui.MainActivity
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.theme.DfLightColours
import uniffi.download_jni.AndroidJobProgress
import java.util.concurrent.ConcurrentHashMap

/** The running downloads, kept for the whole process (the widget reads it). */
object LiveProgress {
    private val running = setOf("queued", "probing", "downloading", "assembling")
    private val jobs = ConcurrentHashMap<String, AndroidJobProgress>()

    fun update(p: AndroidJobProgress) {
        if (p.status in running) jobs[p.jobId] = p else jobs.remove(p.jobId)
    }

    fun remove(jobId: String) { jobs.remove(jobId) }

    fun snapshot(): Map<String, AndroidJobProgress> = HashMap(jobs)
}

/**
 * Board "MobNotification": "Download complete" (Open | Share) and "Download failed" (Retry),
 * one per job, in their own channel; the sound follows "Play sound when finished".
 */
object FinishedNotifier {

    fun complete(context: Context, jobId: String, path: String) {
        val file = java.io.File(path)
        val folder = DownloadRows.folderName(file.parent ?: "") ?: context.getString(R.string.folder_downloads)
        val open = activity(context, jobId, 0, MainActivity.EXTRA_OPEN_FILE, path)
        val share = activity(context, jobId, 1, MainActivity.EXTRA_SHARE_FILE, path)
        val n = base(context)
            .setContentTitle(context.getString(R.string.notif_complete))
            .setContentText(context.getString(R.string.notif_saved_to, file.name, folder))
            .setContentIntent(open)
            .addAction(0, context.getString(R.string.action_open), open)
            .addAction(0, context.getString(R.string.action_share), share)
            .setSilent(!AppSettings.get(context).soundWhenFinished.value)
            .build()
        post(context, NotificationModel.finishedId(jobId), n)
    }

    fun failed(context: Context, jobId: String, name: String, message: String) {
        val retryIntent = Intent(context, DownloadForegroundService::class.java).apply {
            action = DownloadForegroundService.ACTION_START
            putExtra(DownloadForegroundService.EXTRA_JOB_ID, jobId)
        }
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val retry = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            PendingIntent.getForegroundService(context, NotificationModel.finishedId(jobId), retryIntent, flags)
        } else {
            PendingIntent.getService(context, NotificationModel.finishedId(jobId), retryIntent, flags)
        }
        val openApp = PendingIntent.getActivity(
            context, NotificationModel.finishedId(jobId),
            Intent(context, MainActivity::class.java).putExtra(MainActivity.EXTRA_DETAIL, jobId), flags
        )
        val n = base(context)
            .setColor(DfLightColours.warningText.toArgb())
            .setContentTitle(context.getString(R.string.notif_failed))
            .setContentText(context.getString(R.string.notif_failed_text, name, message))
            .setStyle(NotificationCompat.BigTextStyle().bigText(context.getString(R.string.notif_failed_text, name, message)))
            .setContentIntent(openApp)
            .addAction(0, context.getString(R.string.action_retry), retry)
            .setSilent(true)
            .build()
        post(context, NotificationModel.finishedId(jobId), n)
    }

    /** A job that starts again clears its old "failed" notification. */
    fun clear(context: Context, jobId: String) {
        (context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).cancel(NotificationModel.finishedId(jobId))
    }

    private fun base(context: Context) = NotificationCompat.Builder(context, DownloadForgeApplication.CHANNEL_FINISHED)
        .setSmallIcon(R.drawable.ic_stat_download)
        .setColor(DfLightColours.primary.toArgb())
        .setAutoCancel(true)
        .setPriority(NotificationCompat.PRIORITY_DEFAULT)

    private fun activity(context: Context, jobId: String, slot: Int, extra: String, path: String): PendingIntent {
        val intent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            putExtra(extra, path)
        }
        return PendingIntent.getActivity(
            context, NotificationModel.finishedId(jobId) + slot, intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
    }

    private fun post(context: Context, id: Int, n: android.app.Notification) {
        try {
            (context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(id, n)
        } catch (e: SecurityException) {
            // No notification permission (the user said "Not now"): the list still shows it.
        }
    }
}
