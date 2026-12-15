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
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp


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
    // Bumped each time the content redraws, so the blur under the bar redraws with it
    val blurLayer = rememberGraphicsLayer()
    val maskLayer = rememberGraphicsLayer()
    val effect = remember(density) {
        val px = with(density) { 36.dp.toPx() } // strong blur at the top, applied at full size
        BlurEffect(px, px, TileMode.Clamp)
    }
    Box(modifier) {
        Box(
            modifier = contentModifier
                .fillMaxSize()
                .padding(top = if (underBar) 0.dp else barH)
                .then(
                    if (underBar && barH > 0.dp && android.os.Build.VERSION.SDK_INT >= 33) {
                        val bandPx = with(density) { (barH * 0.85f).toPx() }
                        val blurPx = with(density) { 26.dp.toPx() }
                        Modifier.graphicsLayer {
                            renderEffect = progressiveTopBlur(bandPx, blurPx)
                        }
                    } else Modifier
                )
        ) { content(if (underBar) barH else 0.dp) }

        Box(
            Modifier
                .align(Alignment.TopStart)
                .fillMaxWidth()
                .onSizeChanged { barH = with(density) { it.height.toDp() } }
        ) { bar() }
    }
}

private const val PASS_SHADER = """
    uniform shader content;
    uniform float band;
    uniform float maxR;
    uniform float2 dir;
    half4 main(float2 p) {
        half4 sharp = content.eval(p);
        if (p.y >= band) return sharp;
        // Full strength over the top 40% of the band, then an eased fade to nothing at its bottom
        float t = smoothstep(0.0, 1.0, clamp((band - p.y) / (band * 0.6), 0.0, 1.0));
        float r = maxR * t;
        if (r < 0.5) return sharp;
        // One direction of a Gaussian: 41 evenly spaced taps over +-r, dense enough to leave no grain
        half4 sum = half4(0);
        float wsum = 0.0;
        for (int i = -20; i <= 20; i++) {
            float x = float(i) / 20.0;
            float w = exp(-4.5 * x * x);
            sum += content.eval(p + dir * (x * r)) * half(w);
            wsum += w;
        }
        half4 c = sum / half(wsum);
        // A light shade, half in each pass, so the title and buttons read over bright covers
        c.rgb *= half(1.0 - 0.13 * t);
        return c;
    }
"""

/**
 * Progressive blur under the top bar, strong at the top of the band and gone at its bottom:
 * a separable Gaussian in two AGSL passes (horizontal, then vertical) on the content's layer
 * (Android 13+). Below the band the content passes through untouched.
 */
@androidx.annotation.RequiresApi(33)
private fun progressiveTopBlur(bandPx: Float, blurPx: Float): androidx.compose.ui.graphics.RenderEffect {
    fun pass(dx: Float, dy: Float) = android.graphics.RenderEffect.createRuntimeShaderEffect(
        android.graphics.RuntimeShader(PASS_SHADER).apply {
            setFloatUniform("band", bandPx)
            setFloatUniform("maxR", blurPx)
            setFloatUniform("dir", dx, dy)
        },
        "content"
    )
    return android.graphics.RenderEffect.createChainEffect(pass(0f, 1f), pass(1f, 0f)).asComposeRenderEffect()
}
