package com.prismhub.app.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import kotlin.math.PI
import kotlin.math.sin

/**
 * The intro easter egg's little white Android: drawn with shapes so it can move.
 * [wave] counts arm waves (0..3): the right arm rises, waves and lowers again,
 * the body bobs, and it blinks once halfway through.
 */
@Composable
fun WavingAndroid(wave: Float, modifier: Modifier = Modifier) {
    val white = Color.White
    val eye = Color(0xFF0B0B12)
    Canvas(modifier) {
        val w = size.width
        val cx = w * 0.5f
        val bob = sin(wave * 2f * PI.toFloat()) * w * 0.02f
        // Soft halo so it reads on the dark hero
        drawCircle(
            Brush.radialGradient(listOf(Color(0x33FFFFFF), Color(0x00FFFFFF)), center = Offset(cx, w * 0.62f), radius = w * 0.75f),
            radius = w * 0.75f, center = Offset(cx, w * 0.62f)
        )
        translate(top = bob) {
            val hy = w * 0.40f
            val r = w * 0.30f
            // Antennas
            val stroke = w * 0.032f
            drawLine(white, Offset(cx - w * 0.14f, hy - r * 0.78f), Offset(cx - w * 0.22f, hy - r * 1.18f), stroke, StrokeCap.Round)
            drawLine(white, Offset(cx + w * 0.14f, hy - r * 0.78f), Offset(cx + w * 0.22f, hy - r * 1.18f), stroke, StrokeCap.Round)
            // Head: top half of a circle
            drawArc(white, 180f, 180f, useCenter = true, topLeft = Offset(cx - r, hy - r), size = Size(r * 2, r * 2))
            // Eyes, with one blink halfway through the waving
            val blink = (1f - kotlin.math.abs(wave - 1.5f) / 0.12f).coerceIn(0f, 1f)
            val eyeR = w * 0.03f
            listOf(-1f, 1f).forEach { side ->
                val c = Offset(cx + side * w * 0.12f, hy - r * 0.45f)
                drawOval(eye, topLeft = Offset(c.x - eyeR, c.y - eyeR * (1f - blink * 0.9f)),
                    size = Size(eyeR * 2, eyeR * 2 * (1f - blink * 0.9f)))
            }
            // Body: square top, round bottom
            val bodyTop = hy + w * 0.035f
            val bodyH = w * 0.48f
            val body = Path().apply {
                addRoundRect(
                    RoundRect(
                        Rect(cx - r, bodyTop, cx + r, bodyTop + bodyH),
                        topLeft = CornerRadius.Zero, topRight = CornerRadius.Zero,
                        bottomLeft = CornerRadius(w * 0.09f), bottomRight = CornerRadius(w * 0.09f)
                    )
                )
            }
            drawPath(body, white)
            // Legs
            val legW = w * 0.11f
            listOf(-1f, 1f).forEach { side ->
                drawRoundRect(white, topLeft = Offset(cx + side * w * 0.13f - legW / 2, bodyTop + bodyH - w * 0.04f),
                    size = Size(legW, w * 0.2f), cornerRadius = CornerRadius(legW / 2))
            }
            // Arms: the left hangs, the right rises and waves around the shoulder
            val armW = w * 0.11f
            val armH = w * 0.36f
            val gap = w * 0.035f
            drawRoundRect(white, topLeft = Offset(cx - r - gap - armW, bodyTop + w * 0.03f),
                size = Size(armW, armH), cornerRadius = CornerRadius(armW / 2))
            val lift = when {
                wave < 0.35f -> wave / 0.35f
                wave > 2.65f -> ((3f - wave) / 0.35f).coerceAtLeast(0f)
                else -> 1f
            }.let { it * it * (3f - 2f * it) }
            val swing = sin(wave * 2f * PI.toFloat()) * 24f * lift
            val pivot = Offset(cx + r + gap + armW / 2, bodyTop + w * 0.03f + armW / 2)
            rotate(degrees = -lift * 150f + swing, pivot = pivot) {
                drawRoundRect(white, topLeft = Offset(pivot.x - armW / 2, pivot.y - armW / 2),
                    size = Size(armW, armH), cornerRadius = CornerRadius(armW / 2))
            }
        }
    }
}
