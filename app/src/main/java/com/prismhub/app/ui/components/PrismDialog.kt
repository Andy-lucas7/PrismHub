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
import androidx.compose.runtime.remember
import com.prismhub.app.ui.theme.LocalPrismPopupBlur
import com.prismhub.app.ui.theme.PrismPopupBlurWhile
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

        // The app behind blurs itself (animated RenderEffect on the hub root, light scrim).
        // A dialog opened over another dialog has no hub behind it to blur: that one keeps the
        // window blur-behind with the same light darkening.
        val popupBlur = LocalPrismPopupBlur.current
        val nested = remember { popupBlur == null || popupBlur.openCount > 0 }
        PrismPopupBlurWhile(true)
        DisposableEffect(window) {
            if (window != null) {
                if (nested) {
                    val wm = window.windowManager
                    window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
                    if (wm.isCrossWindowBlurEnabled) {
                        window.addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
                        window.attributes = window.attributes.apply {
                            blurBehindRadius = with(density) { 32.dp.roundToPx() }
                        }
                    }
                    window.setDimAmount(0.18f)
                } else {
                    window.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
                    window.setDimAmount(0f)
                }
            }
            onDispose { }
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
