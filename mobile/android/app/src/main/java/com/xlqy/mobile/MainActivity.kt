package com.xlqy.mobile

import android.annotation.SuppressLint
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.view.View
import android.view.WindowManager
import android.webkit.ConsoleMessage
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : AppCompatActivity() {

    private lateinit var webView: WebView
    private lateinit var assetPack: XlqyAssetPack
    private var lastBackMs = 0L
    private var safeAreaJs = "{top:0,bottom:0,left:0,right:0}"

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        WindowCompat.setDecorFitsSystemWindows(window, false)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        applyImmersiveMode()

        assetPack = XlqyAssetPack(assets)

        // WebView DevTools (CDP) only in debuggable builds: the device E2E reads
        // frame timing, memory and network requests through it.
        WebView.setWebContentsDebuggingEnabled(
            (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0,
        )
        webView = WebView(this).apply {
            setBackgroundColor(Color.parseColor("#0F1013"))
            overScrollMode = View.OVER_SCROLL_NEVER
            isHorizontalScrollBarEnabled = false
            isVerticalScrollBarEnabled = false
            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                useWideViewPort = true
                loadWithOverviewMode = true
                mediaPlaybackRequiresUserGesture = false
                cacheMode = WebSettings.LOAD_DEFAULT
                mixedContentMode = WebSettings.MIXED_CONTENT_ALWAYS_ALLOW
                allowFileAccess = false
                allowContentAccess = false
            }
            webChromeClient = object : WebChromeClient() {
                override fun onConsoleMessage(msg: ConsoleMessage): Boolean {
                    android.util.Log.d(
                        "XlqyWeb",
                        "[${msg.messageLevel()}] ${msg.message()} (${msg.sourceId()}:${msg.lineNumber()})",
                    )
                    return true
                }
            }
            webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(
                    view: WebView,
                    request: WebResourceRequest,
                ): WebResourceResponse? = assetPack.intercept(request.url)

                override fun onPageFinished(view: WebView, url: String?) {
                    pushSafeAreaToJs()
                }
            }
        }

        // No native socket bridge: the page uses the WebView's own binary WebSocket
        // (owner decision 5; the base64 + evaluateJavascript bridge is gone).

        setContentView(webView)
        installSafeAreaListener()
        installBackHandler()

        webView.loadUrl(buildStartUrl(intent))
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        // Only reload WebView when launched with explicit test/deep-link extras;
        // returning from Home / Launcher icon must preserve the live game session!
        val hasExplicitRoute = intent.hasExtra("ws") || intent.hasExtra("panel")
        if (hasExplicitRoute) {
            webView.loadUrl(buildStartUrl(intent))
        }
    }

    override fun onResume() {
        super.onResume()
        applyImmersiveMode()
        webView.onResume()
    }

    override fun onPause() {
        webView.onPause()
        super.onPause()
    }

    override fun onDestroy() {
        webView.destroy()
        assetPack.close()
        super.onDestroy()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) applyImmersiveMode()
    }

    private fun buildStartUrl(intent: Intent?): String {
        val builder = Uri.parse("${XlqyAssetPack.APP_ORIGIN}/index.html").buildUpon()
        val panel = intent?.getStringExtra("panel")
        if (!panel.isNullOrBlank()) {
            builder.appendQueryParameter("panel", panel)
        }
        // The game server URL is build configuration (VITE_XLQY_WS_URL in the web
        // bundle); a test run may override it with the `ws` extra (src/app/config.ts).
        val ws = intent?.getStringExtra("ws")
        if (!ws.isNullOrBlank()) {
            builder.appendQueryParameter("ws-url", ws)
        }
        return builder.build().toString()
    }

    private fun applyImmersiveMode() {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.hide(WindowInsetsCompat.Type.systemBars())
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    }

    private fun installSafeAreaListener() {
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
            val cutout = insets.displayCutout
            val imeBottom = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            view.setPadding(0, 0, 0, imeBottom)
            val top = ((cutout?.safeInsetTop ?: 0) / density).toInt()
            val bottom = ((cutout?.safeInsetBottom ?: 0) / density).toInt()
            val left = ((cutout?.safeInsetLeft ?: 0) / density).toInt()
            val right = ((cutout?.safeInsetRight ?: 0) / density).toInt()
            safeAreaJs = "{top:$top,bottom:$bottom,left:$left,right:$right}"
            pushSafeAreaToJs()
            insets
        }
    }

    private fun pushSafeAreaToJs() {
        val js = "window.__XLQY_SAFE_AREA__=$safeAreaJs;window.__xlqyApplySafeArea&&window.__xlqyApplySafeArea($safeAreaJs);"
        webView.evaluateJavascript(js, null)
    }

    private fun installBackHandler() {
        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    webView.evaluateJavascript(
                        "(function(){return window.__xlqyHandleBack ? !!window.__xlqyHandleBack() : false;})()",
                    ) { result ->
                        if (result == "true") return@evaluateJavascript
                        val now = SystemClock.elapsedRealtime()
                        if (now - lastBackMs < 2000L) {
                            finish()
                        } else {
                            lastBackMs = now
                            Toast.makeText(this@MainActivity, "再按一次退出仙侣奇缘", Toast.LENGTH_SHORT).show()
                        }
                    }
                }
            },
        )
    }
}
