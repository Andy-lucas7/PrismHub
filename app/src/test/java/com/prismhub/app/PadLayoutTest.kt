package com.prismhub.app

import com.prismhub.app.stream.PadElement
import com.prismhub.app.stream.PadKind
import com.prismhub.app.stream.PadStyle
import com.prismhub.app.stream.ShownGame
import com.prismhub.app.stream.StreamPrefs
import com.prismhub.app.stream.defaultLayout
import com.prismhub.app.stream.withSystemButtons
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class PadLayoutTest {
    @Test
    fun menuInTheMiddleAndMouseToggleToTheRightCoverNothing() {
        // Landscape phones in dp, with and without a camera cutout
        for ((w, h, cut) in listOf(Triple(732f, 360f, 0), Triple(872f, 392f, 34), Triple(960f, 432f, 0))) {
            val all = defaultLayout(w, h, cut, 0, 1f, 1f)
            val system = all.filter { it.kind == PadKind.MENU || it.kind == PadKind.MOUSE_MODE || it.kind == PadKind.OVERLAY }
            assertEquals(3, system.size)
            assertEquals(.5f, system.single { it.kind == PadKind.MENU }.x, .001f)
            val toggle = system.single { it.kind == PadKind.MOUSE_MODE }
            assertEquals(132f, toggle.x * w - w / 2, .5f)
            val overlay = system.single { it.kind == PadKind.OVERLAY }
            assertEquals(-132f, overlay.x * w - w / 2, .5f)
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
        assertTrue(once.any { it.kind == PadKind.MENU })
    }

    @Test
    fun aGameUsesItsConsoleUntilAnotherIsPickedInIt() {
        val prefs = StreamPrefs()
        val zelda = ShownGame("rom:oot", "Ocarina of Time", "n64")
        assertEquals(PadStyle.SWITCH, prefs.styleFor(zelda))
        assertEquals(PadStyle.XBOX, prefs.styleFor(ShownGame("steam:1", "Jogo", "pc")))
        val picked = prefs.withStyle(zelda, PadStyle.PS5)
        assertEquals(PadStyle.PS5, picked.styleFor(zelda))
        assertEquals(PadStyle.XBOX, picked.styleFor(null))
        assertEquals(prefs, picked.withStyle(zelda, null))
    }

    @Test
    fun thePcSeesAPlayStationPadOnlyWhenPs5WasPickedByHand() {
        val ps2 = ShownGame("rom:ps2", "Jogo", "ps2")
        val prefs = StreamPrefs()
        assertEquals(PadStyle.PS5, prefs.styleFor(ps2))
        assertEquals(false, prefs.playStationFor(ps2))
        val picked = prefs.withStyle(ps2, PadStyle.PS5)
        assertEquals(true, picked.playStationFor(ps2))
        assertEquals(false, picked.withPlayStation(ps2, false).playStationFor(ps2))
        assertEquals(false, picked.playStationFor(null))
        assertEquals(true, prefs.withStyle(null, PadStyle.PS5).playStationFor(null))
    }

    @Test
    fun aGameKeepsItsOwnLayout() {
        val game = ShownGame("a", "A", "pc")
        val own = listOf(PadElement(PadKind.DPAD, .2f, .7f, 120f, 120f))
        val prefs = StreamPrefs().withLayout(game, own)
        assertEquals(own, prefs.layoutFor(game))
        assertEquals(null, prefs.layoutFor(null))
        assertEquals(null, prefs.layoutFor(ShownGame("b", "B", "pc")))
    }
}
