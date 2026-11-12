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
                if (MediaExtractor.isSupportedVideoUrl(url) || !com.downloadforge.app.extractor.RoutingRules.isDirectFile(url)) {
                    runOnUiThread {
                        Toast.makeText(applicationContext, "Looking for the video…", Toast.LENGTH_SHORT).show()
                    }
                }
                when (val outcome = com.downloadforge.app.extractor.DownloadRouter.route(
                    this, url, null, destDir, defaultConns, isPublicOnly = true
                )) {
                    is com.downloadforge.app.extractor.DownloadRouter.Outcome.EngineJob -> {
                        DownloadForegroundService.start(this, outcome.jobId)
                        "DownloadForge: ${outcome.message}"
                    }
                    else -> outcome.message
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
