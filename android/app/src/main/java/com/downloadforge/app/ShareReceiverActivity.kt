package com.downloadforge.app

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import com.downloadforge.app.extractor.MediaExtractor
import com.downloadforge.app.service.DownloadForegroundService
import com.downloadforge.app.storage.DownloadStorageManager
import uniffi.download_jni.DownloadForgeException

class ShareReceiverActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handleIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIntent(intent)
    }

    private fun handleIntent(intent: Intent?) {
        if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT)
            val url = extractSharedUrl(sharedText)

            if (url == null) {
                Toast.makeText(this, "No valid URL found in shared content", Toast.LENGTH_SHORT).show()
                finish()
                return
            }

            handleSharedUrl(url)
        } else {
            finish()
        }
    }

    private fun handleSharedUrl(url: String) {
        val engine = DownloadForgeApplication.instance.engine
        val destDir = DownloadStorageManager.getDownloadDirectory(this).absolutePath
        val defaultConns = DownloadStorageManager.getDefaultConnections(this).toUInt()

        Thread {
            val message: String = try {
                if (MediaExtractor.isSupportedVideoUrl(url)) {
                    // Extract media URL using bundled yt-dlp (ADR-0004 parity)
                    runOnUiThread {
                        Toast.makeText(applicationContext, "Extracting video stream…", Toast.LENGTH_SHORT).show()
                    }
                    val extracted = MediaExtractor.extractMedia(url, applicationContext)
                    if (extracted == null) {
                        MediaExtractor.friendlyError()
                    } else {
                        val existing = engine.listDownloads().find { it.url == extracted.streamUrl }
                        if (existing != null) {
                            if (existing.isPublicOnly && existing.status != "complete" && existing.status != "downloading") {
                                DownloadForegroundService.start(this, existing.id)
                            }
                            "Download already exists: ${existing.filename}"
                        } else {
                            val jobId = engine.addDownloadWithHeaders(
                                url = extracted.streamUrl,
                                filename = extracted.title,
                                directory = destDir,
                                connections = defaultConns,
                                isPublicOnly = true,
                                headersJson = extracted.headersJson
                            )
                            DownloadForegroundService.start(this, jobId)
                            "DownloadForge: Downloading video: ${extracted.title}"
                        }
                    }
                } else {
                    val existing = engine.listDownloads().find { it.url == url }
                    if (existing != null) {
                        if (existing.isPublicOnly && existing.status != "complete" && existing.status != "downloading") {
                            DownloadForegroundService.start(this, existing.id)
                        }
                        "Download already exists: ${existing.filename}"
                    } else {
                        val jobId = engine.addDownload(
                            url = url,
                            filename = null,
                            directory = destDir,
                            connections = defaultConns,
                            isPublicOnly = true
                        )
                        DownloadForegroundService.start(this, jobId)
                        "DownloadForge: Download started"
                    }
                }
            } catch (e: DownloadForgeException.PolicyBlocked) {
                "Blocked: shared links must point to public addresses (no loopback or private networks)"
            } catch (e: Exception) {
                "Failed to add shared download: ${e.message}"
            }

            runOnUiThread {
                android.util.Log.i("ShareReceiver", "Shared URL result: $message")
                Toast.makeText(applicationContext, message, Toast.LENGTH_LONG).show()
                openMainActivity()
                finish()
            }
        }.start()
    }

    private fun openMainActivity() {
        val mainIntent = Intent(this, com.downloadforge.app.ui.MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        startActivity(mainIntent)
    }
}
