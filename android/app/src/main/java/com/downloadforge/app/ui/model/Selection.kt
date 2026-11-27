package com.downloadforge.app.ui.model

/**
 * Multi-select on the Downloads list: what Start, Pause and Delete would act on for the selected
 * rows. Pure, unit-tested (SelectionTest).
 */
data class SelectionTargets(
    /** Paused or queued downloads, and failed ones (started again = retried). */
    val start: List<DownloadRow>,
    /** Running engine downloads. A yt-dlp run or a pending playlist entry cannot pause: not here. */
    val pause: List<DownloadRow>,
    /** Everything selected. */
    val delete: List<DownloadRow>,
)

object Selection {
    /** The selected rows that still exist, in list order (deleted rows drop out by themselves). */
    fun rows(rows: List<DownloadRow>, selected: Set<String>): List<DownloadRow> = rows.filter { it.id in selected }

    fun targets(rows: List<DownloadRow>, selected: Set<String>): SelectionTargets {
        val picked = rows(rows, selected)
        return SelectionTargets(
            start = picked.filter { it.action == RowAction.START || it.action == RowAction.RETRY },
            pause = picked.filter { it.action == RowAction.PAUSE },
            delete = picked,
        )
    }

    fun toggle(selected: Set<String>, id: String): Set<String> = if (id in selected) selected - id else selected + id

    /** "Select all" picks every shown row; when they are all picked already it clears them. */
    fun toggleAll(selected: Set<String>, shown: List<DownloadRow>): Set<String> {
        val ids = shown.map { it.id }.toSet()
        return if (ids.isNotEmpty() && selected.containsAll(ids)) selected - ids else selected + ids
    }
}
