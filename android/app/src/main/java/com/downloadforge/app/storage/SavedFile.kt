package com.downloadforge.app.storage

import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.attribute.BasicFileAttributes

/** A display name is never an identifier. Reject changed paths, links and files replaced since completion. */
internal object SavedFile {
    fun identity(file: File): String? = runCatching {
        val attrs = Files.readAttributes(file.toPath(), BasicFileAttributes::class.java, LinkOption.NOFOLLOW_LINKS)
        if (!attrs.isRegularFile) return null
        // Some providers (including Windows JVMs) expose no stable file key.
        // Bound fallback work on the completion callback. Larger unknown files stay protected.
        val key = attrs.fileKey()?.toString() ?: run {
            if (attrs.size() > 1024 * 1024) return null
            val digest = java.security.MessageDigest.getInstance("SHA-256")
            file.inputStream().use { stream ->
                val buffer = ByteArray(8192)
                var left = attrs.size()
                while (left > 0) {
                    val read = stream.read(buffer, 0, minOf(buffer.size.toLong(), left).toInt())
                    if (read <= 0) return null
                    digest.update(buffer, 0, read)
                    left -= read
                }
                if (stream.read() != -1) return null
            }
            java.util.Base64.getEncoder().encodeToString(digest.digest())
        }
        listOf(file.canonicalPath, key, attrs.creationTime(), attrs.lastModifiedTime(), attrs.size())
            .joinToString("|")
    }.getOrNull()

    fun matches(file: File, recorded: String?): Boolean =
        recorded != null && identity(file) == recorded

    fun samePath(first: String?, second: String): Boolean =
        !first.isNullOrBlank() && File(first).absolutePath == File(second).absolutePath
}
