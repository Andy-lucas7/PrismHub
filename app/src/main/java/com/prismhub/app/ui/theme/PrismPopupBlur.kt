package com.prismhub.app.ui.theme

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp

/**
 * Popups and windows (settings, editor, app list, menus) blur the app behind them: the hub's
 * root layer gets a real GPU blur plus a light scrim, faded in and out with the popup.
 * Nothing is captured: the blur is a RenderEffect on the root layer, and it is removed entirely
 * once the popup has closed.
 */
@Stable
class PrismPopupBlurState {
    var openCount by mutableIntStateOf(0)
        internal set
}

val LocalPrismPopupBlur = staticCompositionLocalOf<PrismPopupBlurState?> { null }

@Composable
fun rememberPrismPopupBlur(): PrismPopupBlurState = remember { PrismPopupBlurState() }

/** Blurs the app behind while [active] (call it next to the popup / dialog). */
@Composable
fun PrismPopupBlurWhile(active: Boolean) {
    val state = LocalPrismPopupBlur.current ?: return
    DisposableEffect(state, active) {
        if (active) state.openCount++
        onDispose { if (active) state.openCount-- }
    }
}

private const val POPUP_BLUR_MS = 250
private const val POPUP_SCRIM = 0.18f

/** Applied to the hub's root: blur (~36dp) + 18% black while any popup is open. */
@Composable
fun Modifier.prismPopupBlurTarget(state: PrismPopupBlurState, reducedMotion: Boolean): Modifier {
    val progress by animateFloatAsState(
        targetValue = if (state.openCount > 0) 1f else 0f,
        animationSpec = tween(if (reducedMotion) 0 else POPUP_BLUR_MS, easing = PrismMotion.Easing.Emphasized),
        label = "PopupBlur"
    )
    val maxPx = with(LocalDensity.current) { 36.dp.toPx() }
    // At rest (fully open) one effect is reused; new ones only while the radius animates
    val fullEffect = remember(maxPx) { BlurEffect(maxPx, maxPx, TileMode.Clamp) }
    return this
        .graphicsLayer {
            val p = progress
            renderEffect = when {
                p <= 0.01f -> null
                p >= 0.999f -> fullEffect
                else -> BlurEffect(maxPx * p, maxPx * p, TileMode.Clamp)
            }
        }
        .drawWithContent {
            drawContent()
            val p = progress
            if (p > 0.01f) drawRect(Color.Black.copy(alpha = POPUP_SCRIM * p))
        }
}
