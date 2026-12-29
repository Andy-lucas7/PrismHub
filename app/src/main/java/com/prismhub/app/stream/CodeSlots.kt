package com.prismhub.app.stream

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FloatSpringSpec
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.keyframes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import androidx.compose.material.icons.Icons as MIcons

private const val LEN = 6
private val SLOT_W = 46.dp
private val SLOT_H = 58.dp
private val GAP = 7.dp
/** Wider in the middle: the code reads three by three. */
private val MIDDLE = 14.dp
private val WIDTH = SLOT_W * LEN + GAP * (LEN - 1) + MIDDLE
private val DANGER = Color(0xFFFF6B6B)

// The same times as the PC's `ui/code.rs`.
private const val CASCADE_MS = 30L
private const val HOLD_MS = 180L
private const val SHAKE_MS = 280
private const val MERGE_MS = 340
private const val CHECK_AT_MS = 220L
private const val BADGE_FADE_AT_MS = 650L
private const val BADGE_MS = 900L
private val MergeEasing = CubicBezierEasing(0.4f, 0f, 0.2f, 1f)
private val CheckSpring = FloatSpringSpec(PrismMotion.TactileFloatSpring.dampingRatio, PrismMotion.TactileFloatSpring.stiffness)

/**
 * The pairing code with the movement of React Bits' `CodeSlots`, as the PC's field has it: each
 * character rises on a spring in turn, and a wrong try shakes them red and drops them from right
 * to left.
 */
@Composable
internal fun CodeSlots(code: String, tries: Int, modifier: Modifier = Modifier) {
    var shown by remember { mutableStateOf("") }
    var bad by remember { mutableStateOf(false) }
    val ink = remember { List(LEN) { Animatable(0f) } }
    val shake = remember { Animatable(0f) }

    LaunchedEffect(code, tries) {
        val refused = shown == code && tries > 0
        if (shown.isNotEmpty() && (refused || shown != code)) {
            bad = refused
            coroutineScope {
                if (refused) launch {
                    shake.animateTo(0f, keyframes {
                        durationMillis = SHAKE_MS
                        0f at 0 using LinearEasing
                        -5f at 56
                        3.8f at 112
                        -2.5f at 168
                        1.1f at 224
                    })
                }
                for (i in LEN - 1 downTo 0) launch {
                    delay((if (refused) HOLD_MS else 0L) + (LEN - 1 - i) * CASCADE_MS)
                    ink[i].animateTo(0f, PrismMotion.TactileFloatSpring)
                }
            }
            bad = false
        }
        shown = code
        coroutineScope {
            for (i in 0 until LEN) launch {
                delay(i * CASCADE_MS)
                ink[i].animateTo(1f, PrismMotion.TactileFloatSpring)
            }
        }
    }
    val density = LocalDensity.current
    Slots(
        shown, bad, ink = { ink[it].value }, merge = { 0f }, check = { 0f },
        shake = { with(density) { shake.value.dp.toPx() } }, label = code.toList().joinToString(" "), modifier = modifier
    )
}

/**
 * The accepted code: the places merge into a check and fade. A function of [elapsed] alone, so the
 * hub and then the player draw the same instant of it while the PC is already connecting.
 */
@Composable
internal fun AcceptedCode(code: String, elapsed: () -> Long, modifier: Modifier = Modifier) {
    Slots(
        code, bad = false, ink = { 1f },
        merge = { MergeEasing.transform((elapsed() / MERGE_MS.toFloat()).coerceIn(0f, 1f)) },
        check = { CheckSpring.getValueFromNanos((elapsed() - CHECK_AT_MS).coerceAtLeast(0L) * 1_000_000L, 0f, 1f, 0f) },
        shake = { 0f }, label = "Conectado",
        modifier = modifier
            .graphicsLayer {
                alpha = 1f - ((elapsed() - BADGE_FADE_AT_MS) / (BADGE_MS - BADGE_FADE_AT_MS).toFloat()).coerceIn(0f, 1f)
            }
            // A dark base as it merges: the check must read over a bright cover.
            .drawBehind {
                val m = MergeEasing.transform((elapsed() / MERGE_MS.toFloat()).coerceIn(0f, 1f))
                drawRoundRect(Color(0xFF15161D), cornerRadius = CornerRadius(12.dp.toPx()), alpha = 0.8f * m)
            }
    )
}

/** All the values are read only while drawing: a frame never recomposes. */
@Composable
private fun Slots(
    shown: String, bad: Boolean, ink: (Int) -> Float, merge: () -> Float, check: () -> Float,
    shake: () -> Float, label: String, modifier: Modifier
) {
    Box(
        modifier
            .size(WIDTH, SLOT_H)
            .graphicsLayer { translationX = shake() }
            .clearAndSetSemantics { contentDescription = label }
    ) {
        Canvas(Modifier.size(WIDTH, SLOT_H)) {
            val m = merge()
            val w = SLOT_W.toPx()
            val wide = size.width / LEN
            val radius = CornerRadius(12.dp.toPx())
            val cells = 1f - ((m - 0.52f) / 0.48f).coerceIn(0f, 1f)
            val fill = if (bad) DANGER.copy(alpha = 0.14f) else Color(0x1FFFFFFF)
            // As they merge the places grow until they touch.
            for (i in 0 until LEN) {
                val apart = (i * (w + GAP.toPx()) + if (i >= 3) MIDDLE.toPx() else 0f)
                val at = Offset(apart + (i * wide - apart) * m, 0f)
                val one = Size(w + (wide - w) * m, size.height)
                drawRoundRect(fill, at, one, radius, alpha = cells)
                if (bad) drawRoundRect(DANGER, at, one, radius, style = Stroke(1.dp.toPx()), alpha = cells)
            }
            if (m > 0f) {
                drawRoundRect(Color.White, cornerRadius = radius, alpha = 0.14f * m)
                drawRoundRect(Color.White, cornerRadius = radius, style = Stroke(1.dp.toPx()), alpha = 0.5f * m)
            }
        }
        shown.forEachIndexed { i, ch ->
            val x = (SLOT_W + GAP) * i + if (i >= 3) MIDDLE else 0.dp
            Box(
                Modifier.offset(x = x).size(SLOT_W, SLOT_H).graphicsLayer {
                    // They sink and fade one after the other under the merged surface.
                    val lag = 0.28f * i / (LEN - 1)
                    val drop = ((merge() - lag) / (1f - lag)).coerceIn(0f, 1f)
                    // Unclamped: the spring takes the character a little past its place and back.
                    translationY = (1f - ink(i)) * size.height * 0.2f + drop * size.height * 0.36f
                    alpha = ink(i).coerceIn(0f, 1f) * (1f - (drop / 0.6f).coerceAtMost(1f))
                },
                contentAlignment = Alignment.Center
            ) {
                Text(
                    "$ch", color = if (bad) lerp(DANGER, Color.White, 0.2f) else PrismColors.PureWhite,
                    fontFamily = PrismFonts.JetBrainsMono, fontWeight = FontWeight.Bold, fontSize = 28.sp
                )
            }
        }
        Icon(
            MIcons.Rounded.Check, null, tint = PrismColors.PureWhite,
            modifier = Modifier.align(Alignment.Center).size(30.dp).graphicsLayer {
                val c = check()
                alpha = c.coerceIn(0f, 1f)
                translationY = (1f - c) * 6.dp.toPx()
                scaleX = 0.85f + 0.15f * c.coerceAtLeast(0f)
                scaleY = scaleX
            }
        )
    }
}
