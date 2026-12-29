package com.prismhub.app.stream

import android.graphics.Bitmap
import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.R
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlin.math.PI
import kotlin.math.pow
import kotlin.math.sin
import kotlinx.coroutines.delay

/** A game on its way from a PC to this phone. [startedAt] is the clock both screens animate from. */
data class Transfer(
    val pcName: String,
    val title: String,
    val art: Bitmap?,
    val startedAt: Long = SystemClock.uptimeMillis()
)

/** The arrival is shown for at least this long, however fast the PC answers. */
private const val ARRIVE_MS = 1100L
private const val REVEAL_MS = 700f
private const val RIPPLE_MS = 1100f

private val Settle = CubicBezierEasing(0.16f, 1f, 0.3f, 1f)
private val Open = CubicBezierEasing(0.65f, 0f, 0.25f, 1f)

/**
 * The PC sits above the phone, so everything comes from the top edge: a lip of light, waves spreading
 * down from it and, when the picture is ready, a circle opening from the cover onto the game.
 */
private const val SCENE = """
uniform float2 size;
uniform float time;
uniform float veil;
uniform float reveal;
uniform float3 tint;

half4 main(float2 p) {
    float u = size.y;
    float2 source = float2(size.x * 0.5, -u * 0.12);
    float d = distance(p, source) / u;

    float waves = 0.0;
    for (int i = 0; i < 3; i++) {
        float phase = fract(time * 0.55 + float(i) / 3.0);
        float x = (d - phase * 1.7) / (0.018 + phase * 0.05);
        waves += exp(-x * x) * (1.0 - phase) * smoothstep(0.0, 0.15, phase);
    }

    float across = (p.x - source.x) / (size.x * 0.2);
    float lip = exp(-across * across) * exp(-p.y / (u * 0.06)) * (0.85 + 0.15 * sin(time * 4.0));
    float column = (p.x - source.x) / (u * (0.16 + 0.5 * p.y / u));
    float beam = exp(-column * column) * (1.0 - smoothstep(0.0, u * 0.75, p.y));
    float halo = distance(p, float2(size.x * 0.5, u * 0.45)) / u;
    float3 light = tint;

    float3 color = float3(0.016, 0.018, 0.028);
    color += light * (0.38 * exp(-halo * halo * 5.0) + 0.30 * beam + 0.22 * waves);
    color += float3(1.0) * (0.14 * waves + 0.85 * lip + 0.05 * beam);

    float c = distance(p, float2(size.x * 0.5, u * 0.45));
    float radius = reveal * length(size) * 0.72;
    float open = reveal > 0.0 ? smoothstep(radius - u * 0.16, radius, c) : 1.0;
    float edge = (c - radius) / (u * 0.035);
    float rim = reveal > 0.0 ? exp(-edge * edge) * (1.0 - reveal) : 0.0;

    float alpha = veil * open;
    float3 lit = color * alpha + mix(float3(1.0), light, 0.35) * rim;
    return half4(half3(min(lit, float3(1.0))), half(max(alpha, min(rim, 1.0))));
}
"""

/** One wave running down the hub from its top edge, bending what it crosses. */
private const val RIPPLE = """
uniform shader content;
uniform float2 size;
uniform float time;

half4 main(float2 p) {
    float u = size.y;
    float2 v = p - float2(size.x * 0.5, 0.0);
    float d = length(v);
    float x = (d - time * u * 1.7) / (u * 0.11);
    float wave = exp(-x * x) * clamp(1.0 - time / 1.1, 0.0, 1.0);
    float2 push = v / max(d, 1.0) * wave * sin(x * 3.0) * u * 0.045;
    half4 c = content.eval(p - push);
    c.rgb += half3(wave * 0.2);
    return c;
}
"""

/** Bends the hub while the wave of a transfer that just began crosses it. */
@Composable
fun Modifier.transferRipple(): Modifier {
    val transfer by StreamHub.transfer.collectAsState()
    val context = LocalContext.current
    val t = transfer ?: return this
    if (PrismMotion.isPowerSaveOrReducedMotion(context)) return this
    val shader = remember { RuntimeShader(RIPPLE) }
    val now = rememberUptime(t.startedAt)
    return graphicsLayer {
        val ms = now.longValue - t.startedAt
        renderEffect = if (ms < RIPPLE_MS && size.height > 0f) {
            shader.setFloatUniform("size", size.width, size.height)
            shader.setFloatUniform("time", ms / 1000f)
            RenderEffect.createRuntimeShaderEffect(shader, "content").asComposeRenderEffect()
        } else {
            null
        }
    }
}

@Composable
private fun rememberUptime(key: Any) = remember(key) { mutableLongStateOf(SystemClock.uptimeMillis()) }.also { state ->
    LaunchedEffect(state) {
        while (true) withFrameNanos { state.longValue = SystemClock.uptimeMillis() }
    }
}

/** The hub's half of the trip: from the tap until the player takes over. Back gives up. */
@Composable
fun HubTransfer() {
    val transfer by StreamHub.transfer.collectAsState()
    val t = transfer ?: return
    val session by StreamHub.session.collectAsState()
    BackHandler(enabled = session == null, onBack = StreamHub::cancelTransfer)
    // The PC answered halfway and vanished: nobody else would take the scene down
    LaunchedEffect(t.startedAt, session) {
        if (session == null) {
            delay(12_000)
            StreamHub.cancelTransfer()
        }
    }
    TransferScene(t, ready = { false }, onDone = {})
}

/**
 * The scene itself, a function of the time since [Transfer.startedAt], so the player picks it up exactly
 * where the hub left it. When [ready] says the picture is there, it opens onto it and calls [onDone].
 */
