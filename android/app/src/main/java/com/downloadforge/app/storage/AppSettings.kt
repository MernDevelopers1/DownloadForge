package com.downloadforge.app.storage

import android.content.Context
import android.content.SharedPreferences
import com.downloadforge.app.service.QueueSchedule
import com.downloadforge.app.ui.theme.Appearance
import java.time.DayOfWeek
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The Phase 13 app settings (appearance, notifications, folders), in the same SharedPreferences
 * file as DownloadStorageManager (user decision 2026-11-25: no DataStore). Read synchronously at
 * start, so the first frame already has the right theme; each value is a StateFlow so the screens,
 * the notification and the widget follow a change at once.
 */
class AppSettings(private val prefs: SharedPreferences) {

    private val _appearance = MutableStateFlow(Appearance.fromKey(prefs.getString(KEY_APPEARANCE, null)))
    val appearance: StateFlow<Appearance> = _appearance.asStateFlow()

    /** Android 12+ wallpaper colours; off by default so the brand colours show (plan P13-5). */
    private val _dynamicColour = MutableStateFlow(prefs.getBoolean(KEY_DYNAMIC_COLOUR, false))
    val dynamicColour: StateFlow<Boolean> = _dynamicColour.asStateFlow()

    private val _showSpeedInNotification = MutableStateFlow(prefs.getBoolean(KEY_SPEED_IN_NOTIFICATION, true))
    val showSpeedInNotification: StateFlow<Boolean> = _showSpeedInNotification.asStateFlow()

    private val _soundWhenFinished = MutableStateFlow(prefs.getBoolean(KEY_SOUND_WHEN_FINISHED, false))
    val soundWhenFinished: StateFlow<Boolean> = _soundWhenFinished.asStateFlow()

    /** IDM-style type folders (Video, Music, ...); on by default as before (2026-11-15). */
    private val _resumeAtBoot = MutableStateFlow(prefs.getBoolean("resume_at_boot", false))
    val resumeAtBoot: StateFlow<Boolean> = _resumeAtBoot.asStateFlow()
    fun setResumeAtBoot(on: Boolean) = putBoolean("resume_at_boot", on, _resumeAtBoot)

    private val _sortIntoFolders = MutableStateFlow(prefs.getBoolean(KEY_SORT_INTO_FOLDERS, true))
    val sortIntoFolders: StateFlow<Boolean> = _sortIntoFolders.asStateFlow()

    /** Global speed limit in KB/s, 0 = off; kept so it survives a restart. */
    private val _speedLimitKbps = MutableStateFlow(prefs.getLong(KEY_SPEED_LIMIT, 0L))
    val speedLimitKbps: StateFlow<Long> = _speedLimitKbps.asStateFlow()

    /** Most downloads running at once, engine and yt-dlp together (user request 2026-11-27). */
    private val _maxParallel = MutableStateFlow(prefs.getInt(KEY_MAX_PARALLEL, DEFAULT_MAX_PARALLEL).coerceIn(1, MAX_PARALLEL))
    val maxParallel: StateFlow<Int> = _maxParallel.asStateFlow()

    /** The first-start permission screen was answered (Allow or Not now). */
    private val _permissionsAsked = MutableStateFlow(prefs.getBoolean(KEY_PERMISSIONS_ASKED, false))
    val permissionsAsked: StateFlow<Boolean> = _permissionsAsked.asStateFlow()

    private val _schedule = MutableStateFlow(readSchedule())
    val schedule: StateFlow<QueueSchedule> = _schedule.asStateFlow()

    private fun readSchedule() = QueueSchedule(
        enabled = prefs.getBoolean(KEY_SCHEDULE_ON, false),
        hour = prefs.getInt(KEY_SCHEDULE_HOUR, 2),
        minute = prefs.getInt(KEY_SCHEDULE_MINUTE, 0),
        days = prefs.getString(KEY_SCHEDULE_DAYS, "").orEmpty().split(',')
            .mapNotNull { it.toIntOrNull()?.takeIf { d -> d in 1..7 }?.let(DayOfWeek::of) }.toSet(),
        whileCharging = prefs.getBoolean(KEY_SCHEDULE_CHARGING, false),
        wifiOnly = prefs.getBoolean(KEY_SCHEDULE_WIFI, false),
    )

