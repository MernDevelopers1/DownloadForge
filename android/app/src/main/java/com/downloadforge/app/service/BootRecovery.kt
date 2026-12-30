package com.downloadforge.app.service

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.work.Constraints
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.workDataOf

internal fun eligibleJob(id: String, status: String, interrupted: Set<String>?): Boolean =
    if (interrupted == null) status == "queued" || status == "paused"
    else id in interrupted && status == "paused"

/** Disabled in the manifest until explicitly enabled in Settings. */
class BootRecovery : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED) return
        val request = OneTimeWorkRequestBuilder<DownloadScheduleWorker>()
            .setInputData(workDataOf(WORK to true))
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork(WORK, ExistingWorkPolicy.KEEP, request)
    }

    companion object {
        internal const val WORK = "downloadforge_boot_recovery"

        fun setEnabled(context: Context, enabled: Boolean) {
            val state = if (enabled) PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                else PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            context.packageManager.setComponentEnabledSetting(
                ComponentName(context, BootRecovery::class.java), state, PackageManager.DONT_KILL_APP
            )
            if (!enabled) WorkManager.getInstance(context).cancelUniqueWork(WORK)
        }
    }
}
