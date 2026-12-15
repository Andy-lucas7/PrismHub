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
}

private const val GAP = 2.6f
private const val ARM_WIDTH = 19f
private val Clear = Color.Black

private const val CAT_MATERIAL_AGSL = """
    uniform float uForm;
    uniform float uTime;

    float hash(float2 p) { return fract(sin(dot(p, float2(127.1, 311.7))) * 43758.5453); }

    half4 main(float2 q) {
        // q is already in cat units (shader evaluated in the figure's local space)
        float hue = fract(q.y * 0.0065 + q.x * 0.0045 - uTime * 0.42);
        float3 rainbow = clamp(abs(fract(hue + float3(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, 0.0, 1.0);
        rainbow = mix(float3(1.0), rainbow, 0.82);

        float cellH = hash(floor(q / 3.2));
        float twinkle = 0.5 + 0.5 * sin(uTime * 9.0 + cellH * 40.0);
        float sparkle = step(0.84, cellH) * twinkle;

        // Materialize from the neck down with a grainy dissolve front
        float n = hash(floor(q / 2.0) + 17.0);
        float front = clamp((q.y - 80.0) / 150.0, 0.0, 1.0) * 0.8 + n * 0.2;
        float threshold = uForm * 1.3 - 0.15;
        float a = smoothstep(front - 0.06, front + 0.06, threshold);

        float whiten = smoothstep(0.55, 1.0, uForm);
        float3 col = mix(clamp(rainbow + sparkle * 0.7, 0.0, 1.0), float3(0.98), whiten);
        return half4(half3(col) * half(a), half(a));
    }
"""

/**
 * The PrismHub cat as a native, GPU-composited figure: head with procedurally animated hollow
 * eyes, plus an optional sitting body that materializes from prismatic light, raised paws and a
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
    val blurPx = with(LocalDensity.current) { 18.dp.toPx() }
    val glowEffect = remember(blurPx) { BlurEffect(blurPx, blurPx, TileMode.Decal) }

    Box(modifier = modifier) {
        // Halo: white bloom around the head and prismatic bloom while the body forms
        Canvas(
            modifier = Modifier
                .matchParentSize()
                .graphicsLayer { renderEffect = glowEffect }
        ) {
            val p = pose()
            if (p.headHalo <= 0.005f && p.bodyGlow <= 0.005f) return@Canvas
            inFigureSpace {
                if (p.bodyGlow > 0.005f) {
                    drawBodyParts(paths, p, prismBrush, alpha = p.bodyGlow, carveGaps = false)
                }
                if (p.headHalo > 0.005f) {
                    drawHeadTransformed(p) {
                        drawPath(paths.head, Color.White, alpha = p.headHalo)
                        drawPath(paths.ear, Color.White, alpha = p.headHalo)
                    }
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
                    drawBodyParts(paths, p, materialBrush, alpha = 1f, carveGaps = true)
                }
                drawHead(paths, p, carveGap = p.bodyForm > 0.002f)
                if (p.bodyForm > 0.002f) {
                    drawArms(p, materialBrush)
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
    carveGaps: Boolean
) {
    drawPath(paths.tail, brush, alpha = alpha, style = Stroke(width = 12f, cap = StrokeCap.Round))
    // Haunches
    drawOval(brush, topLeft = Offset(2f, 166f), size = Size(38f, 56f), alpha = alpha)
    drawOval(brush, topLeft = Offset(60f, 166f), size = Size(38f, 56f), alpha = alpha)
    if (carveGaps) {
        drawPath(paths.torso, Clear, alpha = p.bodyForm, style = Stroke(width = GAP * 2f), blendMode = BlendMode.DstOut)
    }
    drawPath(paths.torso, brush, alpha = alpha)
    if (!carveGaps) drawArms(p, brush, alpha = alpha, carveGaps = false)
}

private data class ArmRig(val shoulder: Offset, val wristRest: Offset, val wristUp: Offset)

private val RightPawArm = ArmRig(Offset(34f, 108f), Offset(36f, 198f), Offset(-14f, 90f)) // cat's right (viewer's left)
private val LeftPawArm = ArmRig(Offset(66f, 108f), Offset(64f, 198f), Offset(114f, 90f))

private fun DrawScope.drawArms(p: PrismCatPose, brush: Brush, alpha: Float = 1f, carveGaps: Boolean = true) {
    drawArm(RightPawArm, p.pawsUp, p.waveDegrees, mirror = false, brush, alpha, carveGaps, p.bodyForm)
    drawArm(LeftPawArm, p.pawsUp, 0f, mirror = true, brush, alpha, carveGaps, p.bodyForm)
}

private fun DrawScope.drawArm(
    rig: ArmRig,
    up: Float,
    waveDegrees: Float,
    mirror: Boolean,
    brush: Brush,
    alpha: Float,
    carveGaps: Boolean,
    gapStrength: Float
) {
    val wrist = Offset(lerp(rig.wristRest.x, rig.wristUp.x, up), lerp(rig.wristRest.y, rig.wristUp.y, up))
    if (carveGaps) {
        drawLine(Clear, rig.shoulder, wrist, strokeWidth = ARM_WIDTH + GAP * 2f, cap = StrokeCap.Round, alpha = gapStrength, blendMode = BlendMode.DstOut)
    }
    drawLine(brush, rig.shoulder, wrist, strokeWidth = ARM_WIDTH, cap = StrokeCap.Round, alpha = alpha)

    // Paw: a wide pad resting on the floor that turns into an upright palm when raised,
    // folding at the wrist for the maneki-neko wave.
    val pawW = lerp(24f, 19f, up)
    val pawH = lerp(14f, 24f, up)
    val pawCenter = Offset(wrist.x, wrist.y + lerp(5f, -9f, up))
    val fold = if (mirror) -waveDegrees else waveDegrees
    rotate(fold, pivot = wrist) {
        val tl = Offset(pawCenter.x - pawW / 2f, pawCenter.y - pawH / 2f)
        if (carveGaps) {
            drawOval(Clear, topLeft = tl - Offset(GAP, GAP), size = Size(pawW + GAP * 2f, pawH + GAP * 2f), alpha = gapStrength, blendMode = BlendMode.DstOut)
        }
        drawOval(brush, topLeft = tl, size = Size(pawW, pawH), alpha = alpha)
    }
}
