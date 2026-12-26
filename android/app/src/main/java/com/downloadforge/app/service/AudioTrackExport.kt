package com.downloadforge.app.service

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMuxer
import android.util.LruCache
import com.downloadforge.app.extractor.QualityOptions
import com.downloadforge.app.extractor.TikTokMedia
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import uniffi.download_jni.AndroidDownloadEngine
import java.io.File
import java.nio.ByteBuffer
import java.nio.file.FileAlreadyExistsException
import java.nio.file.Files

/** Export the original AAC packets when a public player supplies only combined MP4s. */
internal object AudioTrackExport {
    // Keep expiring playback URLs and headers out of WorkManager's persistent inputs.
    private val pending = LruCache<String, QualityOptions.Format>(16)

    fun remember(id: String, source: QualityOptions.Format) {
        pending.put(id, source)
    }

    suspend fun resolve(context: Context, id: String, url: String): QualityOptions.Format {
        pending.remove(id)?.let { return it }
        // After process recreation, resolve the original page again.
        val probe = if (TikTokMedia.isTikTokUrl(url)) TikTokMedia.probeWithWebView(context, url) else null
        return (probe ?: com.downloadforge.app.extractor.MediaExtractor.probe(url, context))
            ?.options?.firstNotNullOfOrNull { it.audioSource } ?: error("No MP4 with sound available")
    }

    suspend fun save(
        context: Context, source: QualityOptions.Format, directory: File, title: String,
        limitKbps: Long = 0, progress: (Int, Long) -> Unit = { _, _ -> },
    ): File {
        val scratch = Files.createTempDirectory(context.cacheDir.toPath(), "clip-").toFile()
        try {
            val clip = download(scratch, source, limitKbps, progress)
            val output = File.createTempFile(".audio-", ".part", directory)
            try {
                copyAac(clip, output)
                currentCoroutineContext().ensureActive()
                val base = title.removeSuffix(".m4a").replace(Regex("""[\\/:*?"<>|\p{Cntrl}]"""), "_")
                    .take(54).trim(' ', '.').ifBlank { "Audio" }
                for (n in 0..999) {
                    val name = if (n == 0) "$base.m4a" else "$base ($n).m4a"
                    try {
                        return Files.move(output.toPath(), File(directory, name).toPath()).toFile()
                    } catch (_: FileAlreadyExistsException) {
                        // Preserve earlier downloads of the same post.
                    }
                }
                error("No free audio filename")
            } finally {
                output.delete()
            }
        } finally {
            scratch.deleteRecursively()
        }
    }

    private suspend fun download(
        scratch: File, source: QualityOptions.Format, limitKbps: Long, progress: (Int, Long) -> Unit,
    ): File {
        val engine = AndroidDownloadEngine(scratch.absolutePath)
        try {
            if (limitKbps > 0) engine.setGlobalSpeedLimit(limitKbps.toULong())
            val id = engine.addDownloadWithHeaders(source.url, "clip.mp4", scratch.absolutePath, 2u, true, source.headersJson)
            engine.startDownload(id)
            try {
                while (true) {
                    delay(500)
                    val state = requireNotNull(engine.getJobProgress(id))
                    when (state.status) {
                        "complete" -> return File(requireNotNull(state.finalPath))
                        "error", "cancelled", "paused" -> error("Clip download interrupted")
                    }
                    val total = state.totalBytes.toLong()
                    if (total > 0) progress((state.downloadedBytes.toDouble() * 100 / total).toInt().coerceIn(0, 99), total)
                }
            } catch (e: Exception) {
                runCatching { engine.pauseDownload(id) }
                throw e
            }
        } finally {
            engine.close()
        }
    }

    internal suspend fun copyAac(clip: File, output: File) {
        val input = MediaExtractor()
        try {
            input.setDataSource(clip.absolutePath)
            val index = (0 until input.trackCount).first {
                input.getTrackFormat(it).getString(MediaFormat.KEY_MIME) == MediaFormat.MIMETYPE_AUDIO_AAC
            }
            input.selectTrack(index)
            val muxer = MediaMuxer(output.absolutePath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
            try {
                val track = muxer.addTrack(input.getTrackFormat(index))
                muxer.start()
                val buffer = ByteBuffer.allocateDirect(256 * 1024)
                val info = MediaCodec.BufferInfo()
                // AAC encoder delay can put the first packet before time zero.
                // Track presence distinguishes a negative timestamp from EOF.
                check(input.sampleTrackIndex == index)
                val start = input.sampleTime
                do {
                    currentCoroutineContext().ensureActive()
                    buffer.clear()
                    val size = input.readSampleData(buffer, 0)
                    check(size > 0)
                    info.set(0, size, input.sampleTime - start, MediaCodec.BUFFER_FLAG_KEY_FRAME)
                    muxer.writeSampleData(track, buffer, info)
                } while (input.advance())
                muxer.stop()
            } finally {
                muxer.release()
            }
        } finally {
            input.release()
        }
    }
}
