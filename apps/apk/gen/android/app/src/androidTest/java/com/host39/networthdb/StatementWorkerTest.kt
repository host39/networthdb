package com.host39.networthdb

import android.os.ParcelFileDescriptor
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

@RunWith(AndroidJUnit4::class)
class StatementWorkerTest {
  @Test
  fun parsesAnArchiveAndCanStartAgainAfterCancellation() {
    val context = InstrumentationRegistry.getInstrumentation().targetContext
    StatementWorkerBridge.install(context)
    parse(1, cancel = false)
    parse(2, cancel = true)
    parse(3, cancel = false)
  }

  private fun parse(id: Long, cancel: Boolean) {
    // A normal archive larger than the pipe buffer exercises concurrent request and reply I/O.
    val body = buildString {
      appendLine("Date,Description")
      repeat(50_000) { row ->
        appendLine("2026-01-01,Example transaction $row")
      }
    }.encodeToByteArray()
    val archive = ByteArrayOutputStream().apply {
      ZipOutputStream(this).use { zip ->
        zip.putNextEntry(ZipEntry("bank.csv"))
        zip.write(body)
        zip.closeEntry()
      }
    }.toByteArray()
    val header = """{"Unpack":{"passwords":[]}}""".encodeToByteArray()
    val (remoteInput, input) = ParcelFileDescriptor.createPipe()
    val (output, remoteOutput) = ParcelFileDescriptor.createPipe()
    val running = CompletableFuture.supplyAsync {
      remoteInput.use { read ->
        remoteOutput.use { write ->
          StatementWorkerBridge.parse(id, read.fd, write.fd)
        }
      }
    }
    DataOutputStream(ParcelFileDescriptor.AutoCloseOutputStream(input)).use { request ->
      request.writeInt(header.size)
      request.write(header)
      request.write(archive)
      if (cancel) StatementWorkerBridge.cancel(id)
    }
    DataInputStream(ParcelFileDescriptor.AutoCloseInputStream(output)).use { response ->
      if (cancel) {
        assertFalse(running.get(15, TimeUnit.SECONDS))
      } else {
        val size = response.readInt()
        assertTrue(size in 1..1024)
        val encoded = ByteArray(size).also(response::readFully)
        val members = JSONObject(encoded.decodeToString()).getJSONArray("Files")
        assertEquals(1, members.length())
        assertEquals("bank.csv", members.getJSONObject(0).getString("name"))
        val content = ByteArray(body.size).also(response::readFully)
        assertArrayEquals(body, content)
        assertTrue(running.get(15, TimeUnit.SECONDS))
      }
    }
  }
}
