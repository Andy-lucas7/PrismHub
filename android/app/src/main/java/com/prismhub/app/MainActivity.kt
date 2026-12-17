package com.prismhub.app

import android.annotation.SuppressLint
import android.content.BroadcastReceiver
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
import com.prismhub.app.input.ControllerNavigator
import com.prismhub.app.ui.HubViewModel
import com.prismhub.app.ui.screens.PrismHubAppRoot
import com.prismhub.app.ui.theme.PrismHubTheme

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

        setContent {
            PrismHubTheme {
                PrismHubAppRoot(
                    viewModel = viewModel,
                    controllerNavigator = controllerNavigator
                )
            }
        }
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
