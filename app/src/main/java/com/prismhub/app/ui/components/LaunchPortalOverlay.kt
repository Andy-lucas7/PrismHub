package com.prismhub.app.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.input.pointer.pointerInput
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismMotion
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

@Stable
class LaunchPortalController(private val scope: CoroutineScope) {
    val progress = Animatable(0f)
    val exitFade = Animatable(0f)

    var active by mutableStateOf(false)
        private set
    var snapshot by mutableStateOf<ImageBitmap?>(null)
        private set
    var originRect by mutableStateOf<Rect?>(null)
        private set
    var originCornerDp by mutableFloatStateOf(22f)
        private set

    private var job: Job? = null

    fun launch(
        snap: ImageBitmap?,
        rect: Rect?,
        cornerDp: Float,
        reducedMotion: Boolean,
        onDispatchLaunch: () -> Unit
    ) {
        if (snap == null || rect == null || rect.width < 12f || rect.height < 12f || reducedMotion) {
            onDispatchLaunch()
            return
        }
        job?.cancel()
        snapshot = snap
        originRect = rect
        originCornerDp = cornerDp
        active = true
        job = scope.launch {
            progress.snapTo(0f)
            exitFade.snapTo(0f)
            progress.animateTo(1f, PrismMotion.ExpandFloatSpring)
            onDispatchLaunch()
            exitFade.animateTo(1f, tween(PrismMotion.Duration.SLOW, easing = PrismMotion.Easing.Decelerate))
            active = false
            progress.snapTo(0f)
            exitFade.snapTo(0f)
        }
    }
}

@Composable
fun LaunchPortalOverlay(
    controller: LaunchPortalController,
    reducedMotion: Boolean
) {
    if (!controller.active) return
    val snap = controller.snapshot ?: return
    val rect = controller.originRect ?: return

    // Animation values are read only inside graphicsLayer blocks: each frame re-runs the layer, not composition.
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            // Swallow touches while the portal plays so a second tap cannot start another launch.
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) awaitPointerEvent().changes.forEach { it.consume() }
                }
            }
            .graphicsLayer { alpha = 1f - controller.exitFade.value.coerceIn(0f, 1f) }
    ) {
        val fullW = constraints.maxWidth.toFloat().coerceAtLeast(1f)
        val fullH = constraints.maxHeight.toFloat().coerceAtLeast(1f)
        val startScaleX = (rect.width / fullW).coerceIn(0.05f, 1f)
        val startScaleY = (rect.height / fullH).coerceIn(0.05f, 1f)

        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer { alpha = controller.progress.value.coerceIn(0f, 1f) }
                .background(PrismColors.PureBlack)
        )

        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val p = controller.progress.value.coerceIn(0f, 1f)
                    val fade = controller.exitFade.value.coerceIn(0f, 1f)
                    val corner = lerp(controller.originCornerDp, 0f, p).coerceAtLeast(0f).dp
                    transformOrigin = TransformOrigin(0f, 0f)
                    translationX = lerp(rect.left, 0f, p)
                    translationY = lerp(rect.top, 0f, p)
                    scaleX = lerp(startScaleX, 1f, p)
                    scaleY = lerp(startScaleY, 1f, p)
                    shape = RoundedCornerShape(corner)
                    clip = corner > 0.5.dp
                    shadowElevation = lerp(18.dp.toPx(), 0f, p)
                    renderEffect = if (!reducedMotion && fade > 0.02f) {
                        val r = (fade * PrismMotion.Blur.ENTER).dp.toPx()
                        BlurEffect(r, r, TileMode.Decal)
                    } else {
                        null
                    }
                }
                .background(PrismColors.PureBlack)
        ) {
            Image(
                bitmap = snap,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }
    }
}
