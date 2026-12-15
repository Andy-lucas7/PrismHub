package com.prismhub.app.ui.components

import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.graphics.drawscope.rotate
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
    val res = platform.logoRes()
    // A logo that spells the console's name stands on its own: white, no coloured tile
    if (tile && platform.hasWordmark) {
        val box = logoBox(platform, res, height = size * 0.8f, maxWidth = size * 4f)
        ConsoleVectorIcon(platform = platform, modifier = modifier.size(box.first, box.second), tint = Color.White)
        return
    }
    if (!tile) {
        // White logo with a faint dark copy under it, so it reads on bright covers too
        val box = logoBox(platform, res, height = size * 0.86f, maxWidth = size * 3.2f)
        Box(modifier.size(box.first, box.second)) {
            ConsoleVectorIcon(
                platform = platform,
                modifier = Modifier.matchParentSize().offset(y = 1.dp).graphicsLayer { alpha = 0.45f },
                tint = Color.Black
            )
            ConsoleVectorIcon(platform = platform, modifier = Modifier.matchParentSize(), tint = Color.White)
        }
        return
    }
    val inner = logoBox(platform, res, height = size * 0.56f, maxWidth = size * 2.6f)
    Box(
        modifier = modifier
            .height(size)
            .widthIn(min = size)
            .clip(androidx.compose.foundation.shape.RoundedCornerShape(size * 0.3f))
            .background(
                Brush.linearGradient(listOf(platform.accent, platform.accentAlt.copy(alpha = 0.85f)))
            )
            .padding(horizontal = if (inner.first > size * 0.7f) size * 0.22f else 0.dp),
        contentAlignment = Alignment.Center
    ) {
        ConsoleVectorIcon(platform = platform, modifier = Modifier.size(inner.first, inner.second), tint = Color.White)
    }
}

/** The logo includes the console's name (a wordmark), so it needs no coloured tile. */
val ConsolePlatform.hasWordmark: Boolean
    get() = when (this) {
        ConsolePlatform.WII_U, ConsolePlatform.WII, ConsolePlatform.SNES, ConsolePlatform.N3DS,
        ConsolePlatform.GBA, ConsolePlatform.GBC, ConsolePlatform.GB,
        ConsolePlatform.PS2, ConsolePlatform.PS3, ConsolePlatform.PS4, ConsolePlatform.PSP, ConsolePlatform.VITA -> true
        else -> false
    }

/** Official white logos supplied by the user; consoles without one use the drawn icon. */
fun ConsolePlatform.logoRes(): Int? = when (this) {
    ConsolePlatform.SWITCH_1 -> com.prismhub.app.R.drawable.console_logo_switch_1
    ConsolePlatform.SWITCH_2 -> com.prismhub.app.R.drawable.console_logo_switch_2
    ConsolePlatform.WII_U -> com.prismhub.app.R.drawable.console_logo_wii_u
    ConsolePlatform.WII -> com.prismhub.app.R.drawable.console_logo_wii
    ConsolePlatform.GAMECUBE -> com.prismhub.app.R.drawable.console_logo_gamecube
    ConsolePlatform.N64 -> com.prismhub.app.R.drawable.console_logo_n64
    ConsolePlatform.SNES -> com.prismhub.app.R.drawable.console_logo_snes
    ConsolePlatform.N3DS -> com.prismhub.app.R.drawable.console_logo_n3ds
    ConsolePlatform.GBA -> com.prismhub.app.R.drawable.console_logo_gba
    ConsolePlatform.GBC -> com.prismhub.app.R.drawable.console_logo_gbc
    ConsolePlatform.GB -> com.prismhub.app.R.drawable.console_logo_gb
    ConsolePlatform.PS1 -> com.prismhub.app.R.drawable.console_logo_ps1
    ConsolePlatform.PS2 -> com.prismhub.app.R.drawable.console_logo_ps2
    ConsolePlatform.PS3 -> com.prismhub.app.R.drawable.console_logo_ps3
    ConsolePlatform.PS4 -> com.prismhub.app.R.drawable.console_logo_ps4
    ConsolePlatform.PSP -> com.prismhub.app.R.drawable.console_logo_psp
    ConsolePlatform.VITA -> com.prismhub.app.R.drawable.console_logo_vita
    else -> null
}

