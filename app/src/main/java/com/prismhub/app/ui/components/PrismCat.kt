package com.prismhub.app.ui.components

import android.graphics.RuntimeShader
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import kotlin.math.cos
import kotlin.math.PI

/**
 * Figure space, in cat units: the head occupies the 100×100 box at the origin; the sitting body,
 * raised paws and the blur halo need the extra margin around it.
 */
internal object PrismCatFigureSpace {
    const val LEFT = -40f
    const val TOP = -16f
    const val WIDTH = 180f
    const val HEIGHT = 260f

    /** Fraction of the figure box where the head center (50, 50) sits; used as transform origin. */
    const val HEAD_CENTER_FX = (50f - LEFT) / WIDTH
    const val HEAD_CENTER_FY = (50f - TOP) / HEIGHT

    /** Visual height of the sitting figure (head top to paws), in head units. */
    const val SITTING_HEIGHT = 2.24f
}

/** Pose of the cat for one frame. All values are normalized 0..1 unless noted. */
@Immutable
internal data class PrismCatPose(
    val leftEyeClosed: Float = 0f,
    val rightEyeClosed: Float = 0f,
    val headTurn: Float = 0f,
    val headHalo: Float = 0f,
    val bodyForm: Float = 0f,
    val bodyGlow: Float = 0f,
    val pawsUp: Float = 0f,
    /** Fold of the waving (cat's right, viewer's left) paw in degrees. */
    val waveDegrees: Float = 0f,
    /** Seconds, drives the prismatic shimmer of the materializing body. */
    val shimmerTime: Float = 0f
)

/** Paths are parsed once in cat units and reused every frame (no per-frame allocation). */
internal class PrismCatPaths {
    val head: Path = PathParser().parsePathString(PrismCatGeometry.HEAD_PATH).toPath()
    val ear: Path = PathParser().parsePathString(PrismCatGeometry.RIGHT_EAR_PATH).toPath()
    val torso: Path = PathParser().parsePathString(
        "M26,84 C14,122 3,166 10,196 C17,224 83,224 90,196 C97,166 86,122 74,84 C64,92 36,92 26,84 Z"
    ).toPath()
    val tail: Path = PathParser().parsePathString(
        "M84,208 C116,216 134,192 126,164 C120,144 102,146 104,160"
    ).toPath()
    val closedEye = Path()
    /** Scratch paths for the arms, rebuilt in place every frame (no allocation). */
    val limb = Path()
    val paw = Path()
}

private const val GAP = 2.6f
private val Clear = Color.Black

private const val CAT_MATERIAL_AGSL = """
    uniform float uForm;
    uniform float uTime;
    uniform float uGlow;

    float hash(float2 p) { return fract(sin(dot(p, float2(127.1, 311.7))) * 43758.5453); }

    half4 main(float2 q) {
        // q is already in cat units (shader evaluated in the figure's local space)
        float hue = fract(q.y * 0.0065 + q.x * 0.0045 - uTime * 0.42);
        float3 rainbow = clamp(abs(fract(hue + float3(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, 0.0, 1.0);
        rainbow = mix(float3(1.0), rainbow, 0.82);

        // Star-shaped sparkles: larger cells, a bright core with a small cross flare
        float2 cellPos = q / 6.0;
        float cellH = hash(floor(cellPos));
        float2 l = fract(cellPos) - 0.5;
        float twinkle = 0.5 + 0.5 * sin(uTime * 9.0 + cellH * 40.0);
        float core = max(0.0, 1.0 - length(l) * 2.6);
        float flare = max(0.0, 1.0 - abs(l.x) * 14.0) * max(0.0, 1.0 - abs(l.y) * 2.2)
                    + max(0.0, 1.0 - abs(l.y) * 14.0) * max(0.0, 1.0 - abs(l.x) * 2.2);
        float sparkle = step(0.70, cellH) * twinkle * (core + flare * 0.6);

        // Materialize from the neck down with a grainy dissolve front
        float n = hash(floor(q / 2.0) + 17.0);
        float front = clamp((q.y - 80.0) / 150.0, 0.0, 1.0) * 0.8 + n * 0.2;
        float threshold = uForm * 1.3 - 0.15;
        float a = smoothstep(front - 0.06, front + 0.06, threshold);

        // Emissive light core riding the dissolve front (glows slightly ahead of the solid body)
        float band = 1.0 - smoothstep(0.0, 0.11, abs(threshold - front));

        float whiten = smoothstep(0.55, 1.0, uForm);
        float3 col = mix(rainbow, float3(0.98), whiten);
        col += float3(1.0) * (band * 1.5 + sparkle * 1.4 + 0.22) * uGlow;
        col = clamp(col, 0.0, 1.0);
        float alpha = clamp(max(a, band * 0.9 * uGlow), 0.0, 1.0);
        return half4(half3(col) * half(alpha), half(alpha));
    }
"""

