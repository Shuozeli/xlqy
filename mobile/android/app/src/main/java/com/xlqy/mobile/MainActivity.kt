package com.xlqy.mobile

import android.content.Intent
import android.content.pm.ApplicationInfo
import android.os.Bundle
import android.view.WindowManager
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import org.godotengine.godot.Godot
import org.godotengine.godot.GodotActivity

/**
 * Native Godot 4.7 + Rust GDExtension (`libxlqy_godot.so`) Android activity.
 * Zero WebView, zero WASM, zero V8/JIT required.
 */
class MainActivity : GodotActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
            window.attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        super.onCreate(savedInstanceState)
        applyImmersiveMode()
    }

    override fun onResume() {
        super.onResume()
        applyImmersiveMode()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            applyImmersiveMode()
        }
    }

    override fun onGodotMainLoopStarted() {
        super.onGodotMainLoopStarted()
        runOnUiThread { applyImmersiveMode() }
    }

    override fun onGodotForceQuit(instance: Godot) {
        runOnUiThread { finish() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        val isDebuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        if (isDebuggable && (
                intent.hasExtra("ws") ||
                    intent.hasExtra("update_url") ||
                    intent.hasExtra("probe_version") ||
                    intent.hasExtra("force_outdated") ||
                    intent.hasExtra("pck_pubkey")
                )
        ) {
            triggerRebirth(null, intent)
        }
    }

    override fun getCommandLine(): MutableList<String> {
        val params = ArrayList<String>(super.getCommandLine())
        params.add("--xlqy-apk-path=${applicationInfo.sourceDir}")
        params.add("--xlqy-files-dir=${filesDir.absolutePath}")

        val isDebuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        if (isDebuggable) {
            val curIntent = intent
            params.add("--xlqy-debug=1")
            val e2ePort = curIntent?.getStringExtra("e2e_port")?.takeIf { it.isNotBlank() } ?: "19777"
            params.add("--xlqy-e2e-port=$e2ePort")

            curIntent?.getStringExtra("ws")?.takeIf { it.isNotBlank() }?.let {
                params.add("--xlqy-ws=$it")
            }
            curIntent?.getStringExtra("update_url")?.takeIf { it.isNotBlank() }?.let {
                params.add("--xlqy-update-url=$it")
            }
            curIntent?.getStringExtra("probe_version")?.takeIf { it.isNotBlank() }?.let {
                params.add("--xlqy-probe-version=$it")
            }
            if (curIntent?.getStringExtra("force_outdated") == "1") {
                params.add("--xlqy-force-outdated=1")
            }
            curIntent?.getStringExtra("pck_pubkey")?.takeIf { it.isNotBlank() }?.let {
                params.add("--xlqy-pck-pubkey=$it")
            }
        }
        return params
    }

    private fun applyImmersiveMode() {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.hide(WindowInsetsCompat.Type.systemBars())
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    }
}
