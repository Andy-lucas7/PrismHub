package com.prismhub.app.ui.components

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.input.InputManager
import android.os.BatteryManager
import android.view.InputDevice
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameMillis
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes
import kotlinx.coroutines.delay
import kotlin.math.PI
import kotlin.math.roundToInt
import kotlin.math.sin

private data class BatteryReading(val percent: Int, val charging: Boolean)

private val PillGray = Color(0xFF8E8E93)
private val InkOnGray = Color(0xFF3A3A3A)
private val TwoPi = (2 * PI).toFloat()
private val WaveLow = Color(0xFFFF3B47)
private val WaveCharging = Color(0xFF2EF2C0)

/**
 * Battery of the connected controller (polled every 60 s) or, when it reports none, of the
 * phone (battery broadcast). A small grey pill filled by two white waves up to the level, with
 * the number in the middle: black over the wave, dark grey over the pill.
 *
 * One small Canvas; the wave moves at ~30 fps only while the app is resumed (still in power
 * saving / reduced motion), and only that Canvas redraws.
 */
@Composable
fun BatteryPill(modifier: Modifier = Modifier) {
    val ctx = LocalContext.current
    var phone by remember { mutableStateOf<BatteryReading?>(null) }
    var pad by remember { mutableStateOf<BatteryReading?>(null) }

    DisposableEffect(ctx) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context?, i: Intent?) { phone = i?.let(::readPhone) ?: phone }
        }
        // Sticky: returns the current state at once
        val sticky = ctx.registerReceiver(receiver, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        sticky?.let { phone = readPhone(it) }
        onDispose { runCatching { ctx.unregisterReceiver(receiver) } }
    }

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(ctx) {
        val im = ctx.getSystemService(InputManager::class.java) ?: return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                pad = readController(im)
                delay(60_000L)
            }
        }
    }

    val reading = pad ?: phone ?: return
    val reducedMotion = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }
    val phase = remember { mutableFloatStateOf(0f) }
    LaunchedEffect(reading.charging, reducedMotion) {
        if (reducedMotion) return@LaunchedEffect
        val speed = if (reading.charging) 3.2f else 1.6f // rad/s
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var last = withFrameMillis { it }
            while (true) {
                // 30 steps a second, each on a screen refresh: a bare delay lands between refreshes and
                // the steps reach the screen 33 or 42 ms apart
                delay(25L)
                withFrameMillis { now ->
                    // Ten turns: the one period all three speeds below (1, 1.3 and 0.9) share, so it never jumps
                    phase.floatValue = (phase.floatValue + (now - last) / 1000f * speed) % (TwoPi * 10f)
                    last = now
                }
            }
        }
    }

    val measurer = rememberTextMeasurer(cacheSize = 4)
    val label = "${reading.percent}"
    val layout = remember(label) {
        measurer.measure(
            label,
            TextStyle(fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Bold, fontSize = 11.sp)
        )
    }
    val back = remember { Path() }
    val front = remember { Path() }
    val level = reading.percent / 100f
    // Charging (aqua green with a soft glow) wins over low battery (red at 15% or less)
    val waveColor by animateColorAsState(
        when {
            reading.charging -> WaveCharging
            reading.percent <= 15 -> WaveLow
            else -> Color.White
        },
        animationSpec = tween(400),
        label = "BatteryWave"
    )
    val glow by animateColorAsState(
        if (reading.charging) WaveCharging else Color.Transparent,
        animationSpec = tween(400),
        label = "BatteryGlow"
    )

    val haloPaint = remember { android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG) }
    val haloBlur = with(LocalDensity.current) { 5.dp.toPx() }
    remember(haloBlur) {
        haloPaint.also { it.maskFilter = android.graphics.BlurMaskFilter(haloBlur, android.graphics.BlurMaskFilter.Blur.NORMAL) }
    }

    Canvas(
        modifier = modifier
            // A layer of its own: the wave redraws these few pixels, never the display list of the whole hub
            .graphicsLayer()
            .size(width = 40.dp, height = 20.dp)
            .drawBehind {
                if (glow.alpha <= 0.01f) return@drawBehind
                // A tight halo that hugs the capsule: the pill's own shape, ~2dp larger,
                // softened by a small blur, gently pulsing between ~30% and ~50%
                val pulse = 0.4f + 0.1f * sin(phase.floatValue * 0.9f)
                val grow = 2.dp.toPx()
                val radius = size.height / 2f + grow
                drawIntoCanvas { canvas ->
                    haloPaint.color = glow.copy(alpha = glow.alpha * pulse).toArgb()
                    canvas.nativeCanvas.drawRoundRect(
                        -grow, -grow, size.width + grow, size.height + grow, radius, radius, haloPaint
                    )
                }
            }
            .clip(PrismShapes.Pill)
    ) {
        val w = size.width
        val h = size.height
        val p = phase.floatValue // read in draw: only this Canvas redraws
        val amp = h * 0.07f
        val top = (h * (1f - level)).coerceIn(-amp, h)
        fun wave(path: Path, shift: Float, a: Float, cycles: Float) {
            path.reset()
            path.moveTo(0f, h)
            var x = 0f
            val step = 2f
            while (x <= w) {
                path.lineTo(x, top + a * sin(x / w * TwoPi * cycles + shift))
                x += step
            }
            path.lineTo(w, top + a * sin(TwoPi * cycles + shift))
            path.lineTo(w, h)
            path.close()
        }
        wave(back, p * 1.3f + 1.7f, amp * 1.25f, 1.2f)
        wave(front, p, amp, 0.9f)

        drawRect(PillGray)
        drawPath(back, waveColor.copy(alpha = 0.6f))
        drawPath(front, waveColor)

        val origin = Offset((w - layout.size.width) / 2f, (h - layout.size.height) / 2f)
        clipPath(front, ClipOp.Difference) { drawText(layout, color = InkOnGray, topLeft = origin) }
        clipPath(front, ClipOp.Intersect) { drawText(layout, color = Color.Black, topLeft = origin) }
    }
}

private fun readPhone(i: Intent): BatteryReading? {
    val lvl = i.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
    val scale = i.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
    if (lvl < 0 || scale <= 0) return null
    val status = i.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
    val charging = status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL
    return BatteryReading((lvl * 100f / scale).roundToInt().coerceIn(0, 100), charging)
}

private fun readController(im: InputManager): BatteryReading? {
    for (id in im.inputDeviceIds) {
        val dev = im.getInputDevice(id) ?: continue
        if (dev.isVirtual) continue
        val gamepad = (dev.sources and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
            (dev.sources and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
        if (!gamepad) continue
        val state = runCatching { dev.batteryState }.getOrNull() ?: continue
        if (!state.isPresent) continue
        val cap = state.capacity
        if (cap.isNaN() || cap < 0f) continue
        val charging = state.status == android.hardware.BatteryState.STATUS_CHARGING ||
            state.status == android.hardware.BatteryState.STATUS_FULL
        return BatteryReading((cap * 100f).roundToInt().coerceIn(0, 100), charging)
    }
    return null
}
