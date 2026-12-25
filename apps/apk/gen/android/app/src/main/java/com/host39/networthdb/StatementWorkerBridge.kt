package com.host39.networthdb

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import androidx.annotation.Keep
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/** The Rust caller supplies file descriptors and waits off the Android main looper. */
@Keep
internal object StatementWorkerBridge {
  private lateinit var application: Context
  private val active = AtomicReference<Attempt?>()
  private val canceled = AtomicLong()

  fun install(context: Context) {
    application = context
    System.loadLibrary(STATEMENT_LIBRARY)
    installNative()
  }

  @Suppress("unused") // Invoked by JNI.
  fun parse(id: Long, input: Int, output: Int): Boolean {
    val attempt = Attempt(id)
    if (!active.compareAndSet(null, attempt)) return false
    val intent = Intent(application, StatementWorkerService::class.java)
    var bound = false
    return try {
      if (canceled.get() >= id) return false
      bound = application.bindService(intent, attempt, Context.BIND_AUTO_CREATE)
      if (!bound || !attempt.connected()) return false
      attempt.send(input, output)
      attempt.finished()
    } catch (_: Exception) {
      false
    } finally {
      runCatching { attempt.stop() }
      if (bound) runCatching { application.unbindService(attempt) }
      active.compareAndSet(attempt, null)
    }
  }

  @Suppress("unused") // Invoked by JNI.
  fun cancel(id: Long) {
    canceled.accumulateAndGet(id, Math::max)
    active.get()?.takeIf { it.id == id }?.cancel()
  }

  private external fun installNative()

  private class Attempt(val id: Long) : ServiceConnection {
    private val deadline = SystemClock.elapsedRealtime() + 10_000
    private val available = CountDownLatch(1)
    private val result = CountDownLatch(1)
    private val ended = CountDownLatch(1)
    private val remote = AtomicReference<Messenger?>()
    @Volatile private var success = false
    @Volatile private var stopped = false

    override fun onServiceConnected(name: ComponentName, binder: IBinder) {
      remote.set(Messenger(binder))
      if (stopped) sendStop()
      available.countDown()
    }

    override fun onServiceDisconnected(name: ComponentName) {
      ended.countDown()
      available.countDown()
      result.countDown()
    }

    override fun onNullBinding(name: ComponentName) = onServiceDisconnected(name)
    override fun onBindingDied(name: ComponentName) = onServiceDisconnected(name)

    fun connected(): Boolean = await(available) && !stopped && remote.get() != null

    fun send(input: Int, output: Int) {
      val reply = Messenger(Handler(Looper.getMainLooper()) { message ->
        if (message.what != STATEMENT_RESULT) return@Handler false
        success = message.arg1 == 1
        result.countDown()
        true
      })
      ParcelFileDescriptor.fromFd(input).use { read ->
        ParcelFileDescriptor.fromFd(output).use { write ->
          val request = Message.obtain(null, PARSE_STATEMENT)
          request.data = Bundle().apply {
            putParcelable(STATEMENT_INPUT, read)
            putParcelable(STATEMENT_OUTPUT, write)
          }
          request.replyTo = reply
          checkNotNull(remote.get()).send(request)
        }
      }
    }

    fun finished(): Boolean = await(result) && !stopped && success

    fun stop() {
      cancel()
      // Teardown has a budget of its own when the parse already used its whole deadline.
      if (remote.get() != null) ended.await(2, TimeUnit.SECONDS)
    }

    fun cancel() {
      stopped = true
      sendStop()
      available.countDown()
      result.countDown()
    }

    private fun sendStop() {
      runCatching { remote.get()?.send(Message.obtain(null, STOP_STATEMENT)) }
    }

    private fun await(signal: CountDownLatch): Boolean =
      signal.await((deadline - SystemClock.elapsedRealtime()).coerceAtLeast(0), TimeUnit.MILLISECONDS)
  }
}