/**
 * The PrismHub cat as a native, GPU-composited figure: head with procedurally animated hollow
 * eyes, plus an optional sitting body that materializes from prismatic light, raised paw and a
 * maneki-neko wave. Pose is read through a lambda so animation only invalidates the draw phase.
 */
@Composable
internal fun PrismCatFigure(
    pose: () -> PrismCatPose,
    modifier: Modifier = Modifier
) {
    val paths = remember { PrismCatPaths() }
    val material = remember { RuntimeShader(CAT_MATERIAL_AGSL) }
    val materialBrush = remember(material) { ShaderBrush(material) }
    val prismBrush = remember {
        Brush.sweepGradient(
            0.00f to Color(0xFF00E5FF),
            0.25f to Color(0xFF8B5CF6),
            0.50f to Color(0xFFF43F5E),
            0.75f to Color(0xFFFACC15),
            1.00f to Color(0xFF00E5FF),
            center = Offset(50f, 140f)
        )
    }
    val whiteBrush = remember { SolidColor(Color.White) }
    val density = LocalDensity.current
    val headBlurPx = with(density) { 18.dp.toPx() }
    val bodyBlurPx = with(density) { 34.dp.toPx() }
    val headGlowEffect = remember(headBlurPx) { BlurEffect(headBlurPx, headBlurPx, TileMode.Decal) }
    val bodyGlowEffect = remember(bodyBlurPx) { BlurEffect(bodyBlurPx, bodyBlurPx, TileMode.Decal) }

    Box(modifier = modifier) {
        // Body light: a large prismatic bloom with an additive white core, visible through the
        // whole materialization until the body has turned white, then fading.
        Canvas(
            modifier = Modifier
                .matchParentSize()
                .graphicsLayer { renderEffect = bodyGlowEffect }
        ) {
            val p = pose()
            if (p.bodyGlow <= 0.005f) return@Canvas
            inFigureSpace {
                drawBodyParts(paths, p, prismBrush, alpha = p.bodyGlow, carveGaps = false, spread = 16f)
                drawBodyParts(paths, p, whiteBrush, alpha = 0.75f * p.bodyGlow, carveGaps = false, spread = 4f, blendMode = BlendMode.Plus)
            }
        }
        // Head halo
        Canvas(
            modifier = Modifier
                .matchParentSize()
                .graphicsLayer { renderEffect = headGlowEffect }
        ) {
            val p = pose()
            if (p.headHalo <= 0.005f) return@Canvas
            inFigureSpace {
                drawHeadTransformed(p) {
                    drawPath(paths.head, Color.White, alpha = p.headHalo)
                    drawPath(paths.ear, Color.White, alpha = p.headHalo)
                }
            }
        }
        Canvas(
            modifier = Modifier
                .matchParentSize()
                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
        ) {
            val p = pose()
            inFigureSpace {
                if (p.bodyForm > 0.002f) {
                    material.setFloatUniform("uForm", p.bodyForm)
                    material.setFloatUniform("uTime", p.shimmerTime)
                    material.setFloatUniform("uGlow", p.bodyGlow)
                    drawBodyParts(paths, p, materialBrush, alpha = 1f, carveGaps = true)
                }
                drawHead(paths, p, carveGap = p.bodyForm > 0.002f)
                if (p.bodyForm > 0.002f) {
                    drawArms(paths, p, materialBrush)
                    // Fresnel-like bright rim: a white edge painted only over the body itself
                    if (p.bodyGlow > 0.01f) {
                        val rim = Stroke(width = 5f)
                        drawPath(paths.torso, Color.White, alpha = 0.9f * p.bodyGlow, style = rim, blendMode = BlendMode.SrcAtop)
                        drawPath(paths.tail, Color.White, alpha = 0.6f * p.bodyGlow, style = Stroke(width = 4f, cap = StrokeCap.Round), blendMode = BlendMode.SrcAtop)
                    }
                }
            }
        }
    }
}