/** Width and height for a logo of [height], keeping its proportions, no wider than [maxWidth]. */
@Composable
private fun logoBox(
    platform: ConsolePlatform,
    res: Int?,
    height: androidx.compose.ui.unit.Dp,
    maxWidth: androidx.compose.ui.unit.Dp
): Pair<androidx.compose.ui.unit.Dp, androidx.compose.ui.unit.Dp> {
    if (res == null) return height to height
    val painter = androidx.compose.ui.res.painterResource(res)
    val s = painter.intrinsicSize
    val aspect = if (s.height > 0f) s.width / s.height else 1f
    val w = height * aspect
    return if (w <= maxWidth) w to height else maxWidth to (maxWidth / aspect)
}

@Composable
fun ConsoleVectorIcon(
    platform: ConsolePlatform,
    modifier: Modifier = Modifier,
    tint: Color = PrismColors.PureWhite
) {
    val res = platform.logoRes()
    if (res != null) {
        androidx.compose.foundation.Image(
            painter = androidx.compose.ui.res.painterResource(res),
            contentDescription = platform.displayName,
            contentScale = androidx.compose.ui.layout.ContentScale.Fit,
            colorFilter = androidx.compose.ui.graphics.ColorFilter.tint(tint),
            modifier = modifier
        )
        return
    }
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
        // A D-pad cut out of the shape, centred at (x, y), [len] wide
        fun dpad(x: Float, y: Float, len: Float) {
            val t = w * len * 0.34f
            drawRect(tint, Offset(w * x - t / 2, h * y - w * len / 2), Size(t, w * len), blendMode = cut)
            drawRect(tint, Offset(w * x - w * len / 2, h * y - t / 2), Size(w * len, t), blendMode = cut)
        }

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
            ConsolePlatform.PS1, ConsolePlatform.PS2, ConsolePlatform.PS3, ConsolePlatform.PS4 -> {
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
                        ConsolePlatform.PS1 -> {
                            moveTo(l + (r2 - l) * 0.15f, t + (b - t) * 0.2f)
                            lineTo(l + (r2 - l) * 0.6f, t)
                            lineTo(l + (r2 - l) * 0.6f, b)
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
            ConsolePlatform.NES, ConsolePlatform.MASTER_SYSTEM -> {
                // Rectangular pad: D-pad and two buttons (NES adds Select / Start)
                r(0.04f, 0.30f, 0.92f, 0.40f, if (platform == ConsolePlatform.NES) 0.03f else 0.06f)
                dpad(0.22f, 0.50f, 0.18f)
                if (platform == ConsolePlatform.NES) {
                    r(0.38f, 0.54f, 0.08f, 0.04f, 0.02f, cut)
                    r(0.50f, 0.54f, 0.08f, 0.04f, 0.02f, cut)
                    dot(0.70f, 0.54f, 0.055f)
                    dot(0.84f, 0.54f, 0.055f)
                } else {
                    r(0.62f, 0.44f, 0.11f, 0.12f, 0.02f, cut)
                    r(0.78f, 0.44f, 0.11f, 0.12f, 0.02f, cut)
                }
            }
            ConsolePlatform.SNES -> {
                // Dog-bone pad: D-pad and the four-button diamond
                r(0.03f, 0.28f, 0.94f, 0.44f, 0.22f)
                dpad(0.25f, 0.50f, 0.18f)
                dot(0.75f, 0.39f, 0.045f); dot(0.75f, 0.61f, 0.045f)
                dot(0.65f, 0.50f, 0.045f); dot(0.85f, 0.50f, 0.045f)
            }
            ConsolePlatform.N64 -> {
                // Three-prong pad with the analog stick in the middle
                r(0.04f, 0.22f, 0.92f, 0.26f, 0.12f)
                r(0.06f, 0.30f, 0.22f, 0.48f, 0.11f)
                r(0.39f, 0.30f, 0.22f, 0.60f, 0.11f)
                r(0.72f, 0.30f, 0.22f, 0.48f, 0.11f)
                dot(0.50f, 0.46f, 0.065f)
                dpad(0.17f, 0.36f, 0.12f)
                dot(0.80f, 0.33f, 0.03f); dot(0.88f, 0.39f, 0.03f)
            }
            ConsolePlatform.GAMECUBE -> {
                // The cube with its handle and round lid
                drawArc(tint, 200f, 140f, false, Offset(w * 0.28f, h * 0.04f), Size(w * 0.44f, h * 0.30f), style = Stroke(w * 0.07f))
                r(0.12f, 0.20f, 0.76f, 0.70f, 0.10f)
                dot(0.50f, 0.52f, 0.22f)
                dot(0.50f, 0.52f, 0.07f, androidx.compose.ui.graphics.BlendMode.SrcOver)
            }
            ConsolePlatform.WII -> {
                // The Wii Remote standing up
                r(0.37f, 0.04f, 0.26f, 0.92f, 0.11f)
                dpad(0.50f, 0.22f, 0.15f)
                dot(0.50f, 0.42f, 0.05f)
                dot(0.50f, 0.70f, 0.025f); dot(0.50f, 0.80f, 0.025f)
            }
            ConsolePlatform.WII_U -> {
                // GamePad: screen between the sticks
                r(0.02f, 0.22f, 0.96f, 0.56f, 0.14f)
                r(0.25f, 0.30f, 0.50f, 0.40f, 0.02f, cut)
                dot(0.13f, 0.38f, 0.045f); dot(0.87f, 0.38f, 0.045f)
                dpad(0.13f, 0.60f, 0.10f)
                dot(0.87f, 0.60f, 0.03f)
            }
            ConsolePlatform.N3DS, ConsolePlatform.NDS -> {
                // Clamshell, open: two screens (the 3DS's top one is wider)
                val wide = platform == ConsolePlatform.N3DS
                r(0.14f, 0.04f, 0.72f, 0.42f, 0.05f)
                if (wide) r(0.21f, 0.10f, 0.58f, 0.30f, 0.02f, cut) else r(0.30f, 0.10f, 0.40f, 0.30f, 0.02f, cut)
                r(0.14f, 0.50f, 0.72f, 0.44f, 0.05f)
                r(0.32f, 0.56f, 0.36f, 0.30f, 0.02f, cut)
                if (wide) dot(0.23f, 0.62f, 0.035f) else dpad(0.23f, 0.66f, 0.09f)
                dot(0.77f, 0.64f, 0.03f)
            }
            ConsolePlatform.GB, ConsolePlatform.GBC -> {
                // Upright handheld (the original Game Boy keeps its big rounded corner)
                val x0 = if (platform == ConsolePlatform.GB) 0.20f else 0.23f
                val bw = if (platform == ConsolePlatform.GB) 0.60f else 0.54f
                if (platform == ConsolePlatform.GB) {
                    val body = Path().apply {
                        addRoundRect(
                            androidx.compose.ui.geometry.RoundRect(
                                left = w * x0, top = h * 0.04f, right = w * (x0 + bw), bottom = h * 0.96f,
                                topLeftCornerRadius = CornerRadius(w * 0.04f), topRightCornerRadius = CornerRadius(w * 0.04f),
                                bottomLeftCornerRadius = CornerRadius(w * 0.04f), bottomRightCornerRadius = CornerRadius(w * 0.20f)
                            )
                        )
                    }
                    drawPath(body, tint)
                } else {
                    r(x0, 0.04f, bw, 0.92f, 0.08f)
                }
                r(x0 + 0.07f, 0.11f, bw - 0.14f, 0.34f, 0.03f, cut)
                dpad(x0 + 0.15f, 0.66f, 0.15f)
                dot(x0 + bw - 0.12f, 0.62f, 0.045f)
                dot(x0 + bw - 0.22f, 0.70f, 0.045f)
            }
            ConsolePlatform.GBA -> {
                // Wide handheld, screen in the middle
                r(0.02f, 0.24f, 0.96f, 0.52f, 0.22f)
                r(0.29f, 0.32f, 0.42f, 0.36f, 0.02f, cut)
                dpad(0.15f, 0.50f, 0.14f)
                dot(0.80f, 0.54f, 0.04f); dot(0.88f, 0.45f, 0.04f)
            }
            ConsolePlatform.PSP, ConsolePlatform.VITA -> {
                // Long handheld; the Vita adds two sticks
                r(0.01f, 0.30f, 0.98f, 0.40f, 0.19f)
                r(0.22f, 0.35f, 0.56f, 0.30f, 0.015f, cut)
                val vita = platform == ConsolePlatform.VITA
                dpad(0.11f, if (vita) 0.44f else 0.50f, 0.10f)
                val by = if (vita) 0.44f else 0.50f
                dot(0.89f, by - 0.05f, 0.02f); dot(0.89f, by + 0.05f, 0.02f)
                dot(0.85f, by, 0.02f); dot(0.93f, by, 0.02f)
                if (vita) { dot(0.11f, 0.60f, 0.03f); dot(0.89f, 0.60f, 0.03f) }
            }
            ConsolePlatform.DREAMCAST -> {
                // The swirl
                val spiral = Path()
                val cx = w * 0.52f; val cy = h * 0.52f
                val steps = 60
                for (k in 0..steps) {
                    val th = k / steps.toFloat() * (3.3f * Math.PI.toFloat())
                    val rr = w * (0.04f + 0.040f * th)
                    val px = cx + rr * kotlin.math.cos(th)
                    val py = cy - rr * kotlin.math.sin(th)
                    if (k == 0) spiral.moveTo(px, py) else spiral.lineTo(px, py)
                }
                drawPath(spiral, tint, style = Stroke(w * 0.09f, cap = StrokeCap.Round))
            }
            ConsolePlatform.SATURN -> {
                // A ringed planet
                dot(0.50f, 0.50f, 0.24f, androidx.compose.ui.graphics.BlendMode.SrcOver)
                rotate(-20f, pivot = Offset(w * 0.5f, h * 0.5f)) {
                    drawOval(tint, Offset(w * 0.04f, h * 0.38f), Size(w * 0.92f, h * 0.24f), style = Stroke(w * 0.11f), blendMode = cut)
                    drawOval(tint, Offset(w * 0.04f, h * 0.38f), Size(w * 0.92f, h * 0.24f), style = Stroke(w * 0.05f))
                }
            }
            ConsolePlatform.MEGA_DRIVE -> {
                // Curved three-button pad
                val pad = Path().apply {
                    moveTo(w * 0.10f, h * 0.36f)
                    cubicTo(w * 0.30f, h * 0.24f, w * 0.70f, h * 0.24f, w * 0.90f, h * 0.36f)
                    cubicTo(w * 1.02f, h * 0.46f, w * 0.96f, h * 0.80f, w * 0.80f, h * 0.76f)
                    cubicTo(w * 0.66f, h * 0.70f, w * 0.34f, h * 0.70f, w * 0.20f, h * 0.76f)
                    cubicTo(w * 0.04f, h * 0.80f, w * -0.02f, h * 0.46f, w * 0.10f, h * 0.36f)
                    close()
                }
                drawPath(pad, tint)
                dpad(0.24f, 0.50f, 0.16f)
                dot(0.62f, 0.56f, 0.04f); dot(0.72f, 0.51f, 0.04f); dot(0.82f, 0.46f, 0.04f)
            }
            ConsolePlatform.NEO_GEO -> {
                // Arcade stick: lever and four buttons
                r(0.03f, 0.52f, 0.94f, 0.34f, 0.05f)
                drawLine(tint, Offset(w * 0.24f, h * 0.54f), Offset(w * 0.24f, h * 0.26f), w * 0.05f)
                dot(0.24f, 0.22f, 0.09f, androidx.compose.ui.graphics.BlendMode.SrcOver)
                dot(0.50f, 0.68f, 0.04f); dot(0.62f, 0.64f, 0.04f); dot(0.74f, 0.64f, 0.04f); dot(0.86f, 0.68f, 0.04f)
            }
            ConsolePlatform.ARCADE -> {
                // Arcade cabinet
                val cab = Path().apply {
                    moveTo(w * 0.24f, h * 0.03f); lineTo(w * 0.76f, h * 0.03f); lineTo(w * 0.76f, h * 0.48f)
                    lineTo(w * 0.86f, h * 0.58f); lineTo(w * 0.80f, h * 0.64f); lineTo(w * 0.80f, h * 0.97f)
                    lineTo(w * 0.20f, h * 0.97f); lineTo(w * 0.20f, h * 0.64f); lineTo(w * 0.14f, h * 0.58f)
                    lineTo(w * 0.24f, h * 0.48f); close()
                }
                drawPath(cab, tint)
                r(0.30f, 0.14f, 0.40f, 0.28f, 0.02f, cut)
                dot(0.40f, 0.57f, 0.03f); dot(0.60f, 0.57f, 0.03f)
                r(0.34f, 0.74f, 0.32f, 0.04f, 0.02f, cut)
            }
            ConsolePlatform.ATARI_2600 -> {
                // The classic joystick
                r(0.16f, 0.56f, 0.68f, 0.32f, 0.07f)
                drawLine(tint, Offset(w * 0.52f, h * 0.58f), Offset(w * 0.52f, h * 0.20f), w * 0.07f)
                dot(0.52f, 0.17f, 0.08f, androidx.compose.ui.graphics.BlendMode.SrcOver)
                dot(0.30f, 0.66f, 0.05f)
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
            text = platform.subtitle,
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
