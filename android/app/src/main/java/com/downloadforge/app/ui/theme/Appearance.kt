package com.downloadforge.app.ui.theme

/** Settings > Appearance (Phase 13): the same three choices as the desktop and the extension. */
enum class Appearance(val key: String) {
    DARK("dark"),
    LIGHT("light"),
    SYSTEM("system");

    /** Whether this choice shows the dark tokens; System follows the OS (isSystemInDarkTheme). */
    fun isDark(systemDark: Boolean): Boolean = when (this) {
        SYSTEM -> systemDark
        DARK -> true
        LIGHT -> false
    }

    companion object {
        fun fromKey(key: String?): Appearance = entries.firstOrNull { it.key == key } ?: SYSTEM
    }
}

/** The generated token set for one appearance. */
fun dfColours(dark: Boolean): DfColours = if (dark) DfDarkColours else DfLightColours
