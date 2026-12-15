package com.prismhub.app.ui.components

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sign
import kotlin.math.cos

/**
 * Detects a horizontal "shake" from either a dragging finger (continuous X positions) or a
 * joystick / D-pad (discrete left/right steps). A shake is [reversalsToTrigger] direction
 * reversals inside [windowMs]. Pure logic, no Android dependencies, so it is unit tested.
 */
class ShakeGestureDetector(
    private val reversalsToTrigger: Int = 4,
    private val windowMs: Long = 1200L
) {
    private val reversalTimes = ArrayDeque<Long>()
    private var lastDir = 0

    // Finger tracking state
    private var runDir = 0
    private var anchorX = Float.NaN
    private var extremeX = 0f

    /** Feeds a discrete direction (-1 left, +1 right). Returns true when a shake completes. */
    fun onDirection(dir: Int, timeMs: Long): Boolean {
        if (dir == 0) return false
        if (lastDir != 0 && dir != lastDir) reversalTimes.addLast(timeMs)
        lastDir = dir
        while (reversalTimes.isNotEmpty() && timeMs - reversalTimes.first() > windowMs) {
            reversalTimes.removeFirst()
        }
        if (reversalTimes.size >= reversalsToTrigger) {
            reset()
            return true
        }
        return false
    }

    /**
     * Feeds a pointer X position. A run only counts once the finger travelled [minTravelPx] away
     * from the last turning point, so jitter never registers as shaking.
     */
    fun onPointerX(x: Float, timeMs: Long, minTravelPx: Float): Boolean {
        if (anchorX.isNaN()) {
            anchorX = x
            extremeX = x
            return false
        }
        if (runDir == 0) {
            val d = x - anchorX
            if (abs(d) >= minTravelPx) {
                runDir = d.sign.toInt()
                extremeX = x
                return onDirection(runDir, timeMs)
            }
            return false
        }
        val d = x - extremeX
        if (d.sign.toInt() == runDir) {
            extremeX = x
            return false
        }
        if (abs(d) >= minTravelPx) {
            runDir = -runDir
            extremeX = x
            return onDirection(runDir, timeMs)
        }
        return false
    }

    /** Ends a finger stroke; reversals already counted stay inside their time window. */
    fun onPointerUp() {
        runDir = 0
        anchorX = Float.NaN
    }

    fun reset() {
        reversalTimes.clear()
        lastDir = 0
        onPointerUp()
    }
}

private fun phase(t: Float, start: Float, end: Float): Float {
    val x = ((t - start) / (end - start).coerceAtLeast(1e-5f)).coerceIn(0f, 1f)
    return x * x * (3f - 2f * x)
}

/**
 * Timeline of the shake easter egg on the hero page, as pure functions of the normalized
 * progress `t` in [0, 1] (duration [com.prismhub.app.ui.theme.PrismMotion.Duration.CAT_EASTER]).
 *
 * 1. Hero items fall with gravity, the cat head travels to the stage center and grows.
 * 2. A body materializes below it from prismatic colors that settle into white, sitting.
 * 3. Only the paw on the viewer's right lifts (the other one stays resting), the face turns ~30° to the
 *    left and both eyes close into "^ ^".
 * 4. That paw waves maneki-neko style (slowed by [WAVE_SLOWDOWN]), then holds still, raised,
 *    for [HOLD_AFTER_WAVE_MS].
 * 5. At [PORTAL_AT] the portal opens from the cat into the hub while the body dissolves into light.
 */
object CatEasterChoreography {
    const val FALL_END = 0.16f
    const val WAVE_START = 0.54f
    const val WAVE_END = 0.86f
    const val WAVE_CYCLES = 5f
    const val HEAD_TURN_DEGREES = 30f
    const val WAVE_DEGREES = 58f
    /** Pause after the wave (paw still raised) before the cat lets go and the portal opens. */
    const val HOLD_AFTER_WAVE_MS = 150L

    /**
     * The wave segment ([WAVE_START]..[WAVE_END]) plays this much slower in absolute time than the
     * rest of the timeline, so each paw swing lasts 1.35× as long; nothing else in it moves.
     */
    const val WAVE_SLOWDOWN = 1.35f

    /** The paw raise ([RAISE_START]..[RAISE_END]) plays 20% slower in absolute time. */
    const val RAISE_START = 0.42f
    const val RAISE_END = 0.50f
    const val RAISE_SLOWDOWN = 1.2f

    /** Progress at which the portal to the hub opens from the cat. */
    const val PORTAL_AT = 0.88f

    /** Per-item fall progress (0 resting, 1 off screen), staggered by [index]. */
    fun fall(t: Float, index: Int): Float {
        val start = 0.012f * index
        val x = ((t - start) / (FALL_END - start)).coerceIn(0f, 1f)
        return x * x // gravity: displacement grows with t²
    }

    /** Head travels from the lockup to the stage center and grows. */
    fun gatherIn(t: Float): Float = phase(t, 0.03f, 0.17f)

    /** Head travels from the stage to the intro start pose (center, intro size). */
    fun release(t: Float): Float = phase(t, 0.90f, 1.0f)

    /** The lockup wink opens back up as the head reaches the stage. */
    fun winkHold(t: Float): Float = 1f - phase(t, 0.06f, 0.13f)

    /** Body materialization: 0 nothing, 1 solid white body. */
    fun bodyForm(t: Float): Float = phase(t, 0.15f, 0.40f) * (1f - phase(t, 0.86f, 0.95f))

    /**
     * Light of the body: bright through the whole materialization, until the body has turned
     * white (≈0.40), then it fades; it flares again while the body dissolves into the portal.
     */
    fun bodyGlow(t: Float): Float {
        val inGlow = phase(t, 0.13f, 0.20f) * (1f - phase(t, 0.40f, 0.50f))
        val outGlow = phase(t, 0.85f, 0.89f) * (1f - phase(t, 0.91f, 0.96f))
        return maxOf(inGlow, outGlow)
    }

    /** Lift of the waving paw (viewer's right); the other paw always stays resting. */
    fun pawsUp(t: Float): Float = phase(t, RAISE_START, RAISE_END) * (1f - phase(t, WAVE_END, 0.90f))

    fun headTurn(t: Float): Float = phase(t, 0.46f, 0.54f) * (1f - phase(t, WAVE_END, 0.92f))

    fun eyesClosed(t: Float): Float = phase(t, 0.50f, 0.545f) * (1f - phase(t, 0.86f, 0.90f))

    /** Wave angle of the right paw in degrees (0 = paw upright). */
    fun waveAngle(t: Float): Float {
        if (t <= WAVE_START || t >= WAVE_END) return 0f
        val local = (t - WAVE_START) / (WAVE_END - WAVE_START)
        val envelope = phase(local, 0f, 0.08f) * (1f - phase(local, 0.92f, 1f))
        // 0 → full fold → 0, WAVE_CYCLES times: the paw beckons like a maneki-neko.
        val swing = 0.5f - 0.5f * cos(local * WAVE_CYCLES * 2f * PI.toFloat())
        return WAVE_DEGREES * envelope * swing
    }
}
