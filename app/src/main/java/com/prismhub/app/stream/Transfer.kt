package com.prismhub.app.stream

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.graphics.Bitmap
import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.PixelCopy
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import com.prismhub.app.R
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlinx.coroutines.delay

/** A game on its way from a PC to this phone. [startedAt] is the clock both screens animate from. */
data class Transfer(
    val pcName: String,
    val title: String,
    val art: Bitmap?,
    val startedAt: Long = SystemClock.uptimeMillis()
) {
    /** The hub as it was at the tap: the player keeps the wave running over it until the game is there. */
    internal val backdrop = mutableStateOf<ImageBitmap?>(null)
}

/** The light gathers at the top edge for this long; the wave leaves it then. */
private const val GATHER_MS = 320L
private const val WAVE_MS = 2500L
private const val CARD_AT_MS = 650L
private const val CARD_MS = 650L
/** The card is shown for at least this long, however fast the PC answers. */
private const val ARRIVE_MS = 1400L
private const val OPEN_MS = 600L

private val Settle = CubicBezierEasing(0.16f, 1f, 0.3f, 1f)
private val Open = CubicBezierEasing(0.65f, 0f, 0.25f, 1f)

/**
 * The PC sits above the phone, so everything comes from the top edge: light gathers there, then spreads
 * together with a wave that bends the screen. Both lose strength exponentially as they move away.
 * [time] is in seconds since the wave left. Kept in step with the PC's `wave.hlsl`.
 */
private const val WAVE = """
uniform shader content;
uniform float2 size;
uniform float2 origin;
uniform float time;

float3 spectrum(float x) {
    return clamp(float3(0.74) + 0.26 * cos(6.2831 * (x + float3(0.0, 0.67, 0.33))), 0.0, 1.0);
}

half4 main(float2 p) {
    float unit = max(size.x, size.y) * 0.5;
    float2 v = p - origin;
    float d = max(length(v), 1.0);
    float T = max(time, 0.0);
    float reach = exp(-d / (unit * 0.29));
    float fade = 1.0 - smoothstep(1.4, 2.1, time);

    float h = 0.0;
    for (int k = 0; k < 3; k++) {
        float t = time - float(k) * 0.20;
        if (t > 0.0) {
            float x = (d - t * unit * 1.15) / (unit * (0.075 + t * 0.07));
            h += exp(-x * x) * sin(x * 3.1) / (1.0 + float(k) * 0.8);
        }
    }
    h *= 4.0 * reach * exp(-T * 0.55) * fade;

    float2 off = v / d * h * unit * 0.11;
    float2 last = size - 0.5;
    half4 c = content.eval(clamp(p - off, float2(0.5), last));
    c.r = content.eval(clamp(p - off * 1.14, float2(0.5), last)).r;
    c.b = content.eval(clamp(p - off * 0.86, float2(0.5), last)).b;

    float gather = smoothstep(-0.32, 0.0, time) * fade;
    float spread = unit * (0.075 + T * 0.80);
    float diffuse = exp(-(v.x * v.x) / (spread * spread * 2.0) - (v.y * v.y) / (spread * spread * 0.8))
        * pow(unit * 0.075 / spread, 0.35) * exp(-T * 0.9);
    float point = exp(-(v.x * v.x) / (unit * unit * 0.012) - (v.y * v.y) / (unit * unit * 0.004)) * exp(-T * 4.0);
    float x = (d - T * unit * 1.15) / (unit * (0.10 + T * 0.08));
    float front = exp(-x * x) * reach * 2.6 * step(0.0, time);
    float3 tint = spectrum(v.x / unit + d / (unit * 0.8) - T * 0.5);
    float3 light = (float3(point * 1.2 + diffuse * 0.85) + tint * (diffuse * 0.75 + front * 0.75)) * gather;

    c.rgb = half3(1.0 - (1.0 - float3(c.rgb)) * (1.0 - clamp(light, 0.0, 1.0)));
    c.rgb += half3(max(h, 0.0) * 0.10 * reach);
    return c;
}
"""

/** Runs the wave of [transfer] over what this layer draws. */
@Composable
private fun Modifier.wave(transfer: Transfer): Modifier {
    val context = LocalContext.current
    if (PrismMotion.isPowerSaveOrReducedMotion(context)) return this
    val shader = remember { RuntimeShader(WAVE) }
    val now = rememberUptime(transfer.startedAt, transfer.startedAt + WAVE_MS)
    return graphicsLayer {
        val ms = now.longValue - transfer.startedAt
        renderEffect = if (ms < WAVE_MS && size.height > 0f) {
            shader.setFloatUniform("size", size.width, size.height)
            shader.setFloatUniform("origin", size.width / 2f, 0f)
            shader.setFloatUniform("time", (ms - GATHER_MS) / 1000f)
            RenderEffect.createRuntimeShaderEffect(shader, "content").asComposeRenderEffect()
        } else {
            null
        }
    }
}

/** Bends the hub while the wave of a transfer that just began crosses it. */
@Composable
fun Modifier.transferRipple(): Modifier {
    val transfer by StreamHub.transfer.collectAsState()
    return transfer?.let { wave(it) } ?: this
}

/** A clock that stops asking for frames once [until] has passed. */
@Composable
private fun rememberUptime(key: Any, until: Long) = remember(key) { mutableLongStateOf(SystemClock.uptimeMillis()) }.also { state ->
    LaunchedEffect(state) {
        while (state.longValue < until) withFrameNanos { state.longValue = SystemClock.uptimeMillis() }
    }
}

