package com.downloadforge.app

import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.downloadforge.app.storage.DownloadStorageManager
import com.downloadforge.app.storage.SavedFile
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.download_jni.AndroidDownloadEngine
import uniffi.download_jni.AndroidDownloadListener
import uniffi.download_jni.AndroidJobProgress
import java.io.File
import java.io.FileInputStream
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

@RunWith(AndroidJUnit4::class)
class DeviceDownloadTest {

    @Test
    fun pausedWaitingJobsStayPausedAfterTheLastSlotOpens() {
        val app = ApplicationProvider.getApplicationContext<android.content.Context>()
        val url = InstrumentationRegistry.getArguments().getString("testkit_url")
        org.junit.Assume.assumeTrue("needs a local testkit server", url != null)
        val root = File(app.cacheDir, "queue-" + UUID.randomUUID())
        val dir = File(root, "files")
        check(dir.mkdirs())
        val engine = AndroidDownloadEngine(root.absolutePath)
        try {
            engine.setMaxParallelDownloads(1u)
            assertTrue(engine.acquireExternalSlot("test"))
            val ids = (1..3).map {
                engine.addDownload(url!!, "queued-$it.bin", dir.absolutePath, 1u, false)
                    .also(engine::startDownload)
            }
            assertEquals(3u, engine.pauseAllDownloads())
            engine.releaseExternalSlot("test")
            assertEquals(0u, engine.runningDownloads())
            assertEquals(ids.toSet(), engine.listDownloads().filter { it.status == "paused" }.map { it.id }.toSet())
            assertTrue(engine.takeInterruptedDownloads().isEmpty())
            ids.forEach { engine.removeDownload(it, false) }
            assertTrue(engine.listDownloads().isEmpty())
        } finally {
            engine.close()
            root.deleteRecursively()
        }
    }

    @Test
    fun sameNamesAndReusedPathsCannotDeleteUnrelatedFiles() {
        val app = ApplicationProvider.getApplicationContext<android.content.Context>()
        val id = UUID.randomUUID().toString()
        val root = File(app.cacheDir, id)
        val first = File(root, "one/sample.mp4")
        val other = File(root, "two/sample.mp4")
        try {
            for (file in listOf(first, other)) {
                check(file.parentFile!!.mkdirs())
                file.writeText("first")
            }
            assertFalse(SavedFile.samePath(first.path, other.path))
            DownloadStorageManager.remember(app, id, first)
            DownloadStorageManager.verifyBeforeDelete(app, id, first)
            val modified = first.lastModified()
            assertTrue(first.renameTo(File(root, "previous")))
            first.writeText("other")
            first.setLastModified(modified)
            for (file in listOf(first, other)) {
                val result = runCatching { DownloadStorageManager.verifyBeforeDelete(app, id, file) }
                assertTrue(result.exceptionOrNull() is java.io.IOException)
            }
            assertEquals("other", first.readText())
            assertEquals("first", other.readText())
        } finally {
            DownloadStorageManager.forget(app, id)
            root.deleteRecursively()
        }
    }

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

