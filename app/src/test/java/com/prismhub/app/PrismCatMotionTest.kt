package com.prismhub.app

import com.prismhub.app.ui.components.CatEasterChoreography
import com.prismhub.app.ui.components.ShakeGestureDetector
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PrismCatMotionTest {

    @Test
    fun joystickAlternationTriggersShakeOnFourthReversal() {
        val d = ShakeGestureDetector(reversalsToTrigger = 4, windowMs = 1200L)
        val dirs = listOf(-1, 1, -1, 1)
        dirs.forEachIndexed { i, dir -> assertFalse(d.onDirection(dir, i * 150L)) }
        assertTrue(d.onDirection(-1, 600L))
    }

    @Test
    fun slowOrSameDirectionInputNeverShakes() {
        val d = ShakeGestureDetector(reversalsToTrigger = 4, windowMs = 1200L)
        repeat(10) { assertFalse(d.onDirection(1, it * 100L)) }
        val slow = ShakeGestureDetector(reversalsToTrigger = 4, windowMs = 1200L)
        listOf(-1, 1, -1, 1, -1, 1).forEachIndexed { i, dir -> assertFalse(slow.onDirection(dir, i * 700L)) }
    }

    @Test
    fun fingerShakeNeedsRealTravelAndIgnoresJitter() {
        val d = ShakeGestureDetector(reversalsToTrigger = 4, windowMs = 1200L)
        var t = 0L
        // Jitter of 5px never counts
        repeat(20) { assertFalse(d.onPointerX(if (it % 2 == 0) 100f else 105f, t, 40f)); t += 16 }
        d.onPointerUp()
        val xs = listOf(100f, 160f, 90f, 170f, 80f, 160f)
        var fired = false
        xs.forEach { x -> fired = fired || d.onPointerX(x, t, 40f); t += 60 }
        assertTrue(fired)
    }

    @Test
    fun choreographyStartsAndEndsAtRest() {
        val c = CatEasterChoreography
        for (f in listOf(c.bodyForm(0f), c.pawsUp(0f), c.headTurn(0f), c.eyesClosed(0f), c.waveAngle(0f), c.gatherIn(0f), c.release(0f))) {
            assertEquals(0f, f, 1e-4f)
        }
        for (f in listOf(c.bodyForm(1f), c.pawsUp(1f), c.headTurn(1f), c.eyesClosed(1f), c.waveAngle(1f), c.bodyGlow(1f))) {
            assertEquals(0f, f, 1e-4f)
        }
        assertEquals(1f, c.release(1f), 1e-4f)
        assertEquals(1f, c.winkHold(0f), 1e-4f)
    }

    @Test
    fun catIsFullyFormedPawsUpEyesClosedWhileWaving() {
        val c = CatEasterChoreography
        val mid = (c.WAVE_START + c.WAVE_END) / 2f
        assertEquals(1f, c.bodyForm(mid), 1e-3f)
        assertEquals(1f, c.pawsUp(mid), 1e-3f)
        assertEquals(1f, c.headTurn(mid), 1e-3f)
        assertEquals(1f, c.eyesClosed(mid), 1e-3f)
        var maxWave = 0f
        var t = c.WAVE_START
        while (t < c.WAVE_END) { maxWave = maxOf(maxWave, c.waveAngle(t)); t += 0.002f }
        assertTrue(maxWave > c.WAVE_DEGREES * 0.95f)
    }

    @Test
    fun itemsFallWithGravityAndAreGoneBeforeTheBodyForms() {
        val c = CatEasterChoreography
        assertEquals(0f, c.fall(0f, 0), 1e-4f)
        assertTrue(c.fall(0.04f, 0) < c.fall(0.08f, 0) / 2f) // accelerating
        for (i in 0..2) assertEquals(1f, c.fall(c.FALL_END, i), 1e-4f)
    }
}
