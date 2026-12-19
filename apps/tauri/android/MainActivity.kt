// Replaces the MainActivity that `cargo tauri android init` generates;
// `just` copies it into apps/tauri/gen/android (docs/tauri-app.md). Keep
// the template's parts (enableEdgeToEdge, TauriActivity) when Tauri
// changes it.
package io.github.arnoldc.macrotracker

import android.os.Bundle
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.ScriptHandler
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import kotlin.math.roundToInt

class MainActivity : TauriActivity() {
  private var safeTop: Int? = null
  private var safeTopScript: ScriptHandler? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  // Android draws the page under the status bar, but its WebView reports
  // only the camera cutout as env(safe-area-inset-top). Give the page the
  // real height as --safe-top instead (web/src/app.css).
  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
      val bars = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
      val top = insets.getInsets(bars).top / resources.displayMetrics.density
      shareSafeTop(webView, top.roundToInt())
      ViewCompat.onApplyWindowInsets(view, insets)
    }
    ViewCompat.requestApplyInsets(webView)
  }

  // Sets --safe-top on the current page and on every page loaded after it.
  private fun shareSafeTop(webView: WebView, top: Int) {
    if (top == safeTop) return
    safeTop = top
    val script = safeTopScript(top)
    if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
      safeTopScript?.remove()
      safeTopScript = WebViewCompat.addDocumentStartJavaScript(webView, script, setOf("*"))
    }
    webView.evaluateJavascript(script, null)
  }
}

// An inline style on <html> outranks the stylesheet's env() default.
private fun safeTopScript(top: Int): String =
  """
  (() => {
    const set = () => document.documentElement.style.setProperty('--safe-top', '${top}px');
    if (document.documentElement) set();
    else document.addEventListener('readystatechange', set, { once: true });
  })();
  """.trimIndent()
