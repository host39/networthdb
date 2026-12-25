package com.host39.networthdb

import android.app.Service
import android.content.Intent
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.ParcelFileDescriptor
import android.os.Process
import androidx.annotation.Keep
import androidx.core.os.BundleCompat

internal const val PARSE_STATEMENT = 1
internal const val STATEMENT_RESULT = 2
internal const val STOP_STATEMENT = 3
internal const val STATEMENT_INPUT = "input"
internal const val STATEMENT_OUTPUT = "output"
internal const val STATEMENT_LIBRARY = "networthdb_apk_lib"

/** One parser request in an isolated UID, with no access to the app's account files. */
@Keep
class StatementWorkerService : Service() {
  private val handler = Handler(Looper.getMainLooper(), ::handle)
  private var running = false

  override fun onCreate() {
    super.onCreate()
    System.loadLibrary(STATEMENT_LIBRARY)
  }

  override fun onBind(intent: Intent?): IBinder = Messenger(handler).binder

  override fun onDestroy() {
    super.onDestroy()
    if (running) terminate()
  }

  private fun handle(message: Message): Boolean {
    if (message.sendingUid < 0 || message.sendingUid == Process.myUid()) return false
    return when (message.what) {
      PARSE_STATEMENT -> {
        parse(message)
        true
      }
      STOP_STATEMENT -> {
        terminate()
        true
      }
      else -> false
    }
  }

  private fun parse(message: Message) {
    val answer = message.replyTo
    val input = BundleCompat.getParcelable(
      message.data,
      STATEMENT_INPUT,
      ParcelFileDescriptor::class.java,
    )
    val output = BundleCompat.getParcelable(
      message.data,
      STATEMENT_OUTPUT,
      ParcelFileDescriptor::class.java,
    )
    if (running || answer == null || input == null || output == null) {
      input?.close()
      output?.close()
      answer?.sendResult(false)
      return
    }
    running = true
    // The parser runs on its own thread, so the main looper can enforce the deadline.
    handler.postDelayed(::terminate, 8_000)
    Thread({
      val ok = runCatching { input.use { output.use { runParser(input, output) } } }
        .getOrDefault(false)
      answer.sendResult(ok)
      // The client acks after reading the result. If it is gone, the watchdog still ends us.
    }, "statement-parser").start()
  }

  private fun runParser(input: ParcelFileDescriptor, output: ParcelFileDescriptor): Boolean {
    val read = input.detachFd()
    val write = try {
      output.detachFd()
    } catch (error: Exception) {
      ParcelFileDescriptor.adoptFd(read).close()
      throw error
    }
    return runNative(read, write)
  }

  private fun Messenger.sendResult(ok: Boolean) {
    runCatching { send(Message.obtain(null, STATEMENT_RESULT, if (ok) 1 else 0, 0)) }
  }

  private fun terminate() {
    Process.killProcess(Process.myPid())
  }

  private external fun runNative(input: Int, output: Int): Boolean
}
