package com.downloadforge.app

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import com.downloadforge.app.extractor.MediaExtractor
import com.downloadforge.app.extractor.RoutingRules
import com.downloadforge.app.storage.AppSettings
import com.downloadforge.app.ui.model.SignInSite
import com.downloadforge.app.ui.screens.AccountsActions
import com.downloadforge.app.ui.screens.AccountsScreen
import com.downloadforge.app.ui.screens.AccountsUi
import com.downloadforge.app.ui.screens.SignInBottomBar
import com.downloadforge.app.ui.screens.SignInBrowserActions
import com.downloadforge.app.ui.screens.SignInBrowserUi
import com.downloadforge.app.ui.screens.SignInTopBar
import com.downloadforge.app.ui.theme.DownloadForgeTheme
import java.io.File

/**
 * Sign in to video sites inside the app (like YTDLnis/Seal). The session cookies are written to a
 * private cookies.txt that only yt-dlp reads, so login-only posts (Instagram) and bot checks
 * (YouTube "sign in to confirm") download. Nothing leaves the phone.
 *
 * Two screens: the Accounts list (each site's session state) and the site's own sign-in page in a
 * WebView between the app's own bars, which notice the session cookie and offer Done.
 */
class CookieLoginActivity : ComponentActivity() {
    private lateinit var web: WebView
    private lateinit var topBar: ComposeView
    private lateinit var bottomBar: ComposeView

    private var site by mutableStateOf<SignInSite?>(null)
    private var signedIn by mutableStateOf(emptySet<SignInSite>())
    private var pageUrl by mutableStateOf("")
    private var loadProgress by mutableIntStateOf(100)

    /** The history of the previous site is dropped once the next one has loaded. */
    private var clearHistoryOnLoad = false

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val cm = CookieManager.getInstance()
        cm.setAcceptCookie(true)
        web = WebView(this).apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            cm.setAcceptThirdPartyCookies(this, true)
            webViewClient = object : WebViewClient() {
                override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                    pageUrl = url.orEmpty()
                }

                override fun onPageFinished(view: WebView, url: String?) {
                    pageUrl = url.orEmpty()
                    if (clearHistoryOnLoad && url != "about:blank") {
                        view.clearHistory()
                        clearHistoryOnLoad = false
                    }
                    refreshSessions()
                }

