package com.prismhub.app.ui.components

import android.view.KeyEvent as AndroidKeyEvent
import android.view.WindowManager
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import com.prismhub.app.ui.theme.LocalPrismBackdrop

/**
 * Full-window PrismHub dialog:
 * - Native compositor blur of the hub behind it (FLAG_BLUR_BEHIND, falls back to a stronger dim when the
 *   device/battery saver disables cross-window blur).
 * - Fully controller operable: D-pad / stick move Compose focus, A confirms, B closes,
 *   extra buttons (L1/R1...) can be handled through [onControllerKey].
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun PrismDialog(
    onDismiss: () -> Unit,
    controllerActive: Boolean,
    initialFocus: FocusRequester? = null,
    onControllerKey: ((AndroidKeyEvent) -> Boolean)? = null,
    contentAlignment: Alignment = Alignment.Center,
    content: @Composable BoxScope.() -> Unit
) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)
    ) {
        val view = LocalView.current
        val density = LocalDensity.current
        val window = (view.parent as? DialogWindowProvider)?.window

        DisposableEffect(window) {
            if (window == null) return@DisposableEffect onDispose { }
            window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND or WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
            window.attributes = window.attributes.apply {
                blurBehindRadius = with(density) { 28.dp.roundToPx() }
            }
            // Cross-window blur can be switched off at runtime (battery saver, tunnelled video): follow it live,
            // falling back to a stronger dim while blur is unavailable.
            val blurListener = java.util.function.Consumer<Boolean> { enabled ->
                window.setDimAmount(if (enabled) 0.42f else 0.72f)
            }
            window.windowManager.addCrossWindowBlurEnabledListener(blurListener)
            onDispose { window.windowManager.removeCrossWindowBlurEnabledListener(blurListener) }
        }

        val inputModeManager = LocalInputModeManager.current
        LaunchedEffect(controllerActive, initialFocus) {
            if (controllerActive && initialFocus != null) {
                inputModeManager.requestInputMode(InputMode.Keyboard)
                runCatching { initialFocus.requestFocus() }
            }
        }

        CompositionLocalProvider(LocalPrismBackdrop provides null) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .onPreviewKeyEvent { ev -> handleDialogControllerKey(ev, view, onDismiss, onControllerKey) }
                    .systemBarsPadding()
                    .imePadding(),
                contentAlignment = contentAlignment,
                content = content
            )
        }
    }
}

private fun handleDialogControllerKey(
    ev: KeyEvent,
    view: android.view.View,
    onDismiss: () -> Unit,
    onControllerKey: ((AndroidKeyEvent) -> Boolean)?
): Boolean {
    val native = ev.nativeKeyEvent
    if (onControllerKey != null && onControllerKey(native)) return true
    return when (native.keyCode) {
        AndroidKeyEvent.KEYCODE_BUTTON_A -> {
            // Compose clickables confirm on DPAD_CENTER: re-dispatch A as center (down + up preserved).
            val center = AndroidKeyEvent(
                native.downTime, native.eventTime, native.action, AndroidKeyEvent.KEYCODE_DPAD_CENTER,
                native.repeatCount, native.metaState, native.deviceId, native.scanCode, native.flags, native.source
            )
            view.post { view.dispatchKeyEvent(center) }
            true
        }
        AndroidKeyEvent.KEYCODE_BUTTON_B -> {
            if (native.action == AndroidKeyEvent.ACTION_UP) onDismiss()
            true
        }
        else -> false
    }
}
