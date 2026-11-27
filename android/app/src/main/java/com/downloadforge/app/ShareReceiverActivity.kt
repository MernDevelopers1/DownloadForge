package com.downloadforge.app

import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import com.downloadforge.app.storage.AppSettings
import com.downloadforge.app.ui.screens.ShareSheet
import com.downloadforge.app.ui.theme.DownloadForgeTheme
import com.downloadforge.app.ui.theme.LocalDfColours

/**
 * "Share > DownloadForge" from a browser: board "MobShare", a sheet over the sharing app. Start
 * download hands the link to the app, which looks it up and shows its quality choices.
 */
class ShareReceiverActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val url = if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            extractSharedUrl(intent.getStringExtra(Intent.EXTRA_TEXT))
        } else null
        if (url == null) {
            if (intent?.action == Intent.ACTION_SEND) {
                Toast.makeText(this, getString(R.string.no_link_found), Toast.LENGTH_SHORT).show()
            }
            finish()
            return
        }
        val source = sourceAppLabel()
        val settings = AppSettings.get(this)
        setContent {
            val appearance by settings.appearance.collectAsState()
            DownloadForgeTheme(appearance) {
                val scrim = LocalDfColours.current.backgroundDeep.copy(alpha = 0.6f)
                Box(
                    Modifier.fillMaxSize().background(scrim)
                        .clickable(remember { MutableInteractionSource() }, indication = null) { finish() },
                    contentAlignment = Alignment.BottomCenter
                ) {
                    ShareSheet(
                        url = url, source = source,
                        onCancel = { finish() },
                        onStart = { handOver(url) },
                        modifier = Modifier.clickable(remember { MutableInteractionSource() }, indication = null) {}
                    )
                }
            }
        }
    }

    /** The app looks the link up and shows its quality popup; nothing is chosen here. */
    private fun handOver(url: String) {
        startActivity(Intent(this, com.downloadforge.app.ui.MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            putExtra(com.downloadforge.app.ui.MainActivity.EXTRA_SHARED_URL, url)
        })
        finish()
    }

    /** "SHARED FROM CHROME": the sending app's name when Android tells us (the referrer). */
    private fun sourceAppLabel(): String? = try {
        val pkg = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP_MR1) referrer?.host else null
        pkg?.takeIf { it != packageName }?.let { packageManager.getApplicationLabel(packageManager.getApplicationInfo(it, 0)).toString() }
    } catch (e: Exception) {
        null
    }
}
