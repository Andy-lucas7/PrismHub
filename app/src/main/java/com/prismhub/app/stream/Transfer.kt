package com.prismhub.app.stream

import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.BiasAlignment
import kotlin.math.exp
import androidx.compose.ui.graphics.Path
import kotlin.math.sin
import kotlin.math.roundToInt
import kotlin.math.PI
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.animation.core.FloatSpringSpec
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.runtime.derivedStateOf
import android.graphics.Bitmap
import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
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
import androidx.compose.runtime.withFrameMillis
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
    val startedAt: Long = SystemClock.uptimeMillis(),
    /** What was pressed, where it was on screen: it is what turns into the card. */
    val from: Launchpad? = null,
    /** The pairing code just accepted: its check plays over the trip, while the PC connects. */
    val code: String? = null
) {
    /** The hub as it was at the tap: the player keeps the wave running over it until the game is there. */
    internal val backdrop = mutableStateOf<ImageBitmap?>(null)
}

/**
 * The piece that was pressed, in screen pixels: the whole of it, the picture inside it and, when it shows
 * one, the name and the play circle. [corner] is its corner radius.
 */
data class Launchpad(val bounds: Rect, val cover: Rect, val title: Rect?, val corner: Float, val play: Rect? = null)

/** The light gathers on what was pressed for this long; then it bursts and the wave leaves it. */
private const val GATHER_MS = 280L
private const val WAVE_MS = 2500L
/** By now the cover fills the screen: from here the stream takes its place the moment there is a picture. */
private const val ARRIVE_MS = 950L
/** Still no picture by then: the cover sinks into black and the cat loads over it, as on the PC. */
private const val VEIL_MS = 320L
private const val LEAVE_MS = 200

/**
 * The growth of the cover: the damping of the app's expand spring, a little softer so it rides the front of
 * the wave across the screen instead of getting there first.
 */
private val Morph = FloatSpringSpec(PrismMotion.ExpandFloatSpring.dampingRatio, 120f)

/**
 * Light gathers on what was pressed (the top edge when nothing was), then spreads together with a wave that
 * bends the screen. Both lose strength exponentially as they move away. [core] is half the size of the
 * source, a capsule or a point.
 * [time] is in seconds since the wave left. Kept in step with the PC's `wave.hlsl`.
 */
private const val WAVE = """
uniform shader content;
uniform float2 size;
uniform float2 origin;
uniform float2 core;
uniform float time;
uniform float over;   // 1 on a layer above the hub: light only what it draws, the hub has its own

float3 spectrum(float x) {
    return clamp(float3(0.74) + 0.26 * cos(6.2831 * (x + float3(0.0, 0.67, 0.33))), 0.0, 1.0);
}

half4 main(float2 p) {
    float unit = max(size.x, size.y) * 0.5;
    float2 v = p - origin;
    float spine = max(core.x - core.y, 0.0);
    v.x -= clamp(v.x, -spine, spine);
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
    // The picture in flight only sways: bent as much as the hub, it looked broken
    h *= mix(1.0, 0.3, over);

    float2 off = v / d * h * unit * 0.11;
    float2 last = size - 0.5;
    half4 c = content.eval(clamp(p - off, float2(0.5), last));
    c.r = content.eval(clamp(p - off * 1.14, float2(0.5), last)).r;
    c.b = content.eval(clamp(p - off * 0.86, float2(0.5), last)).b;

    float gather = smoothstep(-0.32, 0.0, time) * fade;
    float spread = unit * (0.075 + T * 0.80);
    float diffuse = exp(-(v.x * v.x) / (spread * spread * 2.0) - (v.y * v.y) / (spread * spread * 0.8))
        * pow(unit * 0.075 / spread, 0.35) * exp(-T * 0.9);
    float point = exp(-(v.x * v.x) / (unit * unit * 0.012) - (v.y * v.y) / (unit * unit * 0.004));
    if (core.y > 0.0) {
        float outside = max(length(v) - core.y, 0.0) / (unit * 0.035);
        point = exp(-outside * outside);
    }
    point *= exp(-T * 4.0);
    float x = (d - T * unit * 1.15) / (unit * (0.10 + T * 0.08));
    float front = exp(-x * x) * reach * 2.6 * step(0.0, time);
    float3 tint = spectrum(v.x / unit + d / (unit * 0.8) - T * 0.5);
    float3 light = (float3(point * 1.2 + diffuse * 0.85) + tint * (diffuse * 0.75 + front * 0.75)) * gather;

    float lit = mix(1.0, float(c.a) * 0.6, over);
    c.rgb = half3(1.0 - (1.0 - float3(c.rgb)) * (1.0 - clamp(light * lit, 0.0, 1.0)));
    c.rgb += half3(max(h, 0.0) * 0.10 * reach * lit);
    return c;
}
"""

