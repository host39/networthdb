package com.host39.networthdb

import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    StatementWorkerBridge.install(applicationContext)
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Edge to edge (enforced from Android 15), the WebView would sit under the status bar, the
    // navigation bar, and the on-screen keyboard. Padding its parent by those insets keeps the web
    // app between the bars and its fields above the keyboard.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { view, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime()
      )
      view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }
}