private inline fun DrawScope.inFigureSpace(block: DrawScope.() -> Unit) {
    val u = size.width / PrismCatFigureSpace.WIDTH
    withTransform({
        scale(u, u, Offset.Zero)
        translate(-PrismCatFigureSpace.LEFT, -PrismCatFigureSpace.TOP)
    }, block)
}

/** Head turn: neck-pivoted tilt plus horizontal foreshortening of a ~30° yaw to the left. */
private inline fun DrawScope.drawHeadTransformed(p: PrismCatPose, block: DrawScope.() -> Unit) {
    val turn = p.headTurn
    if (turn <= 0.001f) {
        block()
        return
    }
    val yaw = CatEasterChoreography.HEAD_TURN_DEGREES * turn
    val foreshorten = cos(yaw * PI.toFloat() / 180f)
    withTransform({
        rotate(-yaw * 0.45f, pivot = Offset(50f, 96f))
        scale(foreshorten, 1f, pivot = Offset(50f, 50f))
        translate(left = -4f * turn)
    }, block)
}

private fun DrawScope.drawHead(paths: PrismCatPaths, p: PrismCatPose, carveGap: Boolean) {
    drawHeadTransformed(p) {
        if (carveGap) {
            drawPath(paths.head, Clear, style = Stroke(width = GAP * 2f), blendMode = BlendMode.DstOut)
        }
        drawPath(paths.head, Color.White)
        drawPath(paths.ear, Color.White)
        // Eyes look toward the turn direction and are punched out of the head (hollow logo).
        val look = -7f * p.headTurn
        drawEye(PrismCatGeometry.LEFT_EYE_CX + look, p.leftEyeClosed, paths.closedEye)
        drawEye(PrismCatGeometry.RIGHT_EYE_CX + look, p.rightEyeClosed, paths.closedEye)
    }
}

/**
 * Open ellipse → flat line → "^" arc. The first half squashes the ellipse into a rounded line of
 * the same footprint as the flat "^", the second half bends that line into the closed-eye arc.
 */
private fun DrawScope.drawEye(cx: Float, closed: Float, scratch: Path) {
    val c = closed.coerceIn(0f, 1f)
    val strokeW = PrismCatGeometry.CLOSED_STROKE
    if (c < 0.5f) {
        val k = c / 0.5f
        val rx = lerp(PrismCatGeometry.EYE_RX, PrismCatGeometry.CLOSED_HALF_WIDTH + strokeW * 0.5f, k)
        val ry = lerp(PrismCatGeometry.EYE_RY, strokeW * 0.5f, k)
        drawOval(
            color = Clear,
            topLeft = Offset(cx - rx, PrismCatGeometry.EYE_CY - ry),
            size = Size(rx * 2f, ry * 2f),
            blendMode = BlendMode.DstOut
        )
    } else {
        val k = (c - 0.5f) / 0.5f
        val apexY = lerp(PrismCatGeometry.EYE_CY, PrismCatGeometry.CLOSED_APEX_Y, k)
        val endY = lerp(PrismCatGeometry.EYE_CY, PrismCatGeometry.CLOSED_APEX_Y + PrismCatGeometry.CLOSED_DROP, k)
        val hw = PrismCatGeometry.CLOSED_HALF_WIDTH
        scratch.reset()
        scratch.moveTo(cx - hw, endY)
        scratch.lineTo(cx, apexY)
        scratch.lineTo(cx + hw, endY)
        drawPath(
            path = scratch,
            color = Clear,
            style = Stroke(width = strokeW, cap = StrokeCap.Round, join = StrokeJoin.Round),
            blendMode = BlendMode.DstOut
        )
    }
}

