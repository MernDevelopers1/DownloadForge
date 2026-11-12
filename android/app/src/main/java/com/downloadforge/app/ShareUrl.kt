package com.downloadforge.app

/** The first http(s) URL in text shared from another app, or null. */
fun extractSharedUrl(text: String?): String? {
    if (text.isNullOrBlank()) return null
    return Regex("https?://\\S+").find(text.trim())?.value
}
