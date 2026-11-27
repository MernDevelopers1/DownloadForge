package com.downloadforge.app.extractor

/**
 * A playlist batch the user confirmed (P12F-1): what to download, where, in which quality rule.
 * It is written to a file and run by [com.downloadforge.app.service.PlaylistBatchWorker], which
 * saves a cursor after each entry, so the batch survives process death without handing any entry
 * over twice. Plain Kotlin (no org.json) so the JVM tests can run it.
 */
data class PlaylistBatch(
    val title: String,
    val directory: String,
    val rule: String,
    val connections: Int,
    val publicOnly: Boolean,
    val startNow: Boolean,
    val items: List<Item>,
) {
    /** One entry: its page URL, the file name without extension, and why it is skipped (if so). */
    data class Item(val url: String, val name: String, val skipReason: String?)

    data class Summary(val downloaded: Int, val skipped: Int)

    fun encode(): String = buildString {
        append(MAGIC).append('\n')
        append(listOf(title, directory, rule, connections.toString(), publicOnly.toString(), startNow.toString())
            .joinToString("\t") { clean(it) }).append('\n')
        for (item in items) {
            append(clean(item.url)).append('\t').append(clean(item.name)).append('\t')
                .append(clean(item.skipReason.orEmpty())).append('\n')
        }
    }

    companion object {
        private const val MAGIC = "DFPLAYLIST1"

        private fun clean(s: String) = s.replace('\t', ' ').replace('\n', ' ').replace('\r', ' ')

        fun decode(text: String): PlaylistBatch {
            val lines = text.split('\n')
            require(lines.firstOrNull() == MAGIC) { "not a playlist batch" }
            val h = lines[1].split('\t')
            require(h.size == 6) { "bad playlist batch header" }
            val items = lines.drop(2).filter { it.isNotEmpty() }.map {
                val p = it.split('\t')
                require(p.size == 3) { "bad playlist batch entry" }
                Item(p[0], p[1], p[2].ifEmpty { null })
            }
            return PlaylistBatch(h[0], h[1], h[2], h[3].toInt(), h[4].toBoolean(), h[5].toBoolean(), items)
        }

        /**
         * Runs entries from [from] (0-based) on. [process] hands one entry over and returns false
         * when it was skipped (no matching quality, lookup failed); [save] stores the index of the
         * next entry and the counts so far after each one, before the next starts. [done] is what a
         * run before a restart counted, so the summary covers the whole batch. An entry the user
         * [cancelled] from the list (by its 0-based index) is skipped without being handed over.
         */
        fun run(
            batch: PlaylistBatch, from: Int, done: Summary = Summary(0, 0),
            process: (Item) -> Boolean, save: (Int, Summary) -> Unit,
            cancelled: (Int) -> Boolean = { false },
        ): Summary {
            var downloaded = done.downloaded
            var skipped = done.skipped
            for (i in from until batch.items.size) {
                val item = batch.items[i]
                if (item.skipReason != null || cancelled(i)) skipped++
                else if (process(item)) downloaded++
                else skipped++
                save(i + 1, Summary(downloaded, skipped))
            }
            return Summary(downloaded, skipped)
        }
    }
}
