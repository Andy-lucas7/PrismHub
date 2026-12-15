package com.prismhub.app.ui.components

import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.ui.draw.clip
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts

/** Platform identity colours (used for platform icons, badges and platform buttons). */
val ConsolePlatform.accent: Color get() = Color(accentPrimary)
val ConsolePlatform.accentAlt: Color get() = Color(accentSecondary)

/**
 * Platform badge: rounded square in the platform colour with its white glyph.
 * Used on cards, chips, the console grid and the add/edit sheet.
 */
@Composable
fun ConsolePlatformBadge(
    platform: ConsolePlatform,
    modifier: Modifier = Modifier,
    size: androidx.compose.ui.unit.Dp = 28.dp
) {
    Box(
        modifier = modifier
            .size(size)
            .clip(androidx.compose.foundation.shape.RoundedCornerShape(size * 0.3f))
            .background(
                Brush.linearGradient(listOf(platform.accent, platform.accentAlt.copy(alpha = 0.85f)))
            ),
        contentAlignment = Alignment.Center
    ) {
        ConsoleVectorIcon(platform = platform, modifier = Modifier.size(size * 0.62f), tint = Color.White)
    }
}

@Composable
fun ConsoleVectorIcon(
    platform: ConsolePlatform,
    modifier: Modifier = Modifier,
    tint: Color = PrismColors.PureWhite
) {
    // Solid white silhouettes of each console's hardware, details cut out (one offscreen
    // layer, only for this small icon)
    Canvas(modifier = modifier.graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }) {
        val w = size.width
        val h = size.height
        val cut = androidx.compose.ui.graphics.BlendMode.Clear
        fun r(x: Float, y: Float, rw: Float, rh: Float, rad: Float, blend: androidx.compose.ui.graphics.BlendMode = androidx.compose.ui.graphics.BlendMode.SrcOver) =
            drawRoundRect(tint, Offset(w * x, h * y), Size(w * rw, h * rh), CornerRadius(w * rad, w * rad), blendMode = blend)
        fun dot(x: Float, y: Float, rad: Float, blend: androidx.compose.ui.graphics.BlendMode = cut) =
            drawCircle(tint, w * rad, Offset(w * x, h * y), blendMode = blend)

        when (platform) {
            ConsolePlatform.SWITCH_1, ConsolePlatform.SWITCH_2 -> {
                val two = platform == ConsolePlatform.SWITCH_2
                val top = if (two) 0.24f else 0.22f
                val hh = if (two) 0.52f else 0.56f
                val jw = if (two) 0.15f else 0.17f
                // Joy-Cons
                r(0.04f, top, jw + 0.06f, hh, 0.09f)
                r(0.96f - jw - 0.06f, top, jw + 0.06f, hh, 0.09f)
                // Tablet body with the screen cut out
                r(0.04f + jw, top, 0.92f - 2 * jw, hh, 0.02f)
                r(0.04f + jw + 0.04f, top + 0.06f, 0.92f - 2 * jw - 0.08f, hh - 0.12f, 0.015f, cut)
                // Gaps between the Joy-Cons and the tablet
                drawLine(tint, Offset(w * (0.04f + jw), h * top), Offset(w * (0.04f + jw), h * (top + hh)), w * 0.022f, blendMode = cut)
                drawLine(tint, Offset(w * (0.96f - jw), h * top), Offset(w * (0.96f - jw), h * (top + hh)), w * 0.022f, blendMode = cut)
                // Sticks and buttons
                dot(0.04f + jw * 0.55f, top + hh * 0.30f, 0.035f)
                dot(0.96f - jw * 0.55f, top + hh * 0.65f, 0.035f)
                if (two) {
                    // Small "2" mark under the console
                    r(0.44f, 0.84f, 0.12f, 0.05f, 0.025f)
                }
            }
            ConsolePlatform.PS2 -> {
                // Standing tower on its stand, with the horizontal ribs
                val sl = Path().apply {
                    moveTo(w * 0.34f, h * 0.06f)
                    lineTo(w * 0.66f, h * 0.06f)
                    lineTo(w * 0.66f, h * 0.84f)
                    lineTo(w * 0.34f, h * 0.84f)
                    close()
                }
                drawPath(sl, tint)
                for (k in 0 until 4) {
                    val y = h * (0.20f + k * 0.07f)
                    drawLine(tint, Offset(w * 0.40f, y), Offset(w * 0.66f, y), w * 0.025f, blendMode = cut)
                }
                drawLine(tint, Offset(w * 0.34f, h * 0.56f), Offset(w * 0.66f, h * 0.56f), w * 0.03f, blendMode = cut)
                r(0.26f, 0.87f, 0.48f, 0.07f, 0.03f)
            }
            ConsolePlatform.PS3 -> {
                // The rounded "fat" body, a disc slot cut across it
                val body = Path().apply {
                    moveTo(w * 0.08f, h * 0.70f)
                    lineTo(w * 0.08f, h * 0.52f)
                    cubicTo(w * 0.08f, h * 0.22f, w * 0.92f, h * 0.22f, w * 0.92f, h * 0.52f)
                    lineTo(w * 0.92f, h * 0.70f)
                    close()
                }
                drawPath(body, tint)
                drawLine(tint, Offset(w * 0.16f, h * 0.56f), Offset(w * 0.84f, h * 0.56f), w * 0.03f, blendMode = cut)
                dot(0.80f, 0.63f, 0.022f)
                r(0.08f, 0.73f, 0.84f, 0.05f, 0.02f)
            }
            ConsolePlatform.PS4 -> {
                // Two slanted slabs with the light bar gap between them
                fun slab(y0: Float, y1: Float) = drawPath(Path().apply {
                    moveTo(w * 0.16f, h * y0)
                    lineTo(w * 0.94f, h * y0)
                    lineTo(w * 0.84f, h * y1)
                    lineTo(w * 0.06f, h * y1)
                    close()
                }, tint)
                slab(0.26f, 0.48f)
                slab(0.54f, 0.74f)
            }
            ConsolePlatform.PC -> {
                // Monitor and stand, screen cut out
                r(0.06f, 0.12f, 0.88f, 0.58f, 0.06f)
                r(0.12f, 0.18f, 0.76f, 0.46f, 0.03f, cut)
                r(0.44f, 0.70f, 0.12f, 0.14f, 0f)
                r(0.26f, 0.83f, 0.48f, 0.07f, 0.035f)
            }
            ConsolePlatform.RETRO -> {
                // Classic handheld: screen, D-pad and A/B cut out of the body
                r(0.20f, 0.06f, 0.60f, 0.88f, 0.08f)
                r(0.27f, 0.13f, 0.46f, 0.34f, 0.03f, cut)
                drawLine(tint, Offset(w * 0.35f, h * 0.58f), Offset(w * 0.35f, h * 0.76f), w * 0.06f, blendMode = cut)
                drawLine(tint, Offset(w * 0.26f, h * 0.67f), Offset(w * 0.44f, h * 0.67f), w * 0.06f, blendMode = cut)
                dot(0.67f, 0.62f, 0.045f)
                dot(0.58f, 0.71f, 0.045f)
            }
        }
    }
}