@Composable
internal fun TransferScene(transfer: Transfer, ready: () -> Boolean, onDone: () -> Unit) {
    val context = LocalContext.current
    val still = remember(context) { PrismMotion.isPowerSaveOrReducedMotion(context) }
    val shader = remember { RuntimeShader(SCENE) }
    val brush = remember(shader) { ShaderBrush(shader) }
    val image = remember(transfer.art) { transfer.art?.asImageBitmap() }
    val tint = remember(transfer.art) { tintOf(transfer.art) }
    val done = rememberUpdatedState(onDone)
    val isReady = rememberUpdatedState(ready)

    val now = remember(transfer.startedAt) { mutableLongStateOf(SystemClock.uptimeMillis()) }
    val openedAt = remember(transfer.startedAt) { mutableLongStateOf(0L) }
    LaunchedEffect(transfer.startedAt) {
        while (true) {
            var over = false
            withFrameNanos {
                val t = SystemClock.uptimeMillis()
                now.longValue = t
                if (openedAt.longValue == 0L && t - transfer.startedAt >= ARRIVE_MS && isReady.value()) openedAt.longValue = t
                over = openedAt.longValue != 0L && t - openedAt.longValue >= REVEAL_MS
            }
            if (over) break
        }
        done.value()
    }

    // Changes once: a game that takes a while is being opened on the PC
    val slow by remember(transfer.startedAt) { derivedStateOf { now.longValue - transfer.startedAt > 4000 } }

    // All read only while drawing or placing layers: a frame never recomposes the screen.
    fun elapsed() = (now.longValue - transfer.startedAt).coerceAtLeast(0L)
    fun reveal() = if (openedAt.longValue == 0L) 0f else Open.transform(((now.longValue - openedAt.longValue) / REVEAL_MS).coerceIn(0f, 1f))

    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
            }
            .drawBehind {
                val ms = elapsed()
                shader.setFloatUniform("size", size.width, size.height)
                shader.setFloatUniform("time", if (still) 0f else ms / 1000f)
                shader.setFloatUniform("veil", (ms / 420f).coerceIn(0f, 1f))
                shader.setFloatUniform("reveal", reveal())
                shader.setFloatUniform("tint", tint.red, tint.green, tint.blue)
                drawRect(brush)
            }
    ) {
        // The cover takes what height there is; portrait is limited by the width
        val height = minOf(maxHeight * 0.52f, maxWidth * 0.66f)
        Column(
            Modifier.fillMaxWidth().align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            val shape = RoundedCornerShape(22.dp)
            Box(
                Modifier
                    .size(height * 2 / 3, height)
                    .graphicsLayer {
                        val ms = elapsed()
                        val r = reveal()
                        val p = if (still) 1f else Settle.transform((ms / 900f).coerceIn(0f, 1f))
                        // Pulled like a drop: long and thin while it falls, round again as it lands
                        val stretch = if (still) 0f else sin((ms / 900f).coerceIn(0f, 1f).pow(0.6f) * PI.toFloat())
                        val float = if (still) 0f else sin(ms / 620f) * 4.dp.toPx() * p
                        translationY = -(1f - p) * (size.height * 1.6f) + float
                        scaleX = (0.35f + 0.65f * p) * (1f - 0.18f * stretch) * (1f + 0.5f * r)
                        scaleY = (0.35f + 0.65f * p) * (1f + 0.34f * stretch) * (1f + 0.5f * r)
                        rotationX = (1f - p) * -38f
                        cameraDistance = 14f * density
                        alpha = (1f - r * 1.6f).coerceIn(0f, 1f)
                        shadowElevation = 30.dp.toPx()
                        this.shape = shape
                        ambientShadowColor = tint
                        spotShadowColor = tint
                    }
                    .clip(shape)
                    .background(Brush.verticalGradient(listOf(Color(0xFF2A2C38), Color(0xFF101118))))
                    .border(1.dp, Brush.verticalGradient(listOf(Color(0xB3FFFFFF), Color(0x1FFFFFFF))), shape),
                contentAlignment = Alignment.Center
            ) {
                if (image != null) Image(image, transfer.title, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                else Image(painterResource(R.drawable.ic_prism_cat_logo), null, Modifier.size(height * 0.38f), colorFilter = ColorFilter.tint(Color.White))
            }
            Column(
                Modifier
                    .padding(horizontal = 24.dp)
                    .graphicsLayer {
                        val p = ((elapsed() - 420) / 380f).coerceIn(0f, 1f)
                        translationY = (1f - Settle.transform(p)) * 14.dp.toPx()
                        alpha = p * (1f - reveal() * 3f).coerceIn(0f, 1f)
                    },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(2.dp)
            ) {
                Text(
                    transfer.title.ifEmpty { "Jogo do PC" }, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.Bold, fontSize = 19.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center
                )
                Text(
                    if (slow) "Abrindo no ${transfer.pcName}…" else "Puxando do ${transfer.pcName}", color = Color(0xB3FFFFFF), fontFamily = PrismFonts.Inter,
                    fontWeight = FontWeight.Medium, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis
                )
            }
        }
    }
}

/** The colour the light takes: the cover's average, brightened so dark covers still glow. */
internal fun tintOf(art: Bitmap?): Color {
    val fallback = Color(0xFF6E8BFF)
    if (art == null) return fallback
    val pixel = Bitmap.createScaledBitmap(art, 1, 1, true).getPixel(0, 0)
    val hsv = FloatArray(3)
    android.graphics.Color.colorToHSV(pixel, hsv)
    if (hsv[1] < 0.12f) return fallback
    hsv[1] = hsv[1].coerceIn(0.45f, 0.8f)
    hsv[2] = 1f
    return Color(android.graphics.Color.HSVToColor(hsv))
}
