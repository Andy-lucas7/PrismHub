package com.prismhub.app.ui.components

import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectTapGestures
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.key
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.ui.graphics.graphicsLayer
import com.prismhub.app.ui.theme.LocalPrismPopupBlur
import com.prismhub.app.ui.theme.PrismPopupBlurWhile
import com.prismhub.app.ui.theme.LocalPrismNestedPopup
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import com.prismhub.app.ui.theme.LocalPrismBackdrop
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.delay

private const val DIALOG_EXIT_MS = 120

internal val LocalDialogLeaving = compositionLocalOf { false }
private val LocalDialogExit = compositionLocalOf { DIALOG_EXIT_MS }

/**
 * Shows the dialog of [value] while it is not null and, once it is, keeps the last one just long
 * enough to fade out. A new [opening] starts the dialog from scratch, even while the old one fades.
 */
@Composable
fun <T : Any> DialogPresence(value: T?, opening: Any = Unit, exitMs: Int = DIALOG_EXIT_MS, content: @Composable (T) -> Unit) {
    var last by remember { mutableStateOf(value) }
    if (value != null) last = value
    val leaving = value == null
    LaunchedEffect(leaving) {
        if (leaving) {
            delay(exitMs + 40L)
            last = null
        }
    }
    val shown = value ?: last ?: return
    CompositionLocalProvider(
        LocalDialogLeaving provides (leaving || LocalDialogLeaving.current),
        LocalDialogExit provides exitMs
    ) {
        key(opening) { content(shown) }
    }
}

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
    /** False leaves what is behind at its real brightness, even for a dialog over another one. */
    dim: Boolean = true,
    /** A tap beside the panel; the panel must take its own touches, as anything that scrolls does. */
    onOutside: (() -> Unit)? = null,
    content: @Composable BoxScope.() -> Unit
) {
    // A dialog has a window of its own, which would show the system bars the screen under it hid
    val host = LocalView.current
    val hidden = remember {
        val insets = ViewCompat.getRootWindowInsets(host)
        if (insets == null) 0 else listOf(WindowInsetsCompat.Type.statusBars(), WindowInsetsCompat.Type.navigationBars())
            .filterNot(insets::isVisible)
            .fold(0) { all, type -> all or type }
    }
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)
    ) {
        val view = LocalView.current
        val density = LocalDensity.current
        val window = (view.parent as? DialogWindowProvider)?.window

        // Only the dialog's panel is frosted glass (it blurs the hub behind it); the rest of the
        // screen stays sharp, so the window adds no dim and no blur of its own. A dialog opened
        // over another one has no hub right behind it: its panel uses plain dark glass.
        val popupBlur = LocalPrismPopupBlur.current
        val nested = remember { popupBlur == null || popupBlur.openCount > 0 }
        PrismPopupBlurWhile(true)
        DisposableEffect(window) {
            if (window != null) {
                window.clearFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
                window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
                // Nested: a light darkening so the dialog underneath recedes
                window.setDimAmount(if (nested && dim) 0.18f else 0f)
                if (hidden != 0) WindowCompat.getInsetsController(window, window.decorView).apply {
                    systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                    hide(hidden)
                }
            }
            onDispose { }
        }

        // Fading out it is already closed: touches and buttons go to what is behind it
        val leaving = LocalDialogLeaving.current
        val exitMs = LocalDialogExit.current
        DisposableEffect(window, leaving) {
            val passThrough = WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
            if (leaving) window?.addFlags(passThrough)
            onDispose { if (leaving) window?.clearFlags(passThrough) }
        }

        val inputModeManager = LocalInputModeManager.current
        LaunchedEffect(controllerActive, initialFocus) {
            if (controllerActive && initialFocus != null) {
                inputModeManager.requestInputMode(InputMode.Keyboard)
                runCatching { initialFocus.requestFocus() }
            }
        }

        CompositionLocalProvider(LocalPrismBackdrop provides null, LocalPrismNestedPopup provides nested) {
            // Window insets reach a dialog a frame or two after its first layout, which showed as a hop.
            // Wait for them (two frames), then fade in, so the panel only ever appears where it stays.
            var settled by remember { mutableStateOf(false) }
            LaunchedEffect(Unit) {
                withFrameNanos { }
                withFrameNanos { }
                settled = true
            }
            val shown by animateFloatAsState(
                if (settled && !leaving) 1f else 0f, tween(if (leaving) exitMs else 150), label = "PrismDialogIn"
            )
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = shown }
                    .onPreviewKeyEvent { ev -> handleDialogControllerKey(ev, view, onDismiss, onControllerKey) }
                    .systemBarsPadding()
                    .imePadding(),
                contentAlignment = contentAlignment
            ) {
                // Behind the panel: the dialog's window covers the screen, so no touch ever lands outside it.
                if (onOutside != null) {
                    val outside by rememberUpdatedState(onOutside)
                    Box(Modifier.matchParentSize().pointerInput(Unit) { detectTapGestures { outside() } })
                }
                content()
            }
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
