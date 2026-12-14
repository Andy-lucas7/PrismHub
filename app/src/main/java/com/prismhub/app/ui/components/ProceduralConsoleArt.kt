package com.prismhub.app.ui.components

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
    Canvas(modifier = modifier) {
        val w = size.width
        val h = size.height
        val stroke = Stroke(width = (minOf(w, h) * 0.085f).coerceAtLeast(1.8f), cap = StrokeCap.Round)

        when (platform) {
            ConsolePlatform.SWITCH_1, ConsolePlatform.SWITCH_2 -> {
                // Split Joy-Con silhouette
                val padW = w * 0.34f
                val padH = h * 0.72f
                val topY = h * 0.14f
                drawRoundRect(
                    color = tint,
                    topLeft = Offset(w * 0.12f, topY),
                    size = Size(padW, padH),
                    cornerRadius = CornerRadius(padW * 0.45f, padW * 0.45f),
                    style = stroke
                )
                drawRoundRect(
                    color = tint,
                    topLeft = Offset(w * 0.54f, topY),
                    size = Size(padW, padH),
                    cornerRadius = CornerRadius(padW * 0.45f, padW * 0.45f),
                    style = stroke
                )
                drawCircle(color = tint, radius = w * 0.065f, center = Offset(w * 0.29f, h * 0.36f))
                drawCircle(color = tint, radius = w * 0.065f, center = Offset(w * 0.71f, h * 0.62f))
                if (platform == ConsolePlatform.SWITCH_2) {
                    drawCircle(color = platform.accentAlt, radius = w * 0.08f, center = Offset(w * 0.86f, h * 0.18f))
                }
            }
            ConsolePlatform.PC -> {
                // Crisp monitor + stand
                drawRoundRect(
                    color = tint,
                    topLeft = Offset(w * 0.10f, h * 0.16f),
                    size = Size(w * 0.80f, h * 0.54f),
                    cornerRadius = CornerRadius(w * 0.09f, w * 0.09f),
                    style = stroke
                )
                drawLine(tint, Offset(w * 0.50f, h * 0.70f), Offset(w * 0.50f, h * 0.84f), strokeWidth = stroke.width)
                drawLine(tint, Offset(w * 0.30f, h * 0.84f), Offset(w * 0.70f, h * 0.84f), strokeWidth = stroke.width)
                drawLine(tint.copy(alpha = 0.75f), Offset(w * 0.50f, h * 0.26f), Offset(w * 0.50f, h * 0.60f), strokeWidth = stroke.width * 0.7f)
                drawLine(tint.copy(alpha = 0.75f), Offset(w * 0.24f, h * 0.43f), Offset(w * 0.76f, h * 0.43f), strokeWidth = stroke.width * 0.7f)
            }
            ConsolePlatform.PS3, ConsolePlatform.PS4, ConsolePlatform.PS2 -> {
                // PlayStation gamepad silhouette
                val p = Path().apply {
                    moveTo(w * 0.22f, h * 0.34f)
                    lineTo(w * 0.78f, h * 0.34f)
                    quadraticTo(w * 0.90f, h * 0.34f, w * 0.88f, h * 0.66f)
                    quadraticTo(w * 0.84f, h * 0.80f, w * 0.72f, h * 0.68f)
                    lineTo(w * 0.64f, h * 0.58f)
                    lineTo(w * 0.36f, h * 0.58f)
                    lineTo(w * 0.28f, h * 0.68f)
                    quadraticTo(w * 0.16f, h * 0.80f, w * 0.12f, h * 0.66f)
                    quadraticTo(w * 0.10f, h * 0.34f, w * 0.22f, h * 0.34f)
                    close()
                }
                drawPath(p, color = tint, style = stroke)
                drawCircle(tint, radius = w * 0.055f, center = Offset(w * 0.38f, h * 0.48f))
                drawCircle(tint, radius = w * 0.055f, center = Offset(w * 0.62f, h * 0.48f))
            }
            ConsolePlatform.RETRO -> {
                // Classic handheld frame with D-Pad & A/B buttons
                drawRoundRect(
                    color = tint,
                    topLeft = Offset(w * 0.18f, h * 0.10f),
                    size = Size(w * 0.64f, h * 0.80f),
                    cornerRadius = CornerRadius(w * 0.12f, w * 0.12f),
                    style = stroke
                )
                drawRoundRect(
                    color = tint.copy(alpha = 0.8f),
                    topLeft = Offset(w * 0.28f, h * 0.20f),
                    size = Size(w * 0.44f, h * 0.28f),
                    cornerRadius = CornerRadius(w * 0.04f, w * 0.04f),
                    style = Stroke(width = stroke.width * 0.75f)
                )
                drawLine(tint, Offset(w * 0.34f, h * 0.60f), Offset(w * 0.34f, h * 0.74f), strokeWidth = stroke.width * 0.8f)
                drawLine(tint, Offset(w * 0.27f, h * 0.67f), Offset(w * 0.41f, h * 0.67f), strokeWidth = stroke.width * 0.8f)
                drawCircle(tint, radius = w * 0.045f, center = Offset(w * 0.67f, h * 0.63f))
                drawCircle(tint, radius = w * 0.045f, center = Offset(w * 0.59f, h * 0.71f))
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
            // Only the first descriptor: the full line never fits and ended in a dangling "·"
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
            } + if (emulatorCount == 0) "" else " · $emulatorCount ${if (emulatorCount == 1) "emulador" else "emuladores"}",
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.Inter,
            fontWeight = FontWeight.Medium,
            fontSize = 10.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}
