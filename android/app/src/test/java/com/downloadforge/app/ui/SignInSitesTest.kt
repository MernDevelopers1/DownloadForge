package com.downloadforge.app.ui

import com.downloadforge.app.ui.model.SignInSite
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SignInSitesTest {
    @Test
    fun aSessionCookieMeansSignedIn() {
        assertTrue(SignInSite.INSTAGRAM.isSignedIn("csrftoken=abc; sessionid=123%3Axyz; mid=q"))
        assertTrue(SignInSite.FACEBOOK.isSignedIn("datr=x; c_user=1000123"))
        assertTrue(SignInSite.YOUTUBE.isSignedIn("VISITOR_INFO1_LIVE=a; __Secure-3PAPISID=b/c"))
        assertTrue(SignInSite.X.isSignedIn("guest_id=v1; auth_token=f00"))
    }

    @Test
    fun visitorCookiesOrEmptyAndDeletedValuesAreNotASession() {
        assertFalse(SignInSite.INSTAGRAM.isSignedIn("csrftoken=abc; mid=q; ig_did=z"))
        assertFalse(SignInSite.INSTAGRAM.isSignedIn("sessionid="))
        assertFalse(SignInSite.FACEBOOK.isSignedIn("c_user=deleted"))
        assertFalse(SignInSite.TIKTOK.isSignedIn(null))
        assertFalse(SignInSite.TIKTOK.isSignedIn(""))
        // The cookie name must match exactly, not as a substring.
        assertFalse(SignInSite.INSTAGRAM.isSignedIn("xsessionid=1; sessionid_old=2"))
    }

    @Test
    fun cookieHeadersParseIntoPairs() {
        assertEquals(listOf("a" to "1", "b" to "x=y", "c" to ""), SignInSite.cookies(" a=1; b=x=y ;c=; =bad; noequals"))
    }

    @Test
    fun urlsMapToTheirSite() {
        assertEquals(SignInSite.INSTAGRAM, SignInSite.forUrl("https://www.instagram.com/accounts/login/"))
        assertEquals(SignInSite.FACEBOOK, SignInSite.forUrl("https://m.facebook.com/login/?next=1"))
        assertEquals(SignInSite.YOUTUBE, SignInSite.forUrl("https://accounts.google.com/ServiceLogin"))
        assertEquals(SignInSite.X, SignInSite.forUrl("https://twitter.com/i/flow/login"))
        assertNull(SignInSite.forUrl("https://notinstagram.com/"))
        assertNull(SignInSite.forUrl("about:blank"))
        assertNull(SignInSite.forUrl(null))
    }

    @Test
    fun hostsDropPortsCredentialsAndCase() {
        assertEquals("www.x.com", SignInSite.hostOf("HTTPS://user@WWW.X.com:443/path?q"))
    }

    @Test
    fun cookiesTxtCoversTheSameDomainsAsBefore() {
        // The list the old CookieLoginActivity wrote: no site may lose its cookies.
        assertEquals(
            setOf("instagram.com", "tiktok.com", "facebook.com", "youtube.com", "google.com", "x.com", "twitter.com"),
            SignInSite.ALL_DOMAINS.toSet()
        )
    }
}
