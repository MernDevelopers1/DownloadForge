package com.downloadforge.app.ui.model

/**
 * The sites of the Accounts screen (Settings > Sign in to sites). Their session cookies go to the
 * private cookies.txt that only yt-dlp reads. Pure data, unit-tested (SignInSitesTest).
 */
enum class SignInSite(
    val title: String,
    val loginUrl: String,
    /** The cookie domains written to cookies.txt; the first one is where the session is read. */
    val domains: List<String>,
    /** Cookies that exist only while signed in. */
    val sessionCookies: Set<String>,
) {
    INSTAGRAM("Instagram", "https://www.instagram.com/accounts/login/", listOf("instagram.com"), setOf("sessionid")),
    TIKTOK("TikTok", "https://www.tiktok.com/login", listOf("tiktok.com"), setOf("sessionid", "sessionid_ss", "sid_tt")),
    FACEBOOK("Facebook", "https://m.facebook.com/login/", listOf("facebook.com"), setOf("c_user")),
    YOUTUBE(
        "YouTube", "https://accounts.google.com/ServiceLogin?service=youtube&continue=https://www.youtube.com/",
        listOf("youtube.com", "google.com"), setOf("SAPISID", "__Secure-3PAPISID", "LOGIN_INFO"),
    ),
    X("X", "https://x.com/i/flow/login", listOf("x.com", "twitter.com"), setOf("auth_token"));

    /** The URL whose cookie header tells whether this site is signed in. */
    val sessionUrl: String get() = "https://www.${domains.first()}"

    /** Whether a cookie header (CookieManager.getCookie) holds a live session for this site. */
    fun isSignedIn(cookieHeader: String?): Boolean =
        cookies(cookieHeader).any { (name, value) -> name in sessionCookies && value.isNotBlank() && value != "deleted" }

    companion object {
        /** Every domain cookies.txt is written for. */
        val ALL_DOMAINS: List<String> = entries.flatMap { it.domains }.distinct()

        /** The site a URL belongs to (its host or a subdomain of one of its domains). */
        fun forUrl(url: String?): SignInSite? {
            val host = hostOf(url) ?: return null
            return entries.firstOrNull { site -> site.domains.any { host == it || host.endsWith(".$it") } }
        }

        fun hostOf(url: String?): String? =
            url?.substringAfter("://", "")?.substringBefore('/')?.substringBefore('?')
                ?.substringAfterLast('@')?.substringBefore(':')?.lowercase()?.takeIf { it.isNotEmpty() }

        /** "a=1; b=2" as (name, value) pairs; malformed parts are skipped. */
        fun cookies(header: String?): List<Pair<String, String>> =
            header.orEmpty().split(';').mapNotNull { part ->
                val eq = part.indexOf('=')
                if (eq <= 0) null else part.substring(0, eq).trim().takeIf { it.isNotEmpty() }?.let { it to part.substring(eq + 1).trim() }
            }
    }
}
