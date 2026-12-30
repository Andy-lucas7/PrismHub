package com.prismhub.app.stream

import android.graphics.RuntimeShader
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Constraints
import com.prismhub.app.ui.components.PrismCatFigure
import com.prismhub.app.ui.components.PrismCatFigureSpace
import com.prismhub.app.ui.components.PrismCatGeometry
import com.prismhub.app.ui.components.PrismCatPose
import com.prismhub.app.ui.theme.PrismMotion
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * The movement of the PC's loading (`ui/goo/field.rs`, kept in step with it): the cat bursts into fluid,
 * the fluid gathers into four balls side by side and they trade places in half moons, stretching with
 * speed. Units are the cat's drawing (the body is 100), origin at its centre. Every shape is a capsule of
 * two radii, merged on the GPU by a smooth union.
 */
internal class CatFluid {
    /** Still cat, burst and gathering, in seconds. */
    private class Drop(val x: Float, val y: Float, val bx: Float, val by: Float, val size: Float, val dot: Int)

    /** One frame: [count] capsules in [ends] (ax, ay, bx, by) and [radii] (ra, rb). */
    class Scene {
        val ends = FloatArray(MAX_PRIMS * 4)
        val radii = FloatArray(MAX_PRIMS * 2)
        var count = 0
        var blend = 2f
        var catScale = 1f

        fun add(ax: Float, ay: Float, bx: Float, by: Float, ra: Float, rb: Float) {
            val i = count++
            ends[i * 4] = ax
            ends[i * 4 + 1] = ay
            ends[i * 4 + 2] = bx
            ends[i * 4 + 3] = by
            radii[i * 2] = ra
            radii[i * 2 + 1] = rb
        }
    }

    private val drops: List<Drop>
    private val at = FloatArray(3)
    private val tail = FloatArray(3)
    private val now = FloatArray(8)
    private val before = FloatArray(8)
    private val behind = FloatArray(8)

    init {
        val shapes = listOf(polygon(PrismCatGeometry.HEAD_PATH), polygon(PrismCatGeometry.RIGHT_EAR_PATH))
        val from = ArrayList<Pair<Float, Float>>()
        var n = 0
        var y = -46f
        while (y < 48f) {
            var x = -48f
            while (x < 50f) {
                val px = x + noise(n, 1) * 4f - 2f
                val py = y + noise(n, 2) * 4f - 2f
                n++
                if (shapes.any { inside(px + 50f, py + 50f, it) }) from.add(px to py)
                x += 8.5f
            }
            y += 8.5f
        }
        val kept = from.take(MAX_PRIMS - 4)
        // Each drop goes to the ball on its side: left to right, in equal parts.
        val order = kept.indices.sortedBy { kept[it].first + noise(it, 3) * 12f }
        val dot = IntArray(kept.size)
        order.forEachIndexed { k, i -> dot[i] = k * 4 / kept.size }
        drops = kept.mapIndexed { i, (px, py) ->
            val angle = atan2(py, px) + noise(i, 4) - 0.5f
            val reach = 14f + noise(i, 5) * 30f + hypot(px, py) * 0.3f
            Drop(px, py, (px + cos(angle) * reach) * 1.3f, (py + sin(angle) * reach) * 0.78f, 4.4f + noise(i, 6) * 4.2f, dot[i])
        }
    }

