package com.prismhub.app

import com.prismhub.app.input.ControllerAction
import com.prismhub.app.input.ControllerNavigationMath
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import org.junit.Assert.assertEquals
import org.junit.Test

class ControllerGridNavigationTest {

    @Test
    fun stepGridMovesAndClampsCorrectly() {
        assertEquals(1, ControllerNavigationMath.stepGridIndex(0, ControllerAction.MOVE_RIGHT, 6, 3))
        assertEquals(3, ControllerNavigationMath.stepGridIndex(0, ControllerAction.MOVE_DOWN, 6, 3))
        assertEquals(0, ControllerNavigationMath.stepGridIndex(0, ControllerAction.MOVE_LEFT, 6, 3))
        assertEquals(0, ControllerNavigationMath.stepGridIndex(1, ControllerAction.MOVE_UP, 6, 3))
        assertEquals(5, ControllerNavigationMath.stepGridIndex(4, ControllerAction.MOVE_DOWN, 6, 3))
    }

    @Test
    fun stepLinearClampsBounds() {
        assertEquals(0, ControllerNavigationMath.stepLinearIndex(0, ControllerAction.MOVE_LEFT, 4))
        assertEquals(1, ControllerNavigationMath.stepLinearIndex(0, ControllerAction.MOVE_RIGHT, 4))
        assertEquals(3, ControllerNavigationMath.stepLinearIndex(3, ControllerAction.MOVE_RIGHT, 4))
    }

    @Test
    fun cycleEnumWrapsSectionsAndLayouts() {
        val nextSec = ControllerNavigationMath.cycleEnum(HubSection.CONSOLES, HubSection.entries, forward = true)
        assertEquals(HubSection.GAMES, nextSec)

        val prevSec = ControllerNavigationMath.cycleEnum(HubSection.GAMES, HubSection.entries, forward = false)
        assertEquals(HubSection.CONSOLES, prevSec)

        val nextLayout = ControllerNavigationMath.cycleEnum(HubLayoutMode.CAROUSEL, HubLayoutMode.entries, forward = true)
        assertEquals(HubLayoutMode.PS5, nextLayout)
    }
}
