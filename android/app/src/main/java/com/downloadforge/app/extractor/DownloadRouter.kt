package com.downloadforge.app.extractor

import android.content.Context
import com.downloadforge.app.DownloadForgeApplication
import com.downloadforge.app.service.YtDlpDownloadWorker

/**
 * One path for every link the user gives the app (share sheet or "Add"):
 *  1. a link that names a file → DownloadForge engine;
 *  2. otherwise yt-dlp lists the formats (1000+ sites) and the user picks a quality
 *     ([Outcome.Choose], then [download]): a single-file quality → engine, with yt-dlp's headers
 *     and cookies; a quality that only exists as separate video + audio → yt-dlp + ffmpeg merge;
 *  3. the site refuses the engine (403/401/429) → yt-dlp downloads the same quality itself;
 *  4. yt-dlp does not know the site → plain engine download of the link (generic file);
 *  5. the site needs a login → tell the user to sign in (Settings → Sign in to sites);
 *  6. an Instagram post with no video (photos, photo + music, carousels) → its items are read from
 *     Instagram with the sign-in cookies and each one goes to the engine.
 *  7. TikTok refuses yt-dlp with 403/429 → in-app WebView fallback extracts the chosen quality.
 */
object DownloadRouter {
    private const val NETWORK_FAILED =
        "Could not reach the site (no connection or it timed out). Check the connection and try again."

    sealed class Outcome(val message: String) {
        class EngineJob(val jobIds: List<String>, name: String) : Outcome("Downloading: $name") {
            constructor(jobId: String, name: String) : this(listOf(jobId), name)
            val jobId: String get() = jobIds.first()
        }
        class YtDlp(url: String) : Outcome("Downloading with yt-dlp (see the notification)")
        class Failed(message: String) : Outcome(message)
        /** The app never picks a quality itself: the caller shows [probe]'s options, then calls [download]. */
        class Choose(val probe: Probe) : Outcome("Choose a quality")
        class ChoosePlaylist(val playlist: PlaylistOptions.Playlist) : Outcome("Choose playlist options")
        class DuplicatePrompt(
            val title: String,
            val existingFiles: List<String>,
            val onOverwrite: () -> Unit,
            val onRename: () -> Unit
        ) : Outcome("File already exists")
    }

    suspend fun route(
        context: Context,
        url: String,
        filename: String?,
        directory: String,
        connections: UInt,
        isPublicOnly: Boolean,
    ): Outcome {
        val engine = DownloadForgeApplication.instance.engine
        if (RoutingRules.isDirectFile(url)) {
            val id = engine.addDownloadWithHeaders(url, filename, FileCategories.dirFor(directory, filename, url), connections, isPublicOnly, null)
            return Outcome.EngineJob(id, filename ?: url.substringAfterLast('/').substringBefore('?'))
        }
        if (isPublicOnly && RoutingRules.isPrivateHost(url)) {
            // The engine refuses it with PolicyBlocked; yt-dlp must never see it.
            val id = engine.addDownloadWithHeaders(url, filename, FileCategories.dirFor(directory, filename, url), connections, true, null)
            return Outcome.EngineJob(id, filename ?: url)
        }
        // Instagram: the app's own request first (www.instagram.com covers videos, photos and
        // carousels). yt-dlp's signed-in requests go to i.instagram.com, which some networks do not
        // resolve (the user's phone, 2026-11-13); it stays the fallback.
        if (InstagramMedia.shortcode(url) != null) {
            instagramItems(url, directory, connections, isPublicOnly)?.let { return it }
        }
        if (PlaylistOptions.isPlaylistUrl(url)) {
            val pl = MediaExtractor.probePlaylist(url)
            if (pl != null) {
                return Outcome.ChoosePlaylist(pl)
            }
            // The site did not answer the listing: a second (format) lookup would wait as long again.
            if (RoutingRules.isNetworkError(MediaExtractor.lastError)) {
                return Outcome.Failed(NETWORK_FAILED)
            }
        }
        val probe = MediaExtractor.probe(url, context)
        if (probe == null) {
            val err = MediaExtractor.lastError
            if (RoutingRules.isNetworkError(err)) {
                return Outcome.Failed(NETWORK_FAILED)
            }
            // P12F-5 (F-5): TikTok in-app WebView fallback on 403/429
            if (TikTokMedia.isTikTokUrl(url)) {
                val fallbackProbe = TikTokMedia.probeWithWebView(context, url)
                if (fallbackProbe != null) {
                    return Outcome.Choose(fallbackProbe)
                }
            }
            return when {
                RoutingRules.needsLogin(err) -> Outcome.Failed(MediaExtractor.friendlyErrorFor(err))
                RoutingRules.unsupportedSite(err) && !MediaExtractor.isSupportedVideoUrl(url) -> {
                    val id = engine.addDownloadWithHeaders(url, filename, FileCategories.dirFor(directory, filename, url), connections, isPublicOnly, null)
                    Outcome.EngineJob(id, filename ?: url)
                }
                // No list of qualities, no download: the app never picks one itself
                else -> Outcome.Failed(MediaExtractor.friendlyErrorFor(err))
            }
        }
        return Outcome.Choose(probe)
    }

