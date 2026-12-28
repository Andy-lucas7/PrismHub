package com.prismhub.app

import android.annotation.SuppressLint
import android.content.BroadcastReceiver
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Color
import android.os.Bundle
import android.view.KeyEvent
import android.view.MotionEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.launch
import com.prismhub.app.input.ControllerNavigator
import com.prismhub.app.stream.StreamHub
import com.prismhub.app.ui.HubViewModel
import com.prismhub.app.ui.screens.PrismHubAppRoot
import com.prismhub.app.ui.theme.PrismHubTheme
import com.prismhub.app.update.AppUpdate

class MainActivity : ComponentActivity() {
    private val viewModel: HubViewModel by viewModels()
    private lateinit var controllerNavigator: ControllerNavigator

    private val packageReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            // An app update fires REMOVED(replacing) + ADDED + REPLACED; only the final REPLACED matters.
            if (intent?.getBooleanExtra(Intent.EXTRA_REPLACING, false) == true &&
                intent.action != Intent.ACTION_PACKAGE_REPLACED
            ) return
            viewModel.onPackagesChanged()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT)
        )
        controllerNavigator = ControllerNavigator(applicationContext)

        val pkgFilter = IntentFilter().apply {
            addAction(Intent.ACTION_PACKAGE_ADDED)
            addAction(Intent.ACTION_PACKAGE_REMOVED)
            addAction(Intent.ACTION_PACKAGE_REPLACED)
            addDataScheme("package")
        }
        registerReceiver(packageReceiver, pkgFilter, Context.RECEIVER_NOT_EXPORTED)

        requestHighestRefreshRate()
        AppUpdate.checkIfDue(this)

        // A game opened: close the hub so it holds no memory, GPU or sound while you play.
        // Launching PrismHub again rebuilds it normally.
        lifecycleScope.launch {
            viewModel.gameLaunched.collect {
                controllerNavigator.stopRepeat()
                finish()
            }
        }

        setContent {
            PrismHubTheme {
                PrismHubAppRoot(
                    viewModel = viewModel,
                    controllerNavigator = controllerNavigator
                )
            }
        }
    }

    /**
     * Asks for the display's fastest mode at the current resolution (120 Hz on LTPO panels).
     * It is a preference: when nothing animates the system still lowers the rate on its own.
     */
    private fun requestHighestRefreshRate() {
        val d = display ?: return
        val cur = d.mode
        val best = d.supportedModes
            .filter { it.physicalWidth == cur.physicalWidth && it.physicalHeight == cur.physicalHeight }
            .maxByOrNull { it.refreshRate } ?: return
        window.attributes = window.attributes.apply {
            preferredDisplayModeId = best.modeId
            preferredRefreshRate = best.refreshRate
        }
    }

    // Games of this network's PCs: listened to only while the hub is on screen
    override fun onStart() {
        super.onStart()
        StreamHub.enter(this)
    }

    override fun onStop() {
        StreamHub.leave()
        super.onStop()
    }

    /** In the background the system asks for memory back: only the art on screen stays decoded. */
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) viewModel.trimArtwork()
    }

    override fun onPause() {
        if (::controllerNavigator.isInitialized) controllerNavigator.stopRepeat()
        super.onPause()
    }

    override fun onDestroy() {
        runCatching { unregisterReceiver(packageReceiver) }
        if (::controllerNavigator.isInitialized) {
            controllerNavigator.dispose()
        }
        super.onDestroy()
    }

    // Lint flags super.dispatchKeyEvent on androidx ComponentActivity as restricted, but calling the super
    // implementation from an override of the public framework Activity method is the supported pattern.
    @SuppressLint("RestrictedApi")
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (::controllerNavigator.isInitialized) {
            if (event.action == KeyEvent.ACTION_UP) controllerNavigator.onKeyUp(event.keyCode)
            // A focused Compose zone (top bar, action rows) navigates with native Compose focus.
            if (controllerNavigator.shouldRouteToFocusSystem(event)) {
                return super.dispatchKeyEvent(controllerNavigator.toFocusSystemEvent(event))
            }
            if (event.action == KeyEvent.ACTION_DOWN && controllerNavigator.onKeyDown(event.keyCode, event)) {
                return true
            }
        }
        return super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(ev: MotionEvent): Boolean {
        if (::controllerNavigator.isInitialized && controllerNavigator.onGenericMotionEvent(ev)) {
            return true
        }
        return super.dispatchGenericMotionEvent(ev)
    }
}