                override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
                    // Single-page sign-ins (X, Instagram) change the URL without a page load.
                    pageUrl = url.orEmpty()
                    refreshSessions()
                }
            }
            webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView, newProgress: Int) {
                    loadProgress = newProgress
                }
            }
        }
        refreshSessions()

        // The WebView is a plain child of the window between two Compose bars. Hosted inside
        // Compose (AndroidView), Instagram and Facebook drew only their page background on a
        // Galaxy S21 Ultra (2026-11-27); as a normal view they draw like in the old screen.
        topBar = composeView { themed ->
            themed {
                val current = site
                if (current == null) {
                    BackHandler { saveAndFinish() }
                    AccountsScreen(
                        AccountsUi(signedIn),
                        AccountsActions(onBack = ::saveAndFinish, onOpen = { open(it) }, onSignOut = ::signOut, onSignOutAll = ::clearAll),
                        Modifier.safeDrawingPadding()
                    )
                } else {
                    BackHandler { if (web.canGoBack()) web.goBack() else closeBrowser() }
                    SignInTopBar(
                        current,
                        SignInBrowserUi(
                            host = SignInSite.hostOf(pageUrl) ?: SignInSite.hostOf(current.loginUrl).orEmpty(),
                            secure = pageUrl.isEmpty() || pageUrl.startsWith("https://"),
                            progress = loadProgress,
                            signedIn = current in signedIn,
                        ),
                        SignInBrowserActions(onClose = ::closeBrowser, onReload = { web.reload() }, onDone = ::closeBrowser),
                        Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                    )
                }
            }
        }
        bottomBar = composeView { themed ->
            themed {
                val current = site ?: return@themed
                // safeDrawing includes the keyboard: the bar rises with it and the page shrinks.
                SignInBottomBar(
                    current, current in signedIn, ::closeBrowser,
                    Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
                )
            }
        }
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(topBar)
            addView(web)
            addView(bottomBar)
        })
        layoutFor(site != null)
        intent.getStringExtra(EXTRA_URL)?.let { url -> open(SignInSite.forUrl(url) ?: SignInSite.INSTAGRAM, url) }
    }

    /** A ComposeView in the app theme (Dark/Light/System and wallpaper colours from Settings). */
    private fun composeView(content: @Composable (themed: @Composable (@Composable () -> Unit) -> Unit) -> Unit): ComposeView {
        val settings = AppSettings.get(this)
        return ComposeView(this).apply {
            // Every view gets the insets: the bars pad themselves, nothing else needs them.
            consumeWindowInsets = false
            setContent {
                content { inner ->
                    val appearance by settings.appearance.collectAsState()
                    val dynamic by settings.dynamicColour.collectAsState()
                    val dark = appearance.isDark(isSystemInDarkTheme())
                    LaunchedEffect(dark) { applySystemBars(dark) }
                    DownloadForgeTheme(appearance, dynamic) { inner() }
                }
            }
        }
    }

    /** The list fills the window; in the browser the top bar wraps and the page takes the rest. */
    private fun layoutFor(browser: Boolean) {
        topBar.layoutParams = if (browser) LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
        else LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
        web.layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
        web.visibility = if (browser) View.VISIBLE else View.GONE
        bottomBar.layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
        bottomBar.visibility = if (browser) View.VISIBLE else View.GONE
    }

    private fun applySystemBars(dark: Boolean) {
        val transparent = android.graphics.Color.TRANSPARENT
        val style = if (dark) SystemBarStyle.dark(transparent) else SystemBarStyle.light(transparent, transparent)
        enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
    }

    private fun open(target: SignInSite, url: String = target.loginUrl) {
        site = target
        pageUrl = url
        loadProgress = 0
        clearHistoryOnLoad = true
        layoutFor(true)
        web.loadUrl(url)
    }

    /** Back to the list: the new session is saved for yt-dlp right away. */
    private fun closeBrowser() {
        web.stopLoading()
        web.loadUrl("about:blank")
        save(this)
        refreshSessions()
        site = null
        layoutFor(false)
    }

    private fun refreshSessions() {
        val cm = CookieManager.getInstance()
        signedIn = SignInSite.entries.filter { it.isSignedIn(cm.getCookie(it.sessionUrl)) }.toSet()
    }

    private fun saveAndFinish() {
        val n = save(this)
        Toast.makeText(this, getString(if (n > 0) R.string.accounts_saved else R.string.accounts_saved_none), Toast.LENGTH_SHORT).show()
        finish()
    }

    /**
     * CookieManager cannot delete one site's cookies, so each of its cookies is overwritten as
     * expired, for the host-only and the domain-wide variant. If a session cookie survives (a
     * path other than "/"), the user is told to sign out of all sites.
     */
    private fun signOut(target: SignInSite) {
        val cm = CookieManager.getInstance()
        for (domain in target.domains) {
            for (url in listOf("https://$domain", "https://www.$domain", "https://m.$domain", "https://accounts.$domain")) {
                for ((name, _) in SignInSite.cookies(cm.getCookie(url))) {
                    cm.setCookie(url, "$name=; Max-Age=0; Path=/; Secure")
                    cm.setCookie(url, "$name=; Max-Age=0; Path=/; Secure; Domain=.$domain")
                }
            }
        }
        cm.flush()
        web.postDelayed({
            save(this)
            refreshSessions()
            val message = if (target in signedIn) getString(R.string.accounts_sign_out_partial, target.title)
            else getString(R.string.accounts_signed_out, target.title)
            Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
        }, 300)
    }

    private fun clearAll() {
        val cm = CookieManager.getInstance()
        cm.removeAllCookies {
            cm.flush()
            cookiesFile(this).delete()
            refreshSessions()
            Toast.makeText(this, getString(R.string.accounts_signed_out_all), Toast.LENGTH_SHORT).show()
        }
    }

    override fun onDestroy() {
        web.destroy()
        super.onDestroy()
    }

    companion object {
        const val EXTRA_URL = "url"

        fun cookiesFile(context: android.content.Context) = File(context.filesDir, "cookies.txt")

        /** Writes cookies.txt from the WebView's cookie jar; returns how many sites had a session. */
        fun save(context: android.content.Context): Int {
            val cm = CookieManager.getInstance()
            cm.flush()
            val byDomain = SignInSite.ALL_DOMAINS.associateWith { cm.getCookie("https://www.$it") }
            val text = RoutingRules.netscapeCookies(byDomain, System.currentTimeMillis() / 1000 + 180L * 24 * 3600)
            val file = cookiesFile(context)
            file.writeText(text)
            file.setReadable(false, false); file.setReadable(true, true)
            MediaExtractor.cookiesFile = file
            return SignInSite.entries.count { it.isSignedIn(cm.getCookie(it.sessionUrl)) }
        }
    }
}
