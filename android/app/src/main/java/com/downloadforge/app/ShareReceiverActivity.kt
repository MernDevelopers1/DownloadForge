package com.downloadforge.app

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import com.downloadforge.app.service.DownloadForegroundService
import uniffi.download_jni.DownloadForgeException

class ShareReceiverActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT)
            val url = extractUrl(sharedText)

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
        val downloads = try {
            engine.listDownloads()
        } catch (e: Exception) {
            emptyList()
        }

        // Deduplication check
        val existing = downloads.find { it.url == url }
        if (existing != null) {
            Toast.makeText(this, "Download already exists: ${existing.filename}", Toast.LENGTH_SHORT).show()
            if (existing.status != "complete" && existing.status != "downloading") {
                DownloadForegroundService.start(this, existing.id)
            }
            openMainActivity()
            finish()
            return
        }

        val destDir = filesDir.resolve("downloads").apply { mkdirs() }.absolutePath

        try {
            // Strictly enforce public-only destination policy (Contract A5.15)
            val jobId = engine.addDownload(
                url = url,
                filename = null,
                directory = destDir,
                connections = 8u,
                isPublicOnly = true
            )

            DownloadForegroundService.start(this, jobId)
            Toast.makeText(this, "DownloadForge: Download started", Toast.LENGTH_SHORT).show()
            openMainActivity()
        } catch (e: DownloadForgeException.PolicyBlocked) {
            Toast.makeText(
                this,
                "Blocked: Shared URLs must be public destinations (loopback/private IPs prohibited)",
                Toast.LENGTH_LONG
            ).show()
        } catch (e: Exception) {
            Toast.makeText(this, "Failed to add shared download: ${e.message}", Toast.LENGTH_LONG).show()
        } finally {
            finish()
        }
    }

    private fun extractUrl(text: String?): String? {
        if (text.isNullOrBlank()) return null
        val trimmed = text.trim()
        val urlRegex = "(https?://[^\\s]+)".toRegex()
        val match = urlRegex.find(trimmed)
        return match?.value ?: if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) trimmed else null
    }

    private fun openMainActivity() {
        val mainIntent = Intent(this, com.downloadforge.app.ui.MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        startActivity(mainIntent)
    }
}
