package com.downloadforge.app

import android.annotation.SuppressLint
import android.app.Activity
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.Toast
import com.downloadforge.app.extractor.MediaExtractor
import com.downloadforge.app.extractor.RoutingRules
import java.io.File

/**
 * Sign in to video sites inside the app (like YTDLnis/Seal). The session cookies are written to a
 * private cookies.txt that only yt-dlp reads, so login-only posts (Instagram) and bot checks
 * (YouTube "sign in to confirm") download. Nothing leaves the phone.
 */
class CookieLoginActivity : Activity() {
    private lateinit var web: WebView

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        CookieManager.getInstance().setAcceptCookie(true)
        web = WebView(this).apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            webViewClient = WebViewClient()
            CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
        }
        val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for ((label, url) in SITES) {
            bar.addView(Button(this).apply { text = label; setOnClickListener { web.loadUrl(url) } })
        }
        bar.addView(Button(this).apply { text = "Save & close"; setOnClickListener { saveAndFinish() } })
        bar.addView(Button(this).apply { text = "Sign out all"; setOnClickListener { clearAll() } })
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(HorizontalScrollView(this@CookieLoginActivity).apply { addView(bar) })
            addView(web, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        }
        setContentView(root)
        web.loadUrl(intent.getStringExtra(EXTRA_URL) ?: SITES.first().second)
    }

    private fun saveAndFinish() {
        val n = save(this)
        Toast.makeText(this, if (n > 0) "Signed-in sessions saved for downloads" else "No signed-in session found", Toast.LENGTH_LONG).show()
        finish()
    }

    private fun clearAll() {
        CookieManager.getInstance().removeAllCookies(null)
        CookieManager.getInstance().flush()
        cookiesFile(this).delete()
        Toast.makeText(this, "Signed out of all sites", Toast.LENGTH_SHORT).show()
    }

    override fun onBackPressed() {
        if (web.canGoBack()) web.goBack() else saveAndFinish()
    }

    companion object {
        const val EXTRA_URL = "url"
        private val SITES = listOf(
            "Instagram" to "https://www.instagram.com/accounts/login/",
            "TikTok" to "https://www.tiktok.com/login",
            "Facebook" to "https://m.facebook.com/login/",
            "YouTube" to "https://accounts.google.com/ServiceLogin?service=youtube&continue=https://www.youtube.com/",
            "X" to "https://x.com/i/flow/login",
        )
        private val DOMAINS = listOf("instagram.com", "tiktok.com", "facebook.com", "youtube.com", "google.com", "x.com", "twitter.com")

        fun cookiesFile(context: android.content.Context) = File(context.filesDir, "cookies.txt")

        /** Writes cookies.txt from the WebView's cookie jar; returns how many sites had a session. */
        fun save(context: android.content.Context): Int {
            val cm = CookieManager.getInstance()
            cm.flush()
            val byDomain = DOMAINS.associateWith { cm.getCookie("https://www.$it") }
            val text = RoutingRules.netscapeCookies(byDomain, System.currentTimeMillis() / 1000 + 180L * 24 * 3600)
            val file = cookiesFile(context)
            file.writeText(text)
            file.setReadable(false, false); file.setReadable(true, true)
            MediaExtractor.cookiesFile = file
            return byDomain.values.count { !it.isNullOrBlank() }
        }
    }
}
