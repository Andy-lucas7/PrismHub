package com.prismhub.app

import com.prismhub.app.stream.ActionType
import com.prismhub.app.stream.PadElement
import com.prismhub.app.stream.PadKind
import com.prismhub.app.stream.defaultLayout
import com.prismhub.app.stream.withSystemButtons
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class PadLayoutTest {
    @Test
    fun homeInTheMiddleAndMouseToggleToTheRightCoverNothing() {
        // Landscape phones in dp, with and without a camera cutout
        for ((w, h, cut) in listOf(Triple(732f, 360f, 0), Triple(872f, 392f, 34), Triple(960f, 432f, 0))) {
            val all = defaultLayout(w, h, cut, 0, 1f, 1f)
            val system = all.filter { it.home || it.kind == PadKind.MOUSE_MODE }
            assertEquals(2, system.size)
            val home = system.single { it.home }
            assertEquals(.5f, home.x, .001f)
            assertTrue("under the menu handle at $w x $h", home.y * h - home.h / 2 >= 30f)
            val toggle = system.single { it.kind == PadKind.MOUSE_MODE }
            assertEquals(132f, toggle.x * w - w / 2, .5f)
            for (s in system) {
                for (o in all - s) assertTrue(
                    "$s over $o at $w x $h",
                    abs(s.x - o.x) * w >= (s.w + o.w) / 2 || abs(s.y - o.y) * h >= (s.h + o.h) / 2
                )
            }
        }
    }

    @Test
    fun anEditedLayoutReceivesBothOnce() {
        val edited = listOf(PadElement(PadKind.DPAD, .2f, .7f, 120f, 120f))
        val once = edited.withSystemButtons()
        assertEquals(3, once.size)
        assertEquals(once, once.withSystemButtons())
        assertTrue(once.any { it.home && it.actions.single().type == ActionType.PAD })
    }
}