    /** Position and radius of a drop in the burst and the gathering, into [out]. */
    private fun dropAt(i: Int, t: Float, out: FloatArray) {
        val d = drops[i]
        if (t < T_CAT + T_OUT) {
            val w = ((t - T_CAT) / T_OUT).coerceIn(0f, 1f)
            // A little drift at the end of the burst: the fluid never stops in the air.
            val u = 0.82f * easeOut(w) + 0.18f * w
            out[0] = d.x + (d.bx - d.x) * u
            out[1] = d.y + (d.by - d.y) * u
            out[2] = d.size * (1f - 0.12f * u)
            return
        }
        val late = (i % 7) / 7f * 0.18f
        val u = easeInOut(((t - T_CAT - T_OUT - late * T_IN) / (T_IN * (1f - late))).coerceIn(0f, 1f))
        val tx = dotX(d.dot)
        val mx = (d.bx + tx) * 0.5f - (0f - d.by) * 0.28f
        val my = d.by * 0.5f + (tx - d.bx) * 0.28f
        val v = 1f - u
        out[0] = d.bx * v * v + mx * 2f * u * v + tx * u * u
        out[1] = d.by * v * v + my * 2f * u * v
        out[2] = d.size * 0.88f * v + DOT * 0.62f * u
    }

    /** [t] is in seconds since the cat appears. */
    fun scene(t: Float, s: Scene) {
        s.count = 0
        s.blend = 2f
        s.catScale = if (t < T_CAT) 1f else (1f - (t - T_CAT) / DISSOLVE).coerceAtLeast(0f)
        if (t >= T_CAT && t < T_SWAP) {
            val settle = ((t - (T_SWAP - 0.3f)) / 0.3f).coerceIn(0f, 1f)
            s.blend = 7f * (1f - settle) + 2f * settle
            for (i in drops.indices) {
                dropAt(i, t, at)
                dropAt(i, t - 0.035f, tail)
                s.add(tail[0], tail[1], at[0], at[1], at[2] * 0.45f, at[2])
            }
            if (settle > 0f) for (j in 0 until 4) s.add(dotX(j), 0f, dotX(j), 0f, DOT * settle, DOT * settle)
        } else if (t >= T_SWAP) {
            val since = t - T_SWAP
            val dt = 1f / 120f
            swap(since, now)
            swap((since - dt).coerceAtLeast(0f), before)
            swap((since - 0.035f).coerceAtLeast(0f), behind)
            for (j in 0 until 4) {
                val x = now[j * 2]
                val y = now[j * 2 + 1]
                val vx = (x - before[j * 2]) / dt
                val vy = (y - before[j * 2 + 1]) / dt
                val speed = hypot(vx, vy)
                val stretch = 1f + 0.34f * (speed / 260f).coerceAtMost(1f)
                val ex = if (speed > 1e-3f) vx / speed else 1f
                val ey = if (speed > 1e-3f) vy / speed else 0f
                // A drop: the front reaches ahead a little, the back is longer and thinner.
                val wide = DOT / stretch.pow(0.3f)
                val thin = wide * (1f - 1.25f * (stretch - 1f))
                val lead = DOT * (1f + (stretch - 1f) * 0.5f) - wide
                // Through the point where the ball is, following the curve: no corner, no step.
                s.add(behind[j * 2], behind[j * 2 + 1], x, y, thin * 0.85f, wide)
                s.add(x, y, x + ex * lead, y + ey * lead, wide, wide)
            }
        }
    }

