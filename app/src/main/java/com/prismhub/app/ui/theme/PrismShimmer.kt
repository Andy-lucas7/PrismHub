package com.prismhub.app.ui.theme

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.sin

/**
 * Glass reflection sweep: a soft diagonal band of light that crosses the content again and again,
 * drawn over it (no extra layer, no bitmap). Off → zero cost. Reduced motion → a still, faint sheen.
 */
fun Modifier.prismShimmer(
    active: Boolean = true,
    highlight: Color = Color(0x33FFFFFF),
    durationMs: Int = 1400
): Modifier = if (!active) this else composed {
    val ctx = LocalContext.current
    val reduced = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }
    val progress = if (reduced) {
        0.5f
    } else {
        val t = rememberInfiniteTransition(label = "PrismShimmer")
        val p by t.animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(durationMs, delayMillis = 250, easing = LinearEasing)),
            label = "PrismShimmerProgress"
        )
        p
    }
    drawWithContent {
        drawContent()
        drawSheen(progress, highlight)
    }
}

private fun DrawScope.drawSheen(progress: Float, highlight: Color) {
    val w = size.width
    val h = size.height
    val band = (w * 0.45f).coerceAtLeast(h * 1.2f)
    // From fully left of the box to fully right of it, slanted ~20°
    val x = -band + (w + band * 2f) * progress
    drawRect(
        brush = Brush.linearGradient(
            0f to Color.Transparent,
            0.5f to highlight,
            1f to Color.Transparent,
            start = Offset(x - band / 2f, 0f),
            end = Offset(x + band / 2f, h * 0.36f)
        )
    )
}

/** Loading placeholder in the glass language: a dim glass block with the reflection sweeping over it. */
@Composable
fun PrismSkeleton(modifier: Modifier, shape: Shape) {
    Box(
        modifier
            .clip(shape)
            .background(Color(0x14FFFFFF))
            .prismShimmer(highlight = Color(0x24FFFFFF))
    )
}

/**
 * The PrismHub sparkles, alive: while [active] the big star breathes and turns a little and two
 * small four-point glints twinkle around it, out of phase. Idle, it is the plain still icon.
 */
@Composable
fun PrismSparkles(
    active: Boolean,
    size: Dp = 16.dp,
    tint: Color = PrismColors.PureWhite,
    modifier: Modifier = Modifier
) {
    val ctx = LocalContext.current
    val reduced = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }
    if (!active || reduced) {
        Icon(Icons.Rounded.AutoAwesome, null, tint = tint, modifier = modifier.size(size))
        return
    }
    val t = rememberInfiniteTransition(label = "PrismSparkles")
    val phase by t.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(1300, easing = LinearEasing), RepeatMode.Restart),
        label = "PrismSparklesPhase"
    )
    val wave = sin(phase * 2f * PI).toFloat() // -1..1
    Box(modifier.size(size * 1.5f), contentAlignment = Alignment.Center) {
        Icon(
            Icons.Rounded.AutoAwesome,
            null,
            tint = tint,
            modifier = Modifier
                .size(size)
                .graphicsLayer {
                    val s = 1f + 0.12f * wave
                    scaleX = s
                    scaleY = s
                    rotationZ = 10f * wave
                }
        )
        Canvas(Modifier.size(size * 1.5f)) {
            fun glint(cx: Float, cy: Float, p: Float) {
                // 0 → 1 → 0 over the cycle, sharp in the middle (a twinkle, not a pulse)
                val k = sin(((phase + p) % 1f) * PI).toFloat()
                val r = this.size.minDimension * 0.11f * k * k
                if (r < 0.5f) return
                val path = Path().apply {
                    moveTo(cx, cy - r * 2f)
                    quadraticBezierTo(cx, cy, cx + r * 2f, cy)
                    quadraticBezierTo(cx, cy, cx, cy + r * 2f)
                    quadraticBezierTo(cx, cy, cx - r * 2f, cy)
                    quadraticBezierTo(cx, cy, cx, cy - r * 2f)
                    close()
                }
                drawPath(path, tint.copy(alpha = 0.35f + 0.65f * k))
            }
            glint(this.size.width * 0.86f, this.size.height * 0.16f, 0f)
            glint(this.size.width * 0.12f, this.size.height * 0.84f, 0.5f)
        }
    }
}
