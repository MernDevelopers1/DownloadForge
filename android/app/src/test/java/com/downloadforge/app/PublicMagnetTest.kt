package com.downloadforge.app

import com.downloadforge.app.extractor.PublicMagnet
import com.downloadforge.app.ui.model.LinkPreview
import org.junit.Assert.*
import org.junit.Test

class PublicMagnetTest {
    private val hash = "0123456789abcdef0123456789abcdef01234567"
    private val magnet = "magnet:?xt=urn:btih:$hash"

    @Test fun onlyPassesThePublicInfoHash() {
        val value = "magnet:?dn=example&xt=urn%3Abtih%3A${hash.uppercase()}&tr=https%3A%2F%2Fexample.org&x.pe=localhost"
        assertEquals(hash, PublicMagnet.hash(value))
        assertTrue(LinkPreview.of(value)?.valid == true)
    }

    @Test fun rejectsAmbiguousAndMalformedInputs() {
        listOf("$magnet&XT=urn:btih:$hash", "${magnet}0", magnet.dropLast(1),
            "magnet:?xt=urn:btmh:$hash", "magnet:?xt=%GG", "https://example.org/?xt=urn:btih:$hash",
            "$magnet&dn=" + "x".repeat(8192)).forEach { assertNull(PublicMagnet.hash(it)) }
        assertFalse(LinkPreview.of("${magnet}0")?.valid == true)
    }
}