    /** Downloads the quality the user picked from [Outcome.Choose]. */
    fun download(
        context: Context,
        probe: Probe,
        option: QualityOptions.Option,
        filename: String?,
        directory: String,
        connections: UInt,
        isPublicOnly: Boolean,
        // False for a playlist entry: [directory] is already its Video/<playlist> folder.
        sortByType: Boolean = true,
    ): Outcome {
        val direct = option.direct
        // IDM-style folders: a single video goes to Video (Music for audio only).
        val mediaDir = if (sortByType) FileCategories.typeDir(directory, if (option.audioOnly) "Music" else "Video") else directory
        if (direct == null) {
            // A playlist entry passes its numbered name and the playlist's folder.
            YtDlpDownloadWorker.enqueue(
                context, probe.url, height = option.mergeHeight, label = option.label,
                directory = mediaDir, name = filename, title = filename ?: probe.title
            )
            return Outcome.YtDlp(probe.url)
        }
        val name = filename?.let { QualityOptions.withExtension(it, option) } ?: QualityOptions.fileName(probe.title, option)
        return try {
            val id = DownloadForgeApplication.instance.engine.addDownloadWithHeaders(
                direct.url, name, mediaDir, connections, isPublicOnly, direct.headersJson
            )
            Outcome.EngineJob(id, name)
        } catch (e: Exception) {
            if (!RoutingRules.engineRefused(e.message)) throw e
            // The CDN is bound to yt-dlp's session (TikTok): yt-dlp downloads the same format.
            val format = QualityOptions.fallbackFormat(option) ?: throw e
            YtDlpDownloadWorker.enqueue(context, probe.url, height = direct.height, format = format,
                label = if (option.audioOnly) null else option.label, directory = mediaDir,
                name = if (sortByType) null else filename, title = filename ?: probe.title)
            Outcome.YtDlp(probe.url)
        }
    }

    /** Null when Instagram gave nothing usable; the caller then falls through to yt-dlp. */
    private fun instagramItems(url: String, directory: String, connections: UInt, isPublicOnly: Boolean): Outcome? {
        val post = try {
            InstagramMedia.fetchPost(url, MediaExtractor.cookiesFile)
        } catch (e: Exception) {
            // Do not short-circuit on 302/401/403 from /api/v1/media/<id>/info/:
            // Instagram frequently refuses that endpoint for public reels or stale WebView cookies
            // even when yt-dlp's GraphQL/embed extractor succeeds. Fall through to MediaExtractor.
            android.util.Log.w("DFExtract", "Instagram media info failed, falling back to yt-dlp: ${e.message}")
            return null
        } ?: return null
        // One video: the user picks its size. Photos and carousels: every item, largest size.
        InstagramMedia.videoFormats(post)?.let { formats ->
            val options = QualityOptions.build(formats)
            if (options.isNotEmpty()) return Outcome.Choose(Probe(url, InstagramMedia.title(post), options))
        }
        val items = InstagramMedia.items(post)
        if (items.isEmpty()) return null

        // P12F-5 (F-7): Do not create duplicate (1) files without asking the user
        val existing = items.filter { java.io.File(FileCategories.dirFor(directory, it.filename, null), it.filename).exists() }
        if (existing.isNotEmpty()) {
            return Outcome.DuplicatePrompt(
                title = "File Already Exists",
                existingFiles = existing.map { it.filename },
                onOverwrite = {
                    val engine = DownloadForgeApplication.instance.engine
                    val headers = InstagramMedia.downloadHeadersJson()
                    for (item in items) {
                        val f = java.io.File(FileCategories.dirFor(directory, item.filename, null), item.filename)
                        if (f.exists()) f.delete()
                    }
                    items.forEach { engine.addDownloadWithHeaders(it.url, it.filename, FileCategories.dirFor(directory, it.filename, null), connections, isPublicOnly, headers) }
                },
                onRename = {
                    val engine = DownloadForgeApplication.instance.engine
                    val headers = InstagramMedia.downloadHeadersJson()
                    items.forEach { engine.addDownloadWithHeaders(it.url, it.filename, FileCategories.dirFor(directory, it.filename, null), connections, isPublicOnly, headers) }
                }
            )
        }

        val engine = DownloadForgeApplication.instance.engine
        val headers = InstagramMedia.downloadHeadersJson()
        val ids = items.map { engine.addDownloadWithHeaders(it.url, it.filename, FileCategories.dirFor(directory, it.filename, null), connections, isPublicOnly, headers) }
        val name = if (items.size == 1) items[0].filename else "${items.size} items from this post"
        return Outcome.EngineJob(ids, name)
    }
}
