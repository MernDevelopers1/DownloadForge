package com.downloadforge.app.widget

import com.downloadforge.app.ui.model.DownloadRow
import com.downloadforge.app.ui.model.DownloadRows
import com.downloadforge.app.ui.model.RowKind

/** What the home-screen widget shows (board "MobWidget"). */
data class WidgetState(val speedText: String, val active: Int, val rows: List<WidgetRow>)

data class WidgetRow(val id: String, val name: String, val percent: Int)

object WidgetModel {
    const val MAX_ROWS = 3

    fun build(rows: List<DownloadRow>): WidgetState {
        val totals = DownloadRows.totals(rows)
        val shown = rows.filter { it.kind == RowKind.RUNNING } +
            rows.filter { it.kind == RowKind.QUEUED || it.kind == RowKind.PAUSED }
        return WidgetState(
            speedText = com.downloadforge.app.ui.model.Units.speed(totals.speedBytes),
            active = totals.active,
            rows = shown.take(MAX_ROWS).map { WidgetRow(it.id, it.name, it.percent) },
        )
    }
}
