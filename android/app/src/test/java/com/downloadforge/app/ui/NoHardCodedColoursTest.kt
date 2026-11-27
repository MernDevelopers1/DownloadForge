package com.downloadforge.app.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * P13-0 exit gate on Android: design/tokens.json is the only place a colour is defined. The
 * generated Tokens.kt and res/values/df_tokens.xml are the only files allowed to hold one.
 */
class NoHardCodedColoursTest {
    private val main = File("src/main")

    private val kotlinColour = Regex(
        """Color\(\s*0x|Color\(\s*\d|Color\.(White|Black|Gray|LightGray|DarkGray|Red|Green|Blue|Yellow|Cyan|Magenta)\b|""" +
            """graphics\.Color\.(rgb|argb|parseColor|WHITE|BLACK|RED|GREEN|BLUE|GRAY)\b"""
    )
    private val xmlColour = Regex("""#[0-9a-fA-F]{3,8}\b""")

    @Test
    fun noKotlinFileDefinesAColourOutsideTheGeneratedTokens() {
        val dir = File(main, "java")
        assertTrue("run from the app module: ${dir.absolutePath}", dir.isDirectory)
        val hits = dir.walk().filter { it.isFile && it.extension == "kt" }
            .filterNot { it.name == "Tokens.kt" || it.path.contains("uniffi") }
            .flatMap { f -> f.readLines().mapIndexedNotNull { i, l -> if (kotlinColour.containsMatchIn(l)) "${f.name}:${i + 1}: ${l.trim()}" else null } }
            .toList()
        assertEquals("hard-coded colours:\n" + hits.joinToString("\n"), emptyList<String>(), hits)
    }

    @Test
    fun noResourceDefinesAColourOutsideTheGeneratedTokens() {
        val dir = File(main, "res")
        val hits = dir.walk().filter { it.isFile && it.extension == "xml" && it.name != "df_tokens.xml" }
            .flatMap { f -> f.readLines().mapIndexedNotNull { i, l -> if (xmlColour.containsMatchIn(l)) "${f.parentFile.name}/${f.name}:${i + 1}: ${l.trim()}" else null } }
            .toList()
        assertEquals("hard-coded colours:\n" + hits.joinToString("\n"), emptyList<String>(), hits)
        assertTrue("generated colours missing", File(dir, "values/df_tokens.xml").isFile)
    }
}