@Composable
fun ProceduralConsoleBackdrop(
    platform: ConsolePlatform,
    modifier: Modifier = Modifier
) {
    // Carbon base + the platform's own identity colours (Switch red, PlayStation blue...).
    val c1 = platform.accent
    val c2 = platform.accentAlt
    val glowX = 0.78f
    val glowY = 0.25f
    Box(
        modifier = modifier
            .fillMaxSize()
            .background(PrismColors.CarbonBlack)
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val w = size.width
            val h = size.height
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(c1.copy(alpha = 0.42f), Color.Transparent),
                    center = Offset(w * glowX, h * glowY),
                    radius = maxOf(w, h) * 0.8f
                )
            )
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(c2.copy(alpha = 0.24f), Color.Transparent),
                    center = Offset(w * 0.20f, h * 0.78f),
                    radius = maxOf(w, h) * 0.7f
                )
            )

            val facet = Path().apply {
                moveTo(w * 0.56f, 0f)
                lineTo(w, 0f)
                lineTo(w, h * 0.72f)
                lineTo(w * 0.72f, h)
                close()
            }
            drawPath(facet, color = Color.White.copy(alpha = 0.03f))
            drawPath(facet, color = Color.White.copy(alpha = 0.07f), style = Stroke(width = 1.5f))

            drawCircle(
                color = Color.White.copy(alpha = 0.06f),
                radius = minOf(w, h) * 0.42f,
                center = Offset(w * 0.76f, h * 0.38f),
                style = Stroke(width = 1.5f)
            )
        }

        Text(
            text = platform.shortCode,
            color = Color.White.copy(alpha = 0.035f),
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.ExtraBold,
            fontSize = 62.sp,
            letterSpacing = (-2).sp,
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(top = 10.dp, end = 12.dp)
        )

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.Transparent,
                        0.45f to Color(0x55000000),
                        1.0f to Color(0xE8000000)
                    )
                )
        )
    }
}

@Composable
fun ConsoleTitlePlate(
    platform: ConsolePlatform,
    gameCount: Int,
    emulatorCount: Int,
    modifier: Modifier = Modifier
) {
    Column(modifier = modifier) {
        Text(
            text = platform.displayName,
            color = PrismColors.PureWhite,
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.SemiBold,
            fontSize = 19.sp,
            letterSpacing = (-0.4).sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Spacer(Modifier.height(3.dp))
        Text(
            // Only the first descriptor (the full line never fits)
            text = platform.subtitle.substringBefore(" · "),
            color = Color(0xB3FFFFFF),
            fontFamily = PrismFonts.Inter,
            fontSize = 11.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Spacer(Modifier.height(8.dp))
        Text(
            text = when (gameCount) {
                0 -> "Nenhum jogo"
                1 -> "1 jogo"
                else -> "$gameCount jogos"
            } + if (emulatorCount == 0) "" else ", $emulatorCount ${if (emulatorCount == 1) "emulador" else "emuladores"}",
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.Inter,
            fontWeight = FontWeight.Medium,
            fontSize = 10.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}
