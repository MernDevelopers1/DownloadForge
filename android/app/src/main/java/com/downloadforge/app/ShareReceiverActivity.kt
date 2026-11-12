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
        handleIntent(intent)
    }

    // A share that reaches a still-open instance must not be dropped (Phase 10 review).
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
        val destDir = filesDir.resolve("downloads").apply { mkdirs() }.absolutePath
        // The public-only check resolves the host name: never on the main thread.
        Thread {
            val message: String = try {
                val existing = engine.listDownloads().find { it.url == url }
                if (existing != null) {
                    // Another app may only restart jobs that were public-only themselves: a match on
                    // a private URL must not bypass Contract A5.15 (Phase 10 review).
                    if (existing.isPublicOnly && existing.status != "complete" && existing.status != "downloading") {
                        DownloadForegroundService.start(this, existing.id)
                    }
                    "Download already exists: ${existing.filename}"
                } else {
                    // Shared URLs come from other apps: public destinations only (Contract A5.15).
                    val jobId = engine.addDownload(
                        url = url,
                        filename = null,
                        directory = destDir,
                        connections = 8u,
                        isPublicOnly = true
                    )
                    DownloadForegroundService.start(this, jobId)
                    "DownloadForge: Download started"
                }
            } catch (e: DownloadForgeException.PolicyBlocked) {
                "Blocked: shared links must point to public addresses (no loopback or private networks)"
            } catch (e: Exception) {
                "Failed to add shared download: ${e.message}"
            }
            runOnUiThread {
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