    companion object {
        const val T_CAT = 0.35f
        private const val T_OUT = 0.52f
        private const val T_IN = 0.95f
        /** The trades begin. */
        const val T_SWAP = T_CAT + T_OUT + T_IN
        /** How long the cat takes to come apart once the fluid starts. */
        private const val DISSOLVE = 0.22f
        const val SWAP = 0.52f
        private val PAIRS = arrayOf(0 to 1, 1 to 2, 2 to 3)
        private const val GAP = 34f
        private const val DOT = 10.5f
        /** Drawn area, in units. */
        const val AREA_W = 400f
        const val AREA_H = 240f
        const val MAX_PRIMS = 128

        fun dotX(i: Int) = (i - 1.5f) * GAP

        private fun easeOut(u: Float) = 1f - (1f - u).pow(4)
        private fun easeInOut(u: Float) = if (u < 0.5f) 4f * u * u * u else 1f - (-2f * u + 2f).pow(3) / 2f

        /** A number from 0 to 1 fixed for each pair: the burst always comes out the same, as on the PC. */
        private fun noise(i: Int, salt: Int): Float {
            var x = (i * 0x9E3779B9.toInt()) xor (salt * 0x85EBCA6B.toInt())
            x = x xor (x ushr 16)
            x *= 0x7FEB352D
            x = x xor (x ushr 15)
            x *= 0x846CA68B.toInt()
            x = x xor (x ushr 16)
            return (x ushr 8) / 16777216f
        }

        /** The points of a path made only of M, L and Z. */
        private fun polygon(path: String): FloatArray =
            path.split('M', 'L', 'Z', ',', ' ').filter { it.isNotEmpty() }.map { it.toFloat() }.toFloatArray()

        private fun inside(x: Float, y: Float, p: FloatArray): Boolean {
            var c = false
            var j = p.size - 2
            for (i in p.indices step 2) {
                val ax = p[i]
                val ay = p[i + 1]
                val bx = p[j]
                val by = p[j + 1]
                if ((ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax) c = !c
                j = i
            }
            return c
        }

        /** Where each ball is [s] seconds after the trades began, as x, y pairs into [out]. */
        fun swap(s: Float, out: FloatArray) {
            val k = (s / SWAP).toInt()
            val u = easeInOut(((s - k * SWAP) / (SWAP * 0.94f)).coerceIn(0f, 1f))
            // `slot[place]` = ball. The trades already made repeat every 12.
            val slot = intArrayOf(0, 1, 2, 3)
            for (j in 0 until k % 12) {
                val (a, b) = PAIRS[j % 3]
                slot[a] = slot[b].also { slot[b] = slot[a] }
            }
            val (a, b) = PAIRS[k % 3]
            val mid = (dotX(a) + dotX(b)) * 0.5f
            val half = GAP * 0.5f
            for (place in 0 until 4) {
                val ball = slot[place]
                // One goes over, the other under.
                val th = when (place) {
                    a -> PI.toFloat() + PI.toFloat() * u
                    b -> PI.toFloat() * u
                    else -> null
                }
                out[ball * 2] = if (th == null) dotX(place) else mid + cos(th) * half
                out[ball * 2 + 1] = if (th == null) 0f else sin(th) * half * 1.15f
            }
        }
    }
}

private const val GOO = """
uniform float2 size;
uniform float unit;
uniform float blend;
uniform int count;
uniform float4 ends[128];
uniform float4 radii[64];

// Capsule of two radii (signed distance).
float capsule(float2 point, float2 a, float2 b, float ra, float rb) {
    float2 p = point - a;
    float2 ab = b - a;
    float h = dot(ab, ab);
    float diff = ra - rb;
    if (h <= diff * diff + 0.0001) return ra >= rb ? length(p) - ra : length(p - ab) - rb;
    float2 q = float2(abs(dot(p, float2(ab.y, -ab.x))), dot(p, ab)) / h;
    float2 c = float2(sqrt(h - diff * diff), diff);
    float k = c.x * q.y - c.y * q.x;
    float n = dot(q, q);
    if (k < 0.0) return sqrt(h * n) - ra;
    if (k > c.x) return sqrt(h * max(n + 1.0 - 2.0 * q.y, 0.0)) - rb;
    return dot(c, q) - ra;
}

half4 main(float2 at) {
    float2 p = (at - size * 0.5) / unit;
    float d = 10000.0;
    for (int i = 0; i < 128; i++) {
        if (i >= count) break;
        float4 s = ends[i];
        float4 pair = radii[i / 2];
        float2 r = i - (i / 2) * 2 == 0 ? pair.xy : pair.zw;
        // Too far to change the union: skip the exact distance
        float2 away = p - (s.xy + s.zw) * 0.5;
        float reach = length(s.zw - s.xy) * 0.5 + max(r.x, r.y) + d + blend;
        if (reach > 0.0 && dot(away, away) > reach * reach) continue;
        float e = capsule(p, s.xy, s.zw, r.x, r.y);
        float h = max(blend - abs(d - e), 0.0) / blend;
        d = min(d, e) - h * h * blend * 0.25;
    }
    return half4(clamp(0.5 - d * unit, 0.0, 1.0));
}
"""

/** The fluid is soft by nature: shaded below the screen's density and scaled up, for the burst to hold 120 fps. */
private const val GOO_SCALE = 0.67f

/** The PC's "loading" for a game on its way, over black. [time] is in seconds since it appears; read while drawing. */
@Composable
internal fun CatLoader(time: () -> Float, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val still = remember(context) { PrismMotion.isPowerSaveOrReducedMotion(context) }
    val fluid = remember { CatFluid() }
    val scene = remember { CatFluid.Scene() }
    val shader = remember { RuntimeShader(GOO) }
    val brush = remember { ShaderBrush(shader) }
    val pose = remember { PrismCatPose() }
    val density = LocalDensity.current

    BoxWithConstraints(modifier.fillMaxSize()) {
        // The cat's height, in pixels, and what one unit of its drawing measures
        val height = min(constraints.maxWidth, constraints.maxHeight) * 0.17f
        val unit = height / 100f

        if (!still) {
            val w = (CatFluid.AREA_W * unit * GOO_SCALE).roundToInt()
            val h = (CatFluid.AREA_H * unit * GOO_SCALE).roundToInt()
            Canvas(
                Modifier
                    .layout { measurable, c ->
                        val p = measurable.measure(Constraints.fixed(w, h))
                        layout(c.maxWidth, c.maxHeight) { p.place((c.maxWidth - w) / 2, (c.maxHeight - h) / 2) }
                    }
                    .graphicsLayer {
                        scaleX = 1f / GOO_SCALE
                        scaleY = scaleX
                        compositingStrategy = CompositingStrategy.Offscreen
                    }
            ) {
                val t = time()
                if (t < CatFluid.T_CAT) return@Canvas
                fluid.scene(t, scene)
                shader.setFloatUniform("size", size.width, size.height)
                shader.setFloatUniform("unit", unit * GOO_SCALE)
                shader.setFloatUniform("blend", scene.blend)
                shader.setIntUniform("count", scene.count)
                shader.setFloatUniform("ends", scene.ends)
                shader.setFloatUniform("radii", scene.radii)
                drawRect(brush)
            }
        }

        // The sharp cat on top, coming apart as the fluid takes over
        val figW = with(density) { (unit * PrismCatFigureSpace.WIDTH).toDp() }
        val figH = with(density) { (unit * PrismCatFigureSpace.HEIGHT).toDp() }
        val origin = TransformOrigin(PrismCatFigureSpace.HEAD_CENTER_FX, PrismCatFigureSpace.HEAD_CENTER_FY)
        Box(
            Modifier.layout { measurable, c ->
                val p = measurable.measure(c.copy(minWidth = 0, minHeight = 0, maxWidth = Constraints.Infinity, maxHeight = Constraints.Infinity))
                layout(c.maxWidth, c.maxHeight) {
                    p.place(
                        (c.maxWidth / 2f - origin.pivotFractionX * p.width).roundToInt(),
                        (c.maxHeight / 2f - origin.pivotFractionY * p.height).roundToInt()
                    )
                }
            }
        ) {
            PrismCatFigure(
                { pose },
                Modifier.size(figW, figH).graphicsLayer {
                    val t = time()
                    val left = if (still || t < CatFluid.T_CAT) 1f else (1f - (t - CatFluid.T_CAT) / 0.22f).coerceAtLeast(0f)
                    transformOrigin = origin
                    scaleX = 0.1f + 0.9f * left
                    scaleY = scaleX
                    alpha = (left * 2f).coerceAtMost(1f) * (t / 0.15f).coerceIn(0f, 1f)
                }
            )
        }
    }
}
