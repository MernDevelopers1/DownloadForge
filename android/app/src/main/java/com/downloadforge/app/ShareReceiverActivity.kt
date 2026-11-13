package com.downloadforge.app

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.Toast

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

    /** The app looks the link up and shows its quality popup; nothing is chosen here. */
    private fun handleSharedUrl(url: String) {
        startActivity(Intent(this, com.downloadforge.app.ui.MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            putExtra(com.downloadforge.app.ui.MainActivity.EXTRA_SHARED_URL, url)
        })
        finish()
    }
}
