package com.downloadforge.app

import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.download_jni.AndroidDownloadEngine
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import java.io.File
import java.io.FileInputStream
import java.security.MessageDigest
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

@RunWith(AndroidJUnit4::class)
class DeviceDownloadTest {

    @Test
    fun testDownloadFromTestkitMatchesSha256() {
        val context = ApplicationProvider.getApplicationContext<android.content.Context>()
        val args = InstrumentationRegistry.getArguments()
        val port = args.getString("testkit_port", "8080")
        val expectedSha = args.getString("expected_sha", "")

        val url = "http://127.0.0.1:$port/files/fixture.bin"
        val storageDir = context.filesDir.resolve("test_storage").apply { mkdirs() }
        val downloadDir = context.filesDir.resolve("test_downloads").apply { mkdirs() }

        val engine = AndroidDownloadEngine(storageDir.absolutePath)

        val latch = CountDownLatch(1)
        val completedPath = AtomicReference<String?>()
        val failureError = AtomicReference<String?>()

        val listener = object : AndroidDownloadListener {
            override fun onProgress(progress: AndroidJobProgress) {}

            override fun onComplete(jobId: String, finalPath: String) {
                completedPath.set(finalPath)
                latch.countDown()
            }

            override fun onError(jobId: String, errorCode: String, errorMessage: String) {
                failureError.set("$errorCode: $errorMessage")
                latch.countDown()
            }
        }

        val listenerId = engine.addListener(listener)
        try {
            val jobId = engine.addDownload(
                url = url,
                filename = "fixture.bin",
                directory = downloadDir.absolutePath,
                connections = 4u,
                isPublicOnly = false
            )

            engine.startDownload(jobId)

            val completed = latch.await(60, TimeUnit.SECONDS)
            assertTrue("Download timed out after 60 seconds", completed)
            assertNull("Download failed with error: ${failureError.get()}", failureError.get())

            val finalPath = completedPath.get()
            assertNotNull("Completed path is null", finalPath)

            val file = File(finalPath!!)
            assertTrue("Downloaded file does not exist: $finalPath", file.exists())
            assertTrue("Downloaded file is empty", file.length() > 0)

            val actualSha = calculateSha256(file)
            if (expectedSha.isNotBlank()) {
                assertEquals("SHA-256 checksum mismatch", expectedSha.lowercase(), actualSha.lowercase())
            }
        } finally {
            engine.removeListener(listenerId)
        }
    }

    private fun calculateSha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        FileInputStream(file).use { input ->
            val buf = ByteArray(65536)
            var n: Int
            while (input.read(buf).also { n = it } != -1) {
                digest.update(buf, 0, n)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }
}

