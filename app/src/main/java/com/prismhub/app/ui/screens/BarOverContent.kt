package com.prismhub.app.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

private const val FADE_DOWNSCALE = 4f

/**
 * The top bar laid over the content. When [underBar] is on (Grade), the content runs beneath
 * the bar to the screen edge and the bar sits on a progressive blur of it: strong at the top,
 * gone just below the buttons. The content is recorded as a display list and blurred at 1/4
 * resolution, so the cost is one small blur, redone only when the content redraws.
 * Elsewhere the content simply starts below the bar.
 */
@Composable
fun BarOverContent(
    underBar: Boolean,
    modifier: Modifier = Modifier,
    contentModifier: Modifier = Modifier,
    bar: @Composable () -> Unit,
    content: @Composable BoxScope.(topInset: Dp) -> Unit
) {
    val density = LocalDensity.current
    var barH by remember { mutableStateOf(0.dp) }
    val source = rememberGraphicsLayer()
    val blurLayer = rememberGraphicsLayer()
    val effect = remember(density) {
        val px = with(density) { 22.dp.toPx() } / FADE_DOWNSCALE
        BlurEffect(px, px, TileMode.Clamp)
    }
    Box(modifier) {
        Box(
            modifier = contentModifier
                .fillMaxSize()
                .padding(top = if (underBar) 0.dp else barH)
                .then(
                    if (underBar) Modifier.drawWithContent {
                        source.record { this@drawWithContent.drawContent() }
                        drawLayer(source)
                    } else Modifier
                )
        ) { content(if (underBar) barH else 0.dp) }

        if (underBar && barH > 0.dp) {
            val fadeH = barH + 18.dp
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(fadeH)
                    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                    .drawBehind {
                        val q = FADE_DOWNSCALE
                        val small = IntSize((size.width / q).toInt().coerceAtLeast(1), (size.height / q).toInt().coerceAtLeast(1))
                        blurLayer.renderEffect = effect
                        blurLayer.pivotOffset = Offset.Zero
                        blurLayer.scaleX = q
                        blurLayer.scaleY = q
                        blurLayer.record(size = small) {
                            scale(1f / q, 1f / q, pivot = Offset.Zero) { drawLayer(source) }
                        }
                        drawLayer(blurLayer)
                        // A light shade so the title and buttons read over bright covers
                        drawRect(Color(0x40000000))
                        // Fade the whole thing out from top to bottom
                        drawRect(
                            Brush.verticalGradient(
                                0f to Color.Black,
                                0.55f to Color.Black,
                                1f to Color.Transparent
                            ),
                            blendMode = BlendMode.DstIn
                        )
                    }
            )
        }

        Box(
            Modifier
                .align(Alignment.TopStart)
                .fillMaxWidth()
                .onSizeChanged { barH = with(density) { it.height.toDp() } }
        ) { bar() }
    }
}
