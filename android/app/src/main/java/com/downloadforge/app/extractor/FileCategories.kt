package com.downloadforge.app.extractor

/**
 * IDM-style folders (user request 2026-11-15), the same mapping as the desktop's
 * `Categories.cpp`: Video, Music, Documents, Compressed, Programs, and General for the rest.
 */
object FileCategories {
    private val byExtension: Map<String, String> = buildMap {
        fun add(folder: String, vararg exts: String) = exts.forEach { put(it, folder) }
        add("Compressed", "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "iso", "cab", "arj", "lzh")
        add("Documents", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "txt", "rtf", "epub", "csv")
        add("Music", "mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff")
        add("Programs", "exe", "msi", "deb", "rpm", "appimage", "apk", "dmg", "pkg", "run", "bin", "sh", "flatpakref")
        add("Video", "mp4", "mkv", "webm", "avi", "mov", "m4v", "flv", "wmv", "mpg", "mpeg", "ts", "m3u8", "3gp", "ogv")
    }

    /** The folder name for [name] ("Video", ..., "General"). */
    fun folderFor(name: String): String {
        val ext = name.substringAfterLast('/').substringBefore('?').substringBefore('#')
            .substringAfterLast('.', "").lowercase()
        return byExtension[ext] ?: "General"
    }

    /** Settings > "Sort into category folders" (Phase 13); the app points it at the setting. */
    @Volatile
    var enabled: () -> Boolean = { true }

    /** [base]/[folder] while sorting is on, else [base]. */
    fun typeDir(base: String, folder: String): String = if (enabled()) java.io.File(base, folder).path else base

    /** [base]/<type folder> for a file called [filename], or for [url]'s last path segment. */
    fun dirFor(base: String, filename: String?, url: String?): String {
        if (!enabled()) return base
        val name = filename?.ifBlank { null }
            ?: url?.substringBefore('?')?.substringBefore('#')?.substringAfterLast('/')
            ?: ""
        return java.io.File(base, folderFor(name)).path
    }
}
