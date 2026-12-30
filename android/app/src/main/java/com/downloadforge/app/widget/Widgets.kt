package com.downloadforge.app.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.SystemClock
import android.view.View
import android.widget.RemoteViews
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.R
import com.downloadforge.app.service.ControlReceiver
import com.downloadforge.app.service.LiveProgress
import com.downloadforge.app.storage.AppSettings
import com.downloadforge.app.ui.MainActivity
import com.downloadforge.app.ui.model.DownloadRows
import java.util.concurrent.Executors

/** Board "MobWidget": speed, active count, the + button and up to three downloads. */
class DownloadsWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = WidgetUpdater.request(context, force = true)
}

/** Board "MobWidget": the Paste link and Pause all tiles. */
class ActionsWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = WidgetUpdater.request(context, force = true)
}

object WidgetUpdater {
    private val worker = Executors.newSingleThreadExecutor()
    @Volatile private var last = 0L
    private const val MIN_INTERVAL_MS = 1000L

    /** At most one refresh a second from progress events; [force] for adds, finishes and errors. */
    fun request(context: Context, force: Boolean = false) {
        val now = SystemClock.elapsedRealtime()
        if (!force && now - last < MIN_INTERVAL_MS) return
        last = now
        val app = context.applicationContext
        worker.execute {
            try {
                update(app)
            } catch (e: Exception) {
                android.util.Log.w("DownloadForge", "widget update: ${e.message}")
            }
        }
    }

    /** The widget follows the app's appearance, System included. */
    fun isDark(context: Context): Boolean {
        val systemDark = (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        return AppSettings.get(context).appearance.value.isDark(systemDark)
    }

    private fun update(context: Context) {
        val manager = AppWidgetManager.getInstance(context)
        val dark = isDark(context)
        val downloadIds = manager.getAppWidgetIds(ComponentName(context, DownloadsWidget::class.java))
        if (downloadIds.isNotEmpty()) {
            val rows = DownloadRows.build(DownloadForgeApplication.instance.engine.listDownloads(), LiveProgress.snapshot())
            manager.updateAppWidget(downloadIds, downloadsViews(context, WidgetModel.build(rows), dark))
        }
        val actionIds = manager.getAppWidgetIds(ComponentName(context, ActionsWidget::class.java))
        if (actionIds.isNotEmpty()) manager.updateAppWidget(actionIds, actionsViews(context, dark))
    }

    private fun openApp(context: Context, code: Int, extra: String?): PendingIntent {
        val intent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            if (extra != null) putExtra(extra, true)
        }
        return PendingIntent.getActivity(context, code, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }

    fun downloadsViews(context: Context, state: WidgetState, dark: Boolean): RemoteViews {
        val v = RemoteViews(context.packageName, if (dark) R.layout.widget_downloads_dark else R.layout.widget_downloads_light)
        v.setTextViewText(R.id.header_sub, context.resources.getQuantityString(R.plurals.widget_header, state.active, state.speedText, state.active))
        v.setOnClickPendingIntent(R.id.widget_root, openApp(context, 10, null))
        v.setOnClickPendingIntent(R.id.widget_add, openApp(context, 11, MainActivity.EXTRA_ADD))
        val ids = listOf(
            Triple(R.id.row1, R.id.row1_name, R.id.row1_pct) to R.id.row1_bar,
            Triple(R.id.row2, R.id.row2_name, R.id.row2_pct) to R.id.row2_bar,
            Triple(R.id.row3, R.id.row3_name, R.id.row3_pct) to R.id.row3_bar,
        )
        for ((i, pair) in ids.withIndex()) {
            val (box, name, pct) = pair.first
            val row = state.rows.getOrNull(i)
            v.setViewVisibility(box, if (row == null) View.GONE else View.VISIBLE)
            if (row != null) {
                v.setTextViewText(name, row.name)
                v.setTextViewText(pct, "${row.percent}%")
                v.setProgressBar(pair.second, 100, row.percent, false)
            }
        }
        v.setViewVisibility(R.id.widget_idle, if (state.rows.isEmpty()) View.VISIBLE else View.GONE)
        return v
    }

    fun actionsViews(context: Context, dark: Boolean): RemoteViews {
        val v = RemoteViews(context.packageName, if (dark) R.layout.widget_actions_dark else R.layout.widget_actions_light)
        v.setOnClickPendingIntent(R.id.action_paste, openApp(context, 12, MainActivity.EXTRA_PASTE))
        v.setOnClickPendingIntent(
            R.id.action_pause,
            PendingIntent.getBroadcast(context, 13, ControlReceiver.pauseAllIntent(context), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        )
        return v
    }
}
