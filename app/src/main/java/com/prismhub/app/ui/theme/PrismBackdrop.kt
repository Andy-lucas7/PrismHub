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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

/**
 * Real-time backdrop blur ("frosted glass") built on Compose GraphicsLayer + RenderEffect (API 31+, minSdk 33).
 *
 * A source records its content once into a GraphicsLayer (RenderNode) and draws it normally.
 * Each glass consumer re-draws that RenderNode translated to its own position inside a small offscreen
 * layer with a GPU BlurEffect. No bitmap copies, no extra composition: cost is one blurred RenderNode per glass element.
 *
 * Rule: a consumer must never live inside its own source subtree (it would draw itself recursively).
 * Dialog windows have a different root, so they reset [LocalPrismBackdrop] to null and use window blur-behind instead.
 */
@Stable
class PrismBackdropState {
    internal var layer: GraphicsLayer? by mutableStateOf(null)
    internal var positionInRoot: Offset by mutableStateOf(Offset.Zero)
    internal var contentVersion by mutableIntStateOf(0)
}

@Composable
fun rememberPrismBackdrop(): PrismBackdropState = remember { PrismBackdropState() }

/** Backdrop that glass elements in the current subtree blur. Null = tint-only glass. */
val LocalPrismBackdrop = staticCompositionLocalOf<PrismBackdropState?> { null }

@Composable
fun Modifier.prismBackdropSource(state: PrismBackdropState): Modifier {
    val layer = rememberGraphicsLayer()
    DisposableEffect(state, layer) {
        state.layer = layer
        onDispose { if (state.layer === layer) state.layer = null }
    }
    return this
        .onGloballyPositioned { state.positionInRoot = it.positionInRoot() }
        .drawWithContent {
            layer.record { this@drawWithContent.drawContent() }
            drawLayer(layer)
            // Notify glass consumers that the backdrop pixels changed (not observed by the source itself).
            Snapshot.withoutReadObservation { state.contentVersion++ }
        }
}

/** Backdrop is blurred at 1/4 resolution: 16x fewer pixels for the GPU blur, same look. */
private const val BACKDROP_DOWNSCALE = 4f

@Composable
fun Modifier.prismBackdropBlur(
    state: PrismBackdropState?,
    radius: Dp = PrismGlass.BlurRadius
): Modifier {
    if (state == null) return this
    val blurLayer = rememberGraphicsLayer()
    val position = remember { mutableStateOf(Offset.Zero) }
    val density = LocalDensity.current
    // One effect for the element's lifetime (no allocation per frame)
    val effect = remember(radius, density) {
        val px = with(density) { radius.toPx() } / BACKDROP_DOWNSCALE
        BlurEffect(px, px, TileMode.Clamp)
    }
    return this
        .onGloballyPositioned { position.value = it.positionInRoot() }
        .drawBehind {
            val source = state.layer ?: return@drawBehind
            @Suppress("UNUSED_VARIABLE")
            val version = state.contentVersion
            val offset = position.value - state.positionInRoot
            val q = BACKDROP_DOWNSCALE
            val small = IntSize(
                (size.width / q).toInt().coerceAtLeast(1),
                (size.height / q).toInt().coerceAtLeast(1)
            )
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
        }
}
