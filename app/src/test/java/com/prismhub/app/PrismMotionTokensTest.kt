package com.prismhub.app

import com.prismhub.app.ui.theme.PrismMotion
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.float
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class PrismMotionTokensTest {

    @Test
    fun motionTokensMatchCanonicalJson() {
        val candidates = listOf(
            File("docs/motion.tokens.json"),
            File("../docs/motion.tokens.json")
        )
        val tokenFile = candidates.firstOrNull { it.isFile }
        assertTrue("docs/motion.tokens.json must exist", tokenFile != null)

        val root = Json.parseToJsonElement(tokenFile!!.readText()).jsonObject

        val dur = root["duration"]!!.jsonObject
        assertEquals(dur["instant"]!!.jsonPrimitive.int, PrismMotion.Duration.INSTANT)
        assertEquals(dur["fast"]!!.jsonPrimitive.int, PrismMotion.Duration.FAST)
        assertEquals(dur["base"]!!.jsonPrimitive.int, PrismMotion.Duration.BASE)
        assertEquals(dur["slow"]!!.jsonPrimitive.int, PrismMotion.Duration.SLOW)
        assertEquals(dur["hero"]!!.jsonPrimitive.int, PrismMotion.Duration.HERO)
        assertEquals(dur["intro"]!!.jsonPrimitive.int, PrismMotion.Duration.INTRO)
        assertEquals(dur["catEaster"]!!.jsonPrimitive.int, PrismMotion.Duration.CAT_EASTER)

        val spring = root["spring"]!!.jsonObject
        val tactile = spring["tactile"]!!.jsonObject
        assertEquals(tactile["stiffness"]!!.jsonPrimitive.float, PrismMotion.SpringParams.TACTILE_STIFFNESS, 0.01f)
        assertEquals(tactile["damping"]!!.jsonPrimitive.float, PrismMotion.SpringParams.TACTILE_DAMPING, 0.01f)

        val carousel = spring["carousel"]!!.jsonObject
        assertEquals(carousel["stiffness"]!!.jsonPrimitive.float, PrismMotion.SpringParams.CAROUSEL_STIFFNESS, 0.01f)
        assertEquals(carousel["damping"]!!.jsonPrimitive.float, PrismMotion.SpringParams.CAROUSEL_DAMPING, 0.01f)

        val expand = spring["expand"]!!.jsonObject
        assertEquals(expand["stiffness"]!!.jsonPrimitive.float, PrismMotion.SpringParams.EXPAND_STIFFNESS, 0.01f)
        assertEquals(expand["damping"]!!.jsonPrimitive.float, PrismMotion.SpringParams.EXPAND_DAMPING, 0.01f)

        val blur = root["blur"]!!.jsonObject
        assertEquals(blur["enter"]!!.jsonPrimitive.float, PrismMotion.Blur.ENTER, 0.01f)
        assertEquals(blur["exit"]!!.jsonPrimitive.float, PrismMotion.Blur.EXIT, 0.01f)

        val scale = root["scale"]!!.jsonObject
        assertEquals(scale["enter"]!!.jsonPrimitive.float, PrismMotion.Scale.ENTER, 0.001f)
        assertEquals(scale["carouselSide"]!!.jsonPrimitive.float, PrismMotion.Scale.CAROUSEL_SIDE, 0.001f)

        val gesture = root["gesture"]!!.jsonObject
        assertEquals(gesture["commitDistance"]!!.jsonPrimitive.float, PrismMotion.Gesture.COMMIT_DISTANCE, 0.001f)
        assertEquals(gesture["commitVelocity"]!!.jsonPrimitive.float, PrismMotion.Gesture.COMMIT_VELOCITY, 0.01f)
        assertEquals(gesture["rubberBand"]!!.jsonPrimitive.float, PrismMotion.Gesture.RUBBER_BAND, 0.001f)
    }
}