    fun setSchedule(s: QueueSchedule) {
        prefs.edit()
            .putBoolean(KEY_SCHEDULE_ON, s.enabled)
            .putInt(KEY_SCHEDULE_HOUR, s.hour)
            .putInt(KEY_SCHEDULE_MINUTE, s.minute)
            .putString(KEY_SCHEDULE_DAYS, s.days.map { it.value }.sorted().joinToString(","))
            .putBoolean(KEY_SCHEDULE_CHARGING, s.whileCharging)
            .putBoolean(KEY_SCHEDULE_WIFI, s.wifiOnly)
            .apply()
        _schedule.value = s
    }

    fun setAppearance(value: Appearance) {
        prefs.edit().putString(KEY_APPEARANCE, value.key).apply()
        _appearance.value = value
    }

    fun setDynamicColour(on: Boolean) = putBoolean(KEY_DYNAMIC_COLOUR, on, _dynamicColour)
    fun setShowSpeedInNotification(on: Boolean) = putBoolean(KEY_SPEED_IN_NOTIFICATION, on, _showSpeedInNotification)
    fun setSoundWhenFinished(on: Boolean) = putBoolean(KEY_SOUND_WHEN_FINISHED, on, _soundWhenFinished)
    fun setSortIntoFolders(on: Boolean) = putBoolean(KEY_SORT_INTO_FOLDERS, on, _sortIntoFolders)
    fun setPermissionsAsked() = putBoolean(KEY_PERMISSIONS_ASKED, true, _permissionsAsked)

    fun setSpeedLimitKbps(kbps: Long) {
        val v = kbps.coerceAtLeast(0L)
        prefs.edit().putLong(KEY_SPEED_LIMIT, v).apply()
        _speedLimitKbps.value = v
    }

    fun setMaxParallel(n: Int) {
        val v = n.coerceIn(1, MAX_PARALLEL)
        prefs.edit().putInt(KEY_MAX_PARALLEL, v).apply()
        _maxParallel.value = v
    }

    private fun putBoolean(key: String, on: Boolean, flow: MutableStateFlow<Boolean>) {
        prefs.edit().putBoolean(key, on).apply()
        flow.value = on
    }

    companion object {
        const val PREFS_NAME = "downloadforge_settings"
        private const val KEY_APPEARANCE = "appearance"
        private const val KEY_DYNAMIC_COLOUR = "dynamic_colour"
        private const val KEY_SPEED_IN_NOTIFICATION = "speed_in_notification"
        private const val KEY_SOUND_WHEN_FINISHED = "sound_when_finished"
        private const val KEY_SORT_INTO_FOLDERS = "sort_into_folders"
        private const val KEY_SPEED_LIMIT = "speed_limit_kbps"
        private const val KEY_MAX_PARALLEL = "max_parallel"
        const val DEFAULT_MAX_PARALLEL = 3
        const val MAX_PARALLEL = 10
        private const val KEY_PERMISSIONS_ASKED = "permissions_asked"
        private const val KEY_SCHEDULE_ON = "schedule_on"
        private const val KEY_SCHEDULE_HOUR = "schedule_hour"
        private const val KEY_SCHEDULE_MINUTE = "schedule_minute"
        private const val KEY_SCHEDULE_DAYS = "schedule_days"
        private const val KEY_SCHEDULE_CHARGING = "schedule_charging"
        private const val KEY_SCHEDULE_WIFI = "schedule_wifi"

        @Volatile private var instance: AppSettings? = null

        /** One instance per process, so every screen, service and widget sees the same flows. */
        fun get(context: Context): AppSettings = instance ?: synchronized(this) {
            instance ?: AppSettings(
                context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            ).also { instance = it }
        }
    }
}