/**
 * Where a place of the hub's screen falls in [size]: the same, or cropped like the backdrop when the player
 * is turned or sized differently.
 */
private fun Transfer.place(r: Rect, size: Size): Rect {
    val shot = backdrop.value ?: return r
    val scale = maxOf(size.width / shot.width, size.height / shot.height)
    val dx = (size.width - shot.width * scale) / 2
    val dy = (size.height - shot.height * scale) / 2
    return Rect(r.left * scale + dx, r.top * scale + dy, r.right * scale + dx, r.bottom * scale + dy)
}

/** Runs the wave of [transfer] over what this layer draws. */
@Composable
private fun Modifier.wave(transfer: Transfer, over: Boolean = false): Modifier {
    val context = LocalContext.current
    if (PrismMotion.isPowerSaveOrReducedMotion(context)) return this
    val shader = remember { RuntimeShader(WAVE) }
    val now = rememberUptime(transfer.startedAt, transfer.startedAt + WAVE_MS)
    return graphicsLayer {
        val ms = now.longValue - transfer.startedAt
        renderEffect = if (ms < WAVE_MS && size.height > 0f) {
            val source = transfer.from?.let { transfer.place(it.bounds, size) }
            shader.setFloatUniform("size", size.width, size.height)
            shader.setFloatUniform("origin", source?.center?.x ?: (size.width / 2f), source?.center?.y ?: 0f)
            shader.setFloatUniform("core", (source?.width ?: 0f) / 2f, (source?.height ?: 0f) / 2f)
            shader.setFloatUniform("time", (ms - GATHER_MS) / 1000f)
            shader.setFloatUniform("over", if (over) 1f else 0f)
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
        while (state.longValue < until) withFrameMillis { state.longValue = it }
    }
}

/**
 * Applied under [transferRipple]: keeps one picture of the hub as the transfer begins, already without the
 * piece that is flying, for the player to draw behind the card.
 */
@Composable
fun Modifier.transferBackdrop(): Modifier {
    val transfer by StreamHub.transfer.collectAsState()
    val layer = rememberGraphicsLayer()
    val pending = transfer?.takeIf { it.backdrop.value == null }
    LaunchedEffect(pending) {
        if (pending == null) return@LaunchedEffect
        // Two frames: the pressed piece has left the hub by then
        withFrameNanos { }
        withFrameNanos { }
        runCatching { layer.toImageBitmap() }.onSuccess { pending.backdrop.value = it }
    }
    if (pending == null) return this
    return drawWithContent {
        layer.record { this@drawWithContent.drawContent() }
        drawLayer(layer)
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
 * The pressed piece bursting open into the game, in one movement, a function of the time since
 * [Transfer.startedAt], so the player picks it up exactly where the hub left it: it swells with the light,
 * bursts, and its picture grows over the whole screen on the front of the wave while its name travels to the
 * bottom. Once the screen is covered and [ready] says the game is there, it calls [onDone] and the stream is
 * on screen. A game that takes longer is waited for on black, with the PC's cat loader, and the black fades
 * into the picture. With [overBackdrop] it also draws the hub it left behind.
 */
@Composable
internal fun TransferScene(transfer: Transfer, ready: () -> Boolean, onDone: () -> Unit, overBackdrop: Boolean = false) {
    val context = LocalContext.current
    val still = remember(context) { PrismMotion.isPowerSaveOrReducedMotion(context) }
    val image = remember(transfer.art) { transfer.art?.asImageBitmap() }
    val done = rememberUpdatedState(onDone)
    val isReady = rememberUpdatedState(ready)

    val now = remember(transfer.startedAt) { mutableLongStateOf(SystemClock.uptimeMillis()) }
    val leaving = remember(transfer.startedAt) { Animatable(0f) }
    LaunchedEffect(transfer.startedAt) {
        var there = false
        // The time of the frame, not of this callback: evenly shown frames move by even steps
        while (!there) withFrameMillis { t ->
            now.longValue = t
            there = t - transfer.startedAt >= ARRIVE_MS && isReady.value()
        }
        // A picture that came in time opens straight from the cover; after the black it fades in
        if (now.longValue - transfer.startedAt > ARRIVE_MS + VEIL_MS / 2) leaving.animateTo(1f, tween(LEAVE_MS))
        done.value()
    }

    // All read only while drawing or placing layers: a frame never recomposes the screen.
    fun elapsed() = (now.longValue - transfer.startedAt).coerceAtLeast(0L)
    fun moved() = if (still) 1f else Morph.getValueFromNanos((elapsed() - GATHER_MS).coerceAtLeast(0L) * 1_000_000L, 0f, 1f, 0f)
    // The breath taken before the burst
    fun swell() = if (still) 0f else sin((elapsed() / GATHER_MS.toFloat()).coerceIn(0f, 1f) * PI.toFloat() / 2f) * (1f - moved().coerceIn(0f, 1f))

    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .graphicsLayer { alpha = 1f - leaving.value }
            .pointerInput(Unit) {
                awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
            }
    ) {
        if (overBackdrop) Box(Modifier.fillMaxSize()) {
            val shot = transfer.backdrop.value
            Box(Modifier.fillMaxSize().wave(transfer).background(PrismColors.MatteCarbon)) {
                if (shot != null) Image(shot, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            }
        }

        val density = LocalDensity.current
        val screen = with(density) { Size(maxWidth.toPx(), maxHeight.toPx()) }
        val whole = Rect(Offset.Zero, screen)
        // Without a pressed piece (a code, a controller shortcut) it drops from the top edge
        fun start(): Launchpad {
            val f = transfer.from
            if (f != null) return Launchpad(
                transfer.place(f.bounds, screen), transfer.place(f.cover, screen), f.title?.let { transfer.place(it, screen) }, f.corner,
                f.play?.let { transfer.place(it, screen) }
            )
            val drop = with(density) { 24.dp.toPx() }
            val at = Rect(Offset((screen.width - drop) / 2, -drop), Size(drop, drop))
            return Launchpad(at, at, null, drop / 2)
        }
        fun frame(): Rect {
            val from = start().bounds
            val grow = swell() * 0.04f
            val born = Rect(from.left - from.width * grow, from.top - from.height * grow, from.right + from.width * grow, from.bottom + from.height * grow)
            return lerp(born, whole, moved())
        }

        // One layer for what flies, crossed by the same wave as the hub
        Box(Modifier.fillMaxSize().wave(transfer, over = true)) {
        // The body: the pressed piece's own shape, on its way to being the screen
        Box(
            Modifier
                .layout { measurable, constraints ->
                    // Only this box is measured again while it travels
                    val r = frame()
                    val body = measurable.measure(Constraints.fixed(r.width.roundToInt().coerceAtLeast(0), r.height.roundToInt().coerceAtLeast(0)))
                    layout(constraints.maxWidth, constraints.maxHeight) { body.place(r.left.roundToInt(), r.top.roundToInt()) }
                }
                .graphicsLayer {
                    val m = moved().coerceIn(0f, 1f)
                    shape = RoundedCornerShape((start().corner * (1f - m)).coerceAtLeast(0f))
                    clip = true
                    shadowElevation = 24.dp.toPx() * m * (1f - m) * 4f
                }
                .drawWithContent {
                    val m = moved().coerceIn(0f, 1f)
                    // Glass while it is still the button, solid once it is the card
                    drawRect(lerp(Color(0xFF2C2E38), Color(0xFF15161D), m))
                    drawContent()
                    // The whole piece lights up, and the burst takes the light away with it
                    val t = (elapsed() - GATHER_MS) / 1000f
                    val light = if (still) 0f else if (t < 0f) swell() else exp(-t * 7f)
                    if (light > 0.01f) drawRect(Color.White, alpha = light.coerceIn(0f, 1f) * 0.92f)
                    // Its play circle closes on itself as the piece opens
                    val pad = start()
                    val play = pad.play ?: return@drawWithContent
                    val left = (1f - m * 3f).coerceIn(0f, 1f)
                    if (left <= 0f) return@drawWithContent
                    val at = play.center - pad.bounds.topLeft
                    val r = play.width / 2 * left
                    drawCircle(Color.White, r, at)
                    drawPath(Path().apply {
                        moveTo(at.x - r * 0.22f, at.y - r * 0.4f)
                        lineTo(at.x + r * 0.45f, at.y)
                        lineTo(at.x - r * 0.22f, at.y + r * 0.4f)
                        close()
                    }, Color.Black)
                }
        ) {
            // Its picture: from the thumbnail in the piece to the whole card
            Box(
                Modifier
                    .layout { measurable, constraints ->
                        val pad = start()
                        // The picture reaches the edges of the body well before the flight ends: no bare corner
                        // trails it. A tile is all picture from the start.
                        val m = if (pad.cover == pad.bounds) 1f else (moved() * 2.5f).coerceIn(0f, 1f)
                        val inside = Rect(0f, 0f, constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
                        val r = lerp(pad.cover.translate(-pad.bounds.left, -pad.bounds.top), inside, m)
                        val picture = measurable.measure(Constraints.fixed(r.width.roundToInt().coerceAtLeast(0), r.height.roundToInt().coerceAtLeast(0)))
                        layout(constraints.maxWidth, constraints.maxHeight) { picture.place(r.left.roundToInt(), r.top.roundToInt()) }
                    }
                    .graphicsLayer {
                        val pad = start()
                        val m = moved().coerceIn(0f, 1f)
                        val round = if (pad.cover == pad.bounds) pad.corner else pad.cover.height / 2
                        shape = RoundedCornerShape((round * (1f - m)).coerceAtLeast(0f))
                        clip = true
                    },
                contentAlignment = Alignment.Center
            ) {
                // Cropped from a little above the middle, where covers keep their faces
                if (image != null) Image(image, transfer.title, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alignment = BiasAlignment(0f, -0.35f))
                else Image(painterResource(R.drawable.ic_prism_cat_logo), null, Modifier.fillMaxSize(0.6f), colorFilter = ColorFilter.tint(Color.White))
            }
        }
        // The cover, cut to the shape of the screen, is not a place to stay: black once the flight is over
        val waiting by remember(transfer.startedAt) { derivedStateOf { elapsed() > ARRIVE_MS } }
        if (waiting) {
            Box(
                Modifier.fillMaxSize()
                    .graphicsLayer { alpha = ((elapsed() - ARRIVE_MS) / VEIL_MS.toFloat()).coerceIn(0f, 1f) }
                    .background(PrismColors.PureBlack)
            )
            CatLoader({ (elapsed() - ARRIVE_MS - VEIL_MS).coerceAtLeast(0L) / 1000f })
        }
        // Darkens the foot of the picture for the name to be read
        Box(
            Modifier.fillMaxSize()
                .graphicsLayer { alpha = moved().coerceIn(0f, 1f) }
                .background(Brush.verticalGradient(0.6f to Color.Transparent, 1f to Color(0xC0000000)))
        )
        // Its name: from where the piece wrote it to the foot of the screen
        Row(
            Modifier
                .layout { measurable, constraints ->
                    val name = measurable.measure(constraints.copy(minWidth = 0, minHeight = 0, maxWidth = (constraints.maxWidth - 48.dp.roundToPx()).coerceAtLeast(0)))
                    val pad = start()
                    val m = moved()
                    val end = Offset(whole.center.x, whole.bottom - 36.dp.toPx() - name.height / 2f)
                    val from = pad.title?.center ?: pad.bounds.center
                    val at = lerp(from, end, m)
                    layout(constraints.maxWidth, constraints.maxHeight) {
                        name.place((at.x - name.width / 2f).roundToInt(), (at.y - name.height / 2f).roundToInt())
                    }
                }
                .graphicsLayer {
                    val pad = start()
                    val m = moved().coerceIn(0f, 1f)
                    val small = 14f / 19f
                    scaleX = small + (1f - small) * m
                    scaleY = scaleX
                    // A piece without a name brings it in on the way
                    alpha = if (pad.title != null) 1f else m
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
        transfer.code?.let { AcceptedCode(it, ::elapsed, Modifier.align(Alignment.Center)) }
    }
}
