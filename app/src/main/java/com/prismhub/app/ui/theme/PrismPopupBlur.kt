package com.prismhub.app.ui.theme

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionOnScreen
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

/**
 * Frosted panels for popups and windows (settings, editor, app list, style and filter menus).
 *
 * Only the panel itself is glass: it shows a strong blur of the hub behind it, under a light
 * dark tint. The rest of the screen stays sharp. While a popup is open the hub's root records
 * its content into a layer (a display list, no pixels copied); each panel draws that layer at
 * 1/4 resolution through one cached GPU blur, clipped to its own shape.
 */
@Stable
class PrismPopupBlurState {
    var openCount by mutableIntStateOf(0)
        internal set
    internal var layer: GraphicsLayer? by mutableStateOf(null)
    internal var screenPos: Offset by mutableStateOf(Offset.Zero)
    internal var version by mutableIntStateOf(0)
}

val LocalPrismPopupBlur = staticCompositionLocalOf<PrismPopupBlurState?> { null }

/** True inside a dialog opened over another dialog: its panel falls back to a dark tint. */
val LocalPrismNestedPopup = staticCompositionLocalOf { false }

@Composable
fun rememberPrismPopupBlur(): PrismPopupBlurState = remember { PrismPopupBlurState() }

/** Marks a popup as open while [active] (the hub then records itself for the panels). */
@Composable
fun PrismPopupBlurWhile(active: Boolean) {
    val state = LocalPrismPopupBlur.current ?: return
    DisposableEffect(state, active) {
        if (active) state.openCount++
        onDispose { if (active) state.openCount-- }
    }
}

/** Applied to the hub's root: records its content for the panels, only while a popup is open. */
@Composable
fun Modifier.prismPopupBackdropSource(state: PrismPopupBlurState): Modifier {
    val layer = rememberGraphicsLayer()
    DisposableEffect(state, layer) {
        state.layer = layer
        onDispose { if (state.layer === layer) state.layer = null }
    }
    return this
        .onGloballyPositioned { state.screenPos = it.positionOnScreen() }
        .drawWithContent {
            if (state.openCount > 0) {
                layer.record { this@drawWithContent.drawContent() }
                drawLayer(layer)
                Snapshot.withoutReadObservation { state.version++ }
            } else {
                drawContent()
            }
        }
}

private const val PANEL_DOWNSCALE = 4f
private val PanelTint = Color(0xC70C0D10)      // dark tint over the blur (~78%), for legible menus
private val PanelFallback = Color(0xFF111216)  // no hub behind (nested dialog): solid, or the form underneath shows through

/** Frosted glass panel: strong real blur of the hub behind it, light dark tint, no outline. */
@Composable
fun Modifier.prismPopupPanel(
    shape: Shape,
    elevation: Dp = 24.dp,
    blurRadius: Dp = 34.dp
): Modifier {
    val state = LocalPrismPopupBlur.current
    val nested = LocalPrismNestedPopup.current
    val base = this.shadow(elevation, shape, ambientColor = Color.Black, spotColor = Color.Black).clip(shape)
    if (state == null || nested) return base.drawBehind { drawRect(PanelFallback) }

    val blurLayer = rememberGraphicsLayer()
    val position = remember { mutableStateOf(Offset.Zero) }
    val density = LocalDensity.current
    val effect = remember(blurRadius, density) {
        val px = with(density) { blurRadius.toPx() } / PANEL_DOWNSCALE
        BlurEffect(px, px, TileMode.Clamp)
    }
    return base
        .onGloballyPositioned { position.value = it.positionOnScreen() }
        .drawBehind {
            val source = state.layer
            @Suppress("UNUSED_VARIABLE")
            val v = state.version
            if (source == null) {
                drawRect(PanelFallback)
                return@drawBehind
            }
            val offset = position.value - state.screenPos
            val q = PANEL_DOWNSCALE
            val small = IntSize((size.width / q).toInt().coerceAtLeast(1), (size.height / q).toInt().coerceAtLeast(1))
            blurLayer.renderEffect = effect
            blurLayer.pivotOffset = Offset.Zero
            blurLayer.scaleX = q
            blurLayer.scaleY = q
            blurLayer.record(size = small) {
                scale(1f / q, 1f / q, pivot = Offset.Zero) {
                    translate(-offset.x, -offset.y) { drawLayer(source) }
                }
            }
            drawLayer(blurLayer)
            drawRect(PanelTint)
        }
}