/** Keeps the window as it is now, before the light shows, for the player to draw behind the card. */
private fun keepBackdrop(context: Context, transfer: Transfer) {
    if (transfer.backdrop.value != null) return
    var c = context
    while (c !is Activity && c is ContextWrapper) c = c.baseContext
    val window = (c as? Activity)?.window ?: return
    val view = window.peekDecorView() ?: return
    if (view.width <= 0 || view.height <= 0) return
    val shot = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
    runCatching {
        PixelCopy.request(window, shot, { result ->
            if (result == PixelCopy.SUCCESS) transfer.backdrop.value = shot.asImageBitmap()
        }, Handler(Looper.getMainLooper()))
    }
}

/** The hub's half of the trip: from the tap until the player takes over. Back gives up. */
@Composable
fun HubTransfer() {
    val transfer by StreamHub.transfer.collectAsState()
    val t = transfer ?: return
    val context = LocalContext.current
    val session by StreamHub.session.collectAsState()
    BackHandler(enabled = session == null, onBack = StreamHub::cancelTransfer)
    LaunchedEffect(t.startedAt) { keepBackdrop(context, t) }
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
 * The card of the game, a function of the time since [Transfer.startedAt], so the player picks it up exactly
 * where the hub left it. When [ready] says the picture is there, it grows over the screen, gives way to it
 * and calls [onDone]. With [overBackdrop] it also draws the hub it left behind, with the wave on it.
 */
@Composable
internal fun TransferScene(transfer: Transfer, ready: () -> Boolean, onDone: () -> Unit, overBackdrop: Boolean = false) {
    val context = LocalContext.current
    val still = remember(context) { PrismMotion.isPowerSaveOrReducedMotion(context) }
    val image = remember(transfer.art) { transfer.art?.asImageBitmap() }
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
                over = openedAt.longValue != 0L && t - openedAt.longValue >= OPEN_MS
            }
            if (over) break
        }
        done.value()
    }

    // All read only while drawing or placing layers: a frame never recomposes the screen.
    fun arrived() = if (still) 1f else Settle.transform(((now.longValue - transfer.startedAt - CARD_AT_MS) / CARD_MS.toFloat()).coerceIn(0f, 1f))
    fun appear() = ((now.longValue - transfer.startedAt - CARD_AT_MS) / 200f).coerceIn(0f, 1f)
    fun opened() = if (openedAt.longValue == 0L) 0f else Open.transform(((now.longValue - openedAt.longValue) / OPEN_MS.toFloat()).coerceIn(0f, 1f))

    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
            }
    ) {
        if (overBackdrop) Box(Modifier.fillMaxSize().graphicsLayer { alpha = 1f - ((opened() - 0.5f) * 2f).coerceIn(0f, 1f) }) {
            val shot = transfer.backdrop.value
            Box(Modifier.fillMaxSize().wave(transfer).background(PrismColors.MatteCarbon)) {
                if (shot != null) Image(shot, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            }
        }

        // The cover takes what height there is; portrait is limited by the width
        val height = minOf(maxHeight * 0.52f, maxWidth * 0.66f)
        val width = height * 2 / 3
        val left = (maxWidth - width) / 2
        val top = (maxHeight - height) / 2 - 16.dp
        Box(
            Modifier
                .layout { measurable, constraints ->
                    // From the cover to the whole screen; only this box is measured again while it grows
                    val o = opened()
                    val card = measurable.measure(
                        Constraints.fixed(
                            lerp(width.roundToPx(), constraints.maxWidth, o),
                            lerp(height.roundToPx(), constraints.maxHeight, o)
                        )
                    )
                    layout(constraints.maxWidth, constraints.maxHeight) {
                        card.place(lerp(left.roundToPx(), 0, o), lerp(top.roundToPx(), 0, o))
                    }
                }
                .graphicsLayer {
                    val p = arrived()
                    val o = opened()
                    // Born small at the top edge, where the light is
                    translationY = -(1f - p) * (top.toPx() + size.height * 0.4f)
                    scaleX = 0.3f + 0.7f * p
                    scaleY = scaleX
                    alpha = appear() * (1f - ((o - 0.65f) / 0.35f).coerceIn(0f, 1f))
                    shadowElevation = 24.dp.toPx() * (1f - o)
                    shape = RoundedCornerShape(22.dp * (1f - o))
                    clip = true
                }
                .background(Color(0xFF15161D)),
            contentAlignment = Alignment.Center
        ) {
            if (image != null) Image(image, transfer.title, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            else Image(painterResource(R.drawable.ic_prism_cat_logo), null, Modifier.size(height * 0.38f), colorFilter = ColorFilter.tint(Color.White))
        }
        Row(
            Modifier
                .align(Alignment.TopCenter)
                .offset(y = top + height + 14.dp)
                .padding(horizontal = 24.dp)
                .graphicsLayer {
                    val p = ((now.longValue - transfer.startedAt - CARD_AT_MS - 300) / 300f).coerceIn(0f, 1f)
                    alpha = p * (1f - opened() * 3f).coerceIn(0f, 1f)
                },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Text(
                transfer.title.ifEmpty { "Jogo do PC" }, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit,
                fontWeight = FontWeight.Bold, fontSize = 19.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = TextStyle(shadow = Shadow(Color(0xCC000000), blurRadius = 16f)), modifier = Modifier.weight(1f, fill = false)
            )
            Icon(WindowsMark, "Do PC", tint = PrismColors.PureWhite, modifier = Modifier.size(13.dp))
        }
    }
}
