package com.prismhub.app.ui.components

import androidx.compose.foundation.layout.offset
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
    size: androidx.compose.ui.unit.Dp = 28.dp,
    /** Coloured tile behind the logo: only in the Consoles tab; elsewhere just the white logo. */
    tile: Boolean = false
) {
    if (!tile) {
        // White logo with a faint dark copy under it, so it reads on bright covers too
        Box(modifier.size(size * 0.86f)) {
            ConsoleVectorIcon(
                platform = platform,
                modifier = Modifier.matchParentSize().offset(y = 1.dp).graphicsLayer { alpha = 0.45f },
                tint = Color.Black
            )
            ConsoleVectorIcon(platform = platform, modifier = Modifier.matchParentSize(), tint = Color.White)
        }
        return
    }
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
                // The Switch emblem: outlined left Joy-Con with its dot on top, solid right
                // Joy-Con with its dot cut out at the bottom (Switch 2 adds the "2")
                val two = platform == ConsolePlatform.SWITCH_2
                val sc = if (two) 0.78f else 1f
                val ox = if (two) -0.06f else 0f
                fun X(v: Float) = w * (0.5f + ox + (v - 0.5f) * sc)
                fun Y(v: Float) = h * (0.5f + (v - 0.5f) * sc)
                val pw = 0.36f; val gap = 0.06f; val top = 0.08f; val bot = 0.92f
                val lx = 0.5f - gap / 2 - pw; val rx = 0.5f + gap / 2
                val rad = w * sc * pw * 0.55f
                val sw = w * sc * 0.075f
                drawRoundRect(tint, Offset(X(lx) + sw / 2, Y(top) + sw / 2), Size(w * sc * pw - sw, h * sc * (bot - top) - sw),
                    CornerRadius(rad, rad), style = Stroke(sw))
                drawCircle(tint, w * sc * 0.075f, Offset(X(lx + pw * 0.5f), Y(0.30f)))
                drawRoundRect(tint, Offset(X(rx), Y(top)), Size(w * sc * pw, h * sc * (bot - top)), CornerRadius(rad, rad))
                drawCircle(tint, w * sc * 0.085f, Offset(X(rx + pw * 0.5f), Y(0.58f)), blendMode = cut)
                if (two) {
                    // "2" drawn from strokes, to the right of the emblem
                    val p2 = Path().apply {
                        moveTo(w * 0.80f, h * 0.40f)
                        cubicTo(w * 0.80f, h * 0.30f, w * 0.97f, h * 0.30f, w * 0.97f, h * 0.41f)
                        cubicTo(w * 0.97f, h * 0.50f, w * 0.86f, h * 0.56f, w * 0.80f, h * 0.66f)
                        lineTo(w * 0.98f, h * 0.66f)
                    }
                    drawPath(p2, tint, style = Stroke(w * 0.065f, cap = StrokeCap.Round, join = androidx.compose.ui.graphics.StrokeJoin.Round))
                }
            }
            ConsolePlatform.PS2, ConsolePlatform.PS3, ConsolePlatform.PS4 -> {
                // The PlayStation symbol: a standing P with a flat S lying in front of it,
                // and the generation number beside it
                val sc = 0.80f
                fun X(v: Float) = w * (0.02f + v * sc)
                fun Y(v: Float) = h * (0.08f + v * sc)
                // P: tall stem leaning slightly, bowl on top
                val pShape = Path().apply {
                    moveTo(X(0.36f), Y(0.02f))
                    lineTo(X(0.50f), Y(0.06f))
                    cubicTo(X(0.80f), Y(0.12f), X(0.88f), Y(0.34f), X(0.70f), Y(0.44f))
                    cubicTo(X(0.64f), Y(0.47f), X(0.58f), Y(0.46f), X(0.54f), Y(0.44f))
                    lineTo(X(0.54f), Y(0.30f))
                    cubicTo(X(0.62f), Y(0.33f), X(0.66f), Y(0.26f), X(0.60f), Y(0.20f))
                    cubicTo(X(0.57f), Y(0.17f), X(0.52f), Y(0.16f), X(0.50f), Y(0.16f))
                    lineTo(X(0.50f), Y(0.86f))
                    lineTo(X(0.36f), Y(0.81f))
                    close()
                }
                drawPath(pShape, tint)
                // S lying flat: two sweeps in perspective, crossing under the P
                val sShape = Path().apply {
                    moveTo(X(0.30f), Y(0.62f))
                    cubicTo(X(0.10f), Y(0.68f), X(0.00f), Y(0.74f), X(0.14f), Y(0.78f))
                    lineTo(X(0.34f), Y(0.82f))
                    lineTo(X(0.34f), Y(0.74f))
                    lineTo(X(0.20f), Y(0.73f))
                    cubicTo(X(0.18f), Y(0.71f), X(0.24f), Y(0.69f), X(0.30f), Y(0.68f))
                    close()
                    moveTo(X(0.56f), Y(0.56f))
                    cubicTo(X(0.80f), Y(0.50f), X(1.02f), Y(0.56f), X(0.92f), Y(0.66f))
                    cubicTo(X(0.86f), Y(0.72f), X(0.68f), Y(0.78f), X(0.56f), Y(0.82f))
                    lineTo(X(0.56f), Y(0.73f))
                    cubicTo(X(0.66f), Y(0.70f), X(0.82f), Y(0.66f), X(0.78f), Y(0.62f))
                    cubicTo(X(0.74f), Y(0.60f), X(0.62f), Y(0.62f), X(0.56f), Y(0.64f))
                    close()
                }
                drawPath(sShape, tint)
                // Generation number, top right, drawn from strokes
                val nw = w * 0.06f
                val st = Stroke(nw, cap = StrokeCap.Round, join = androidx.compose.ui.graphics.StrokeJoin.Round)
                val l = w * 0.80f; val r2 = w * 0.96f; val t = h * 0.06f; val b = h * 0.34f; val m = (t + b) / 2
                val num = Path().apply {
                    when (platform) {
                        ConsolePlatform.PS2 -> {
                            moveTo(l, t + (b - t) * 0.22f)
                            cubicTo(l, t - (b - t) * 0.05f, r2, t - (b - t) * 0.05f, r2, t + (b - t) * 0.25f)
                            cubicTo(r2, t + (b - t) * 0.5f, l + (r2 - l) * 0.2f, t + (b - t) * 0.7f, l, b)
                            lineTo(r2, b)
                        }
                        ConsolePlatform.PS3 -> {
                            moveTo(l, t); lineTo(r2, t); lineTo(l + (r2 - l) * 0.4f, m)
                            cubicTo(r2 + (r2 - l) * 0.2f, m, r2 + (r2 - l) * 0.1f, b + (b - t) * 0.05f, l, b - (b - t) * 0.08f)
                        }
                        else -> {
                            moveTo(l + (r2 - l) * 0.7f, b); lineTo(l + (r2 - l) * 0.7f, t)
                            lineTo(l, t + (b - t) * 0.68f); lineTo(r2, t + (b - t) * 0.68f)
                        }
                    }
                }
                drawPath(num, tint, style = st)
            }
            ConsolePlatform.PC -> {
                // The Windows logo: four panes
                val g = 0.06f; val side = (0.84f - g) / 2; val o = 0.08f
                for (cx in 0..1) for (cy in 0..1) {
                    drawRect(tint, Offset(w * (o + cx * (side + g)), h * (o + cy * (side + g))), Size(w * side, h * side))
                }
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
            text = platform.subtitle.replace(" · ", ", "),
            color = Color(0xB3FFFFFF),
            fontFamily = PrismFonts.Inter,
            fontSize = 11.sp,
            maxLines = 2,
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