private fun DrawScope.drawBodyParts(
    paths: PrismCatPaths,
    p: PrismCatPose,
    brush: Brush,
    alpha: Float,
    carveGaps: Boolean,
    spread: Float = 0f,
    blendMode: BlendMode = BlendMode.SrcOver
) {
    drawPath(paths.tail, brush, alpha = alpha, style = Stroke(width = 12f + spread, cap = StrokeCap.Round), blendMode = blendMode)
    // Haunches
    drawOval(brush, topLeft = Offset(2f - spread / 2f, 166f - spread / 2f), size = Size(38f + spread, 56f + spread), alpha = alpha, blendMode = blendMode)
    drawOval(brush, topLeft = Offset(60f - spread / 2f, 166f - spread / 2f), size = Size(38f + spread, 56f + spread), alpha = alpha, blendMode = blendMode)
    if (carveGaps) {
        drawPath(paths.torso, Clear, alpha = p.bodyForm, style = Stroke(width = GAP * 2f), blendMode = BlendMode.DstOut)
    }
    drawPath(paths.torso, brush, alpha = alpha, blendMode = blendMode)
    if (spread > 0f) {
        drawPath(paths.torso, brush, alpha = alpha, style = Stroke(width = spread, join = StrokeJoin.Round), blendMode = blendMode)
    }
    if (!carveGaps) drawArms(paths, p, brush, alpha = alpha, carveGaps = false, spread = spread, blendMode = blendMode)
}

/**
 * Arm rig in cat units. [side] is -1 for the viewer's left (the cat's right, the waving one)
 * and +1 for the viewer's right; it points the elbow outward.
 */
private class ArmRig(val shoulder: Offset, val wristRest: Offset, val wristUp: Offset, val side: Float)

private val RightPawArm = ArmRig(Offset(34f, 106f), Offset(36f, 196f), Offset(-12f, 88f), side = -1f) // cat's right (viewer's left)
private val LeftPawArm = ArmRig(Offset(66f, 106f), Offset(64f, 196f), Offset(112f, 88f), side = 1f)

private fun DrawScope.drawArms(
    paths: PrismCatPaths,
    p: PrismCatPose,
    brush: Brush,
    alpha: Float = 1f,
    carveGaps: Boolean = true,
    spread: Float = 0f,
    blendMode: BlendMode = BlendMode.SrcOver
) {
    // Maneki-neko: only the cat's right paw rises and waves; the left one keeps resting.
    drawArm(paths, RightPawArm, p.pawsUp, p.waveDegrees, brush, alpha, carveGaps, p.bodyForm, spread, blendMode)
    drawArm(paths, LeftPawArm, 0f, 0f, brush, alpha, carveGaps, p.bodyForm, spread, blendMode)
}

/**
 * One cat arm as a filled contour: a wide shoulder that melts into the chest, a forearm that
 * tapers toward the wrist with a soft elbow curve (stronger when raised), and a rounded paw
 * with toe notches. Resting, it hugs the chest down to the paw on the floor.
 */
