package com.downloadforge.app.extractor

import java.net.URI
import java.net.URLDecoder

/** Only the public BTIH goes to native DHT discovery. Never forward tracker tokens. */
object PublicMagnet {
    fun hash(input: String): String? {
        if (input.length !in 1..8192 || !input.startsWith("magnet:?", true)) return null
        val query = runCatching { URI(input).rawSchemeSpecificPart.removePrefix("?") }.getOrNull() ?: return null
        val xt = query.split('&').singleOrNull { it.startsWith("xt=", true) } ?: return null
        val value = runCatching { URLDecoder.decode(xt.drop(3), "UTF-8") }.getOrNull() ?: return null
        return Regex("urn:btih:([a-f0-9]{40})", RegexOption.IGNORE_CASE)
            .matchEntire(value)?.groupValues?.get(1)?.lowercase()
    }
}
