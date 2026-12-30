package com.prismhub.app.stream

import kotlin.math.abs
import kotlin.math.hypot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CatFluidTest {
    @Test
    fun `balls never jump and every trade ends in a place`() {
        val a = FloatArray(8)
        val b = FloatArray(8)
        val dt = 1f / 240f
        for (n in 0 until (CatFluid.SWAP * 24f / dt).toInt()) {
            CatFluid.swap(n * dt, a)
            CatFluid.swap((n + 1) * dt, b)
            for (j in 0 until 4) assertTrue("jump at $n", hypot(a[j * 2] - b[j * 2], a[j * 2 + 1] - b[j * 2 + 1]) < 3f)
        }
        for (k in 0 until 24) {
            CatFluid.swap(k * CatFluid.SWAP + 0.0001f, a)
            for (place in 0 until 4) {
                assertEquals(1, (0 until 4).count { abs(a[it * 2] - CatFluid.dotX(place)) < 0.01f && abs(a[it * 2 + 1]) < 0.01f })
            }
        }
    }

    @Test
    fun `the cat comes apart and everything fits the area`() {
        val f = CatFluid()
        val s = CatFluid.Scene()
        f.scene(0f, s)
        assertEquals(0, s.count)
        f.scene(CatFluid.T_CAT + 0.1f, s)
        assertTrue("drops from the silhouette", s.count > 60)
        for (n in 0 until 600) {
            f.scene(n / 100f, s)
            assertTrue(s.count <= CatFluid.MAX_PRIMS)
            for (i in 0 until s.count) for (e in 0..1) {
                val r = s.radii[i * 2 + e]
                assertTrue("out at ${n / 100f}", abs(s.ends[i * 4 + e * 2]) + r < CatFluid.AREA_W / 2)
                assertTrue("out at ${n / 100f}", abs(s.ends[i * 4 + e * 2 + 1]) + r < CatFluid.AREA_H / 2)
            }
        }
        f.scene(CatFluid.T_CAT + 1f, s)
        assertEquals(0f, s.catScale, 0f)
    }
}