private fun DrawScope.drawArm(
    paths: PrismCatPaths,
    rig: ArmRig,
    up: Float,
    waveDegrees: Float,
    brush: Brush,
    alpha: Float,
    carveGaps: Boolean,
    gapStrength: Float,
    spread: Float,
    blendMode: BlendMode
) {
    val s = rig.shoulder
    val w = Offset(lerp(rig.wristRest.x, rig.wristUp.x, up), lerp(rig.wristRest.y, rig.wristUp.y, up))
    val dx = w.x - s.x
    val dy = w.y - s.y
    val len = kotlin.math.sqrt(dx * dx + dy * dy).coerceAtLeast(1f)
    val ux = dx / len
    val uy = dy / len
    // Outward normal (elbow side)
    var nx = -uy
    var ny = ux
    if (nx * rig.side < 0f) { nx = -nx; ny = -ny }

    val bend = lerp(2.5f, 9f, up)
    val half0 = 12f + spread / 2f      // shoulder, blends into the body
    val half1 = lerp(8.6f, 8.2f, up) + spread / 2f // forearm
    val half2 = 7.2f + spread / 2f     // wrist
    val mx = s.x + dx * 0.52f + nx * bend
    val my = s.y + dy * 0.52f + ny * bend
    val k = len * 0.2f

    val limb = paths.limb
    limb.reset()
    // Outer edge: shoulder → elbow → wrist
    val sox = s.x + nx * half0 - ux * 5f
    val soy = s.y + ny * half0 - uy * 5f
    limb.moveTo(sox, soy)
    limb.cubicTo(sox + ux * k * 1.3f, soy + uy * k * 1.3f, mx + nx * half1 - ux * k, my + ny * half1 - uy * k, mx + nx * half1, my + ny * half1)
    limb.cubicTo(mx + nx * half1 + ux * k, my + ny * half1 + uy * k, w.x + nx * half2 - ux * k * 0.8f, w.y + ny * half2 - uy * k * 0.8f, w.x + nx * half2, w.y + ny * half2)
    // Rounded wrist cap
    limb.cubicTo(
        w.x + nx * half2 + ux * half2 * 1.3f, w.y + ny * half2 + uy * half2 * 1.3f,
        w.x - nx * half2 + ux * half2 * 1.3f, w.y - ny * half2 + uy * half2 * 1.3f,
        w.x - nx * half2, w.y - ny * half2
    )
    // Inner edge back to the chest: slightly fuller, so the arm reads as hugging the body
    val sixx = s.x - nx * half0 - ux * 5f
    val siy = s.y - ny * half0 - uy * 5f
    limb.cubicTo(w.x - nx * half2 - ux * k * 0.8f, w.y - ny * half2 - uy * k * 0.8f, mx - nx * half1 + ux * k, my - ny * half1 + uy * k, mx - nx * half1, my - ny * half1)
    limb.cubicTo(mx - nx * half1 - ux * k, my - ny * half1 - uy * k, sixx + ux * k * 1.3f, siy + uy * k * 1.3f, sixx, siy)
    // Shoulder dome closing over the chest
    limb.cubicTo(sixx - ux * half0 * 1.1f, siy - uy * half0 * 1.1f, sox - ux * half0 * 1.1f, soy - uy * half0 * 1.1f, sox, soy)
    limb.close()

    if (carveGaps) {
        drawPath(limb, Clear, alpha = gapStrength, style = Stroke(width = GAP * 2f, join = StrokeJoin.Round), blendMode = BlendMode.DstOut)
    }
    drawPath(limb, brush, alpha = alpha, blendMode = blendMode)

    // Paw: a wide pad resting on the floor that turns into an upright palm when raised,
    // folding at the wrist for the maneki-neko wave.
    val pawW = lerp(25f, 20f, up) + spread
    val pawH = lerp(15f, 24f, up) + spread
    val cx = w.x
    val cy = w.y + lerp(6f, -9f, up)
    val fold = waveDegrees * (-rig.side) // the waving paw folds toward the face
    rotate(fold, pivot = w) {
        val paw = paths.paw
        paw.reset()
        val hw = pawW / 2f
        val hh = pawH / 2f
        val c = 0.62f // rounder than an ellipse: a soft mitten
        paw.moveTo(cx, cy - hh)
        paw.cubicTo(cx + hw * c, cy - hh, cx + hw, cy - hh * c, cx + hw, cy)
        paw.cubicTo(cx + hw, cy + hh * c, cx + hw * c, cy + hh, cx, cy + hh)
        paw.cubicTo(cx - hw * c, cy + hh, cx - hw, cy + hh * c, cx - hw, cy)
        paw.cubicTo(cx - hw, cy - hh * c, cx - hw * c, cy - hh, cx, cy - hh)
        paw.close()
        if (carveGaps) {
            drawPath(paw, Clear, alpha = gapStrength, style = Stroke(width = GAP * 2f), blendMode = BlendMode.DstOut)
        }
        drawPath(paw, brush, alpha = alpha, blendMode = blendMode)
        if (carveGaps) {
            // Toe notches: at the bottom of the resting pad, at the top of the raised palm
            val edge = lerp(cy + hh, cy - hh, up)
            val inward = lerp(-1f, 1f, up)
            val depth = pawH * 0.3f
            for (fx in floatArrayOf(-0.24f, 0.24f)) {
                val x = cx + pawW * fx
                drawLine(
                    Clear,
                    Offset(x, edge),
                    Offset(x, edge + inward * depth),
                    strokeWidth = 1.8f,
                    cap = StrokeCap.Round,
                    alpha = gapStrength,
                    blendMode = BlendMode.DstOut
                )
            }
        }
    }
}
