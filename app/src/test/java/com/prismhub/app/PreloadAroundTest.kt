package com.prismhub.app

import com.prismhub.app.ui.components.around
import org.junit.Assert.assertEquals
import org.junit.Test

class PreloadAroundTest {
    @Test
    fun `nearest first, forward before back`() {
        assertEquals(listOf(8, 3, 9, 2), around(4..7, count = 20, ahead = 2))
    }

    @Test
    fun `stays inside the list`() {
        assertEquals(listOf(3, 4), around(0..2, count = 5, ahead = 4))
        assertEquals(emptyList<Int>(), around(-3..6, count = 4, ahead = 4))
        assertEquals(emptyList<Int>(), around(IntRange.EMPTY, count = 4, ahead = 4))
    }
}
