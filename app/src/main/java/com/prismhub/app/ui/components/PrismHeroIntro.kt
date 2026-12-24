package com.prismhub.app.ui.components

import androidx.compose.runtime.mutableFloatStateOf
import kotlin.math.sin
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.widthIn
import androidx.compose.animation.core.spring
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import com.prismhub.app.audio.SaberHum
import com.prismhub.app.input.InputMode
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.audio.Sfx
import com.prismhub.app.audio.PrismSounds
import android.graphics.RuntimeShader
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.hypot

/** Longest the intro waits for its sound before starting silent (first run renders the WAVs). */
private const val INTRO_SOUND_WAIT_MS = 1500L

private const val HERO_BEAM_AGSL = """
    uniform float2 uResolution;
    uniform float2 uConvergeTarget;
    uniform float2 uTitleCenter;
    uniform float uTime;
    uniform float uAmbientAngle;
    uniform float2 uLightOffset;

    float spotlightCone(float2 uv, float2 origin, float2 aim, float startSigma, float endSigma) {
        float2 seg = aim - origin;
        float lenSq = max(dot(seg, seg), 0.0001);
        float len = sqrt(lenSq);
        float2 dir = seg / len;
        float along = dot(uv - origin, dir);
        float h = clamp(along / len, 0.0, 1.18);
        float2 proj = origin + dir * (h * len);
        float dPerp = length(uv - proj);
        float sigma = mix(startSigma, endSigma, clamp(h, 0.0, 1.0));
        float radialCone = exp(-(dPerp * dPerp) / max(2.0 * sigma * sigma, 0.0005));
        float axialFade = smoothstep(-0.08, 0.22, h) * (0.28 + 0.72 * smoothstep(0.0, 1.0, h));
        float focusPool = exp(-dot(uv - aim, uv - aim) / max(2.2 * endSigma * endSigma, 0.002));
        return radialCone * axialFade * 0.75 + focusPool * 0.55;
    }

    float revolvingSpotlight(float2 uvTitle, float angle, float2 axisScale, float sigmaLong, float sigmaCross) {
        float c = cos(angle);
        float s = sin(angle);
        float2 orbPos = float2(c * axisScale.x, s * axisScale.y);
        float2 d = uvTitle - orbPos;
        float2 beamDir = normalize(-orbPos + float2(s * 0.14, -c * 0.14));
        float projAlong = dot(d, beamDir);
        float projCross = d.x * (-beamDir.y) + d.y * beamDir.x;
        float longFalloff = exp(-(projAlong * projAlong) / max(2.0 * sigmaLong * sigmaLong, 0.002));
        float crossFalloff = exp(-(projCross * projCross) / max(2.0 * sigmaCross * sigmaCross, 0.002));
        float halo = exp(-dot(d, d) / max(2.0 * sigmaCross * sigmaCross * 1.8, 0.002));
        return longFalloff * crossFalloff * 0.85 + halo * 0.40;
    }

    half4 main(float2 fragCoord) {
        float minDim = max(min(uResolution.x, uResolution.y), 1.0);
        float2 uv = (fragCoord - uConvergeTarget) / minDim;

        float conv = clamp(uTime / 0.22, 0.0, 1.0);
        float easeConv = conv * conv * (3.0 - 2.0 * conv);
        float uniteGlow = smoothstep(0.15, 0.24, uTime);
        float introFadeOut = 1.0 - smoothstep(0.20, 0.36, uTime);

        float2 c1 = (float2(0.0, 0.0) - uConvergeTarget) / minDim * 1.05;
        float2 c2 = (float2(uResolution.x, 0.0) - uConvergeTarget) / minDim * 1.05;
        float2 c3 = (float2(0.0, uResolution.y) - uConvergeTarget) / minDim * 1.05;
        float2 c4 = (uResolution - uConvergeTarget) / minDim * 1.05;

        float2 aim1 = mix(c1 * 0.42, float2(-0.02, -0.02), easeConv);
        float2 aim2 = mix(c2 * 0.42, float2( 0.03, -0.02), easeConv);
        float2 aim3 = mix(c3 * 0.42, float2(-0.02,  0.03), easeConv);
        float2 aim4 = mix(c4 * 0.42, float2( 0.03,  0.02), easeConv);

        float startSig = mix(0.22, 0.16, easeConv);
        float endSig = mix(0.18, 0.105, easeConv);

        float s1 = spotlightCone(uv, c1, aim1, startSig, endSig);
        float s2 = spotlightCone(uv, c2, aim2, startSig, endSig);
        float s3 = spotlightCone(uv, c3, aim3, startSig, endSig);
        float s4 = spotlightCone(uv, c4, aim4, startSig, endSig);

        float3 introCol = float3(0.0);
        introCol += float3(0.00, 0.88, 1.00) * s1 * 0.56;
        introCol += float3(0.55, 0.36, 0.96) * s2 * 0.56;
        introCol += float3(0.23, 0.51, 0.96) * s3 * 0.56;
        introCol += float3(0.95, 0.25, 0.48) * s4 * 0.56;

        float pool = exp(-dot(uv, uv) / 0.045);
        introCol += float3(0.65, 0.82, 1.00) * pool * uniteGlow * 0.40;
        introCol *= introFadeOut;

        float ambientFade = smoothstep(0.30, 0.65, uTime);
        float2 uvTitle = (fragCoord - uTitleCenter) / minDim - uLightOffset;

        // uAmbientAngle runs 0..2π over one long cycle. Every term below uses a whole
        // multiple of it, so the end of a cycle matches its start exactly: no seam.
        float a = uAmbientAngle;
        // Orbits breathe in and out
        float2 o1 = float2(0.32, 0.13) * (1.0 + 0.14 * sin(a * 2.0));
        float2 o2 = float2(0.36, 0.15) * (1.0 + 0.12 * sin(a * 3.0 + 1.3));
        float2 o3 = float2(0.28, 0.11) * (1.0 + 0.16 * sin(a * 2.0 + 2.6));
        float2 o4 = float2(0.38, 0.16) * (1.0 + 0.10 * sin(a * 1.0 + 4.0));
        float r1 = revolvingSpotlight(uvTitle,  a * 4.0,        o1, 0.36, 0.16);
        float r2 = revolvingSpotlight(uvTitle, -a * 3.0 + 2.1,  o2, 0.40, 0.18);
        float r3 = revolvingSpotlight(uvTitle,  a * 5.0 + 4.2,  o3, 0.34, 0.15);
        float r4 = revolvingSpotlight(uvTitle, -a * 2.0 + 5.2,  o4, 0.42, 0.19);

        // Each light pulses gently on its own rhythm
        float p1 = 0.80 + 0.28 * sin(a * 6.0);
        float p2 = 0.80 + 0.28 * sin(a * 5.0 + 1.7);
        float p3 = 0.80 + 0.28 * sin(a * 7.0 + 3.1);
        float p4 = 0.80 + 0.28 * sin(a * 4.0 + 4.6);

        // Colours drift a little around their hue
        float drift = sin(a * 1.0);
        float3 cyan    = mix(float3(0.00, 0.84, 1.00), float3(0.10, 0.70, 1.00), 0.5 + 0.5 * drift);
        float3 violet  = mix(float3(0.56, 0.34, 0.96), float3(0.70, 0.30, 0.95), 0.5 - 0.5 * drift);
        float3 magenta = mix(float3(0.92, 0.24, 0.50), float3(0.98, 0.32, 0.62), 0.5 + 0.5 * sin(a * 2.0));
        float3 blue    = mix(float3(0.22, 0.48, 0.98), float3(0.30, 0.40, 1.00), 0.5 - 0.5 * sin(a * 2.0));

        float3 ambientCol = float3(0.0);
        ambientCol += cyan    * r1 * 0.32 * p1;
        ambientCol += violet  * r2 * 0.32 * p2;
        ambientCol += magenta * r3 * 0.28 * p3;
        ambientCol += blue    * r4 * 0.28 * p4;
        // Soft glow breathing behind the title
        float core = exp(-dot(uvTitle, uvTitle) / 0.03);
        ambientCol += float3(0.62, 0.70, 1.00) * core * (0.10 + 0.07 * sin(a * 3.0 + 0.5));
        ambientCol *= ambientFade;

        float3 total = clamp(introCol + ambientCol, 0.0, 1.0);
        return half4(half3(total), 1.0);
    }
"""

private const val PORTAL_MASK_AGSL = """
    uniform float2 uCenter;
    uniform float uRadius;
    uniform float uFeather;

    half4 main(float2 fragCoord) {
        float dist = distance(fragCoord, uCenter);
        float keepAlpha = smoothstep(uRadius - uFeather, uRadius + uFeather, dist);
        return half4(0.0, 0.0, 0.0, half(keepAlpha));
    }
"""

private fun smoothPhase(t: Float, start: Float, end: Float): Float {
    val x = ((t - start) / (end - start).coerceAtLeast(1e-5f)).coerceIn(0f, 1f)
    return x * x * (3f - 2f * x)
}

@Composable
private fun HeroBeamBackground(
    beamShader: RuntimeShader,
    t: () -> Float,
    sweepProg: () -> Float,
    reducedMotion: Boolean,
    lightOffset: () -> Offset = { Offset.Zero }
) {
    val ambientAngle: State<Float>? = if (reducedMotion) {
        null
    } else {
        val ambientTransition = rememberInfiniteTransition(label = "HeroAmbientSpotlights")
        ambientTransition.animateFloat(
            initialValue = 0f,
            targetValue = 6.2831855f,
            animationSpec = infiniteRepeatable(
                // One seamless cycle: the shader turns each light a whole number of times
                animation = tween(durationMillis = 36000, easing = LinearEasing),
                repeatMode = RepeatMode.Restart
            ),
            label = "AmbientSpotlightAngle"
        )
    }
    Canvas(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black)
    ) {
        val w = size.width.coerceAtLeast(1f)
        val h = size.height.coerceAtLeast(1f)
        beamShader.setFloatUniform("uResolution", w, h)
        beamShader.setFloatUniform("uConvergeTarget", w * 0.5f, h * 0.42f)
        beamShader.setFloatUniform("uTitleCenter", w * 0.5f, lerp(h * 0.42f, h * 0.28f, sweepProg()))
        beamShader.setFloatUniform("uTime", t())
        beamShader.setFloatUniform("uAmbientAngle", ambientAngle?.value ?: 0f)
        val lo = lightOffset()
        beamShader.setFloatUniform("uLightOffset", lo.x, lo.y)
        drawRect(brush = ShaderBrush(beamShader))
    }
}

private object HeroTimeline {
    const val CAT_IGNITE_START = 0.13f
    const val CAT_READY = 0.22f
    const val SLIDE_START = 0.38f
    /** The right eye closes only as the cat starts sliding into the lockup, over 620 ms. */
    const val WINK_LENGTH = 620f / PrismMotion.Duration.INTRO
    const val SLIDE_END = 0.64f
    const val SWEEP_START = 0.50f
    const val SWEEP_END = 0.84f
    const val CTA_START = 0.78f
    const val CTA_END = 0.98f
    const val SETTLED = 0.82f
}

@Composable
fun PrismHeroIntro(
    controllerEnterSignal: Int = 0,
    stick: kotlinx.coroutines.flow.StateFlow<Pair<Float, Float>>? = null,
    onIntroSettled: () -> Unit = {},
    onEnterComplete: () -> Unit
) {
    val ctx = LocalContext.current
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val textMeasurer = rememberTextMeasurer()
    val reducedMotion = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }

    val timeline = remember { Animatable(0f) }
    val revealProgress = remember { Animatable(0f) }
    var isEntering by remember { mutableStateOf(false) }
    var introStream by remember { mutableIntStateOf(0) }
    var introSettledNotified by remember { mutableStateOf(false) }
    var heroOriginInRoot by remember { mutableStateOf(Offset.Zero) }
    var buttonCenterInRoot by remember { mutableStateOf(Offset.Unspecified) }
    // After the shake easter egg the portal opens from the cat instead of the CTA
    var portalFromCat by remember { mutableStateOf(false) }

    // Lines of light, peace and a hero's heart, with Revelation 22:13 at the centre
    val phrases = remember {
        listOf(
            "You are the light of the world." to "JESUS",
            "Luminous beings are we, not this crude matter." to "YODA",
            "All we have to decide is what to do with the time that is given us." to "GANDALF",
            "There's some good in this world, and it's worth fighting for." to "SAMWISE GAMGEE",
            "Hope is like the sun. If you only believe in it when you can see it, you'll never make it through the night." to "LEIA ORGANA",
            "Happiness can be found even in the darkest of times, if one only remembers to turn on the light." to "ALBUS DUMBLEDORE",
            "Even the smallest person can change the course of the future." to "GALADRIEL",
            "There is always hope." to "ARAGORN",
            "Courage, dear heart." to "ASLAN",
            "I am Alpha and Omega, the beginning and the end, the first and the last." to "REV 22:13",
            "They only lack the light to show the way." to "JOR-EL",
            "In the darkest times, hope is something you give yourself." to "UNCLE IROH",
            "Only love will truly save the world." to "DIANA PRINCE",
            "Freedom is the right of all sentient beings." to "OPTIMUS PRIME",
            "You are who you choose to be." to "THE IRON GIANT",
            "Anyone can wear the mask." to "MILES MORALES",
            "If we're kind and polite, the world will be right." to "PADDINGTON",
            "Remember who you are." to "MUFASA"
        )
    }
    var phraseIndex by remember { mutableIntStateOf(0) }

    val beamShader = remember { RuntimeShader(HERO_BEAM_AGSL) }
    val portalShader = remember { RuntimeShader(PORTAL_MASK_AGSL) }

    val baseTextStyle = remember {
        TextStyle(
            fontFamily = PrismFonts.Outfit,
            fontSize = 52.sp,
            fontWeight = FontWeight.ExtraLight, // 200
            letterSpacing = (-0.6).sp
        )
    }

    val fullLayout = remember(textMeasurer, baseTextStyle) {
        textMeasurer.measure(AnnotatedString("PrismHub"), style = baseTextStyle)
    }
    val fullW = fullLayout.size.width.toFloat().coerceAtLeast(1f)
    val fullH = fullLayout.size.height.toFloat().coerceAtLeast(1f)

    // ── Easter egg 2: shake hard and the page trembles, everything falls, a little
    //    the cat takes the stage, grows a prismatic body, sits, waves maneki-neko style,
    //    then the portal opens from the cat straight into the hub ─────────────────
    var eggStage by remember { mutableIntStateOf(0) }
    var frameT by remember { mutableFloatStateOf(0f) }
    val shakeAmp = remember { Animatable(0f) }
    val fall = remember { Animatable(0f) }
    val easter = remember { Animatable(0f) }

    fun skipIntro() {
        // The boot sound is timed to the animation: skipping cuts it
        PrismSounds.stop(introStream)
        introStream = 0
        if (!introSettledNotified) {
            introSettledNotified = true
            onIntroSettled()
        }
        scope.launch { timeline.snapTo(1f) }
    }

    fun launchPortal() {
        if (isEntering) return
        isEntering = true
        PrismSounds.stop(introStream)
        introStream = 0
        PrismSounds.play(Sfx.ENTER)
        if (!introSettledNotified) {
            introSettledNotified = true
            onIntroSettled()
        }
        if (reducedMotion) {
            onEnterComplete()
            return
        }
        var completed = false
        scope.launch {
            revealProgress.animateTo(
                targetValue = 1f,
                animationSpec = tween(durationMillis = PrismMotion.Duration.HERO, easing = FastOutSlowInEasing)
            ) {
                if (!completed && value >= 0.99f) {
                    completed = true
                    onEnterComplete()
                }
            }
            if (!completed) {
                completed = true
                onEnterComplete()
            }
        }
    }

    suspend fun playEasterEgg() {
        shakeAmp.animateTo(1f, tween(900, easing = FastOutSlowInEasing))
        PrismSounds.play(Sfx.BACK)
        scope.launch { shakeAmp.animateTo(0f, tween(450)) }
        fall.animateTo(1f, tween(850, easing = androidx.compose.animation.core.FastOutLinearInEasing))
        eggStage = 2
        PrismSounds.play(Sfx.OPEN)
        easter.snapTo(0f)
        // Right after the wave the portal opens from the cat and the hub comes in
        // (no return to the hero); the body keeps dissolving into light meanwhile.
        val total = PrismMotion.Duration.CAT_EASTER
        suspend fun segment(from: Float, to: Float, slowdown: Float = 1f) {
            easter.animateTo(to, tween(durationMillis = ((to - from) * total * slowdown).toInt(), easing = LinearEasing))
        }
        segment(0f, CatEasterChoreography.RAISE_START)
        // The paw rises 20% slower
        segment(CatEasterChoreography.RAISE_START, CatEasterChoreography.RAISE_END, CatEasterChoreography.RAISE_SLOWDOWN)
        segment(CatEasterChoreography.RAISE_END, CatEasterChoreography.WAVE_START)
        // The paw swings 35% slower: only the wave segment is stretched in time
        easter.animateTo(
            CatEasterChoreography.WAVE_END,
            tween(
                durationMillis = ((CatEasterChoreography.WAVE_END - CatEasterChoreography.WAVE_START) *
                    total * CatEasterChoreography.WAVE_SLOWDOWN).toInt(),
                easing = LinearEasing
            )
        )
        // Hold the finished wave (paw up, ^ ^ eyes) before letting go
        delay(CatEasterChoreography.HOLD_AFTER_WAVE_MS)
        easter.animateTo(
            1f,
            tween(durationMillis = ((1f - CatEasterChoreography.WAVE_END) * total).toInt(), easing = LinearEasing)
        ) {
            if (value >= CatEasterChoreography.PORTAL_AT && !isEntering) {
                portalFromCat = true
                launchPortal()
            }
        }
        if (!isEntering) {
            portalFromCat = true
            launchPortal()
        }
    }

    // Only presses made during this intro count (the counter lives on in the hub)
    val signalAtStart = remember { controllerEnterSignal }
    LaunchedEffect(controllerEnterSignal) {
        if (controllerEnterSignal > signalAtStart && eggStage == 0) {
            launchPortal() // any button skips straight to the hub
        }
    }

    LaunchedEffect(Unit) {
        if (reducedMotion) {
            onIntroSettled()
            onEnterComplete()
            return@LaunchedEffect
        }
        // The intro music is synced to the timeline: start both together once the sample is
        // loaded (cached after the first run, so the wait is usually a few ms)
        val stream = PrismSounds.playWhenReady(Sfx.INTRO, timeoutMs = INTRO_SOUND_WAIT_MS)
        if (isEntering) PrismSounds.stop(stream) else introStream = stream
        timeline.animateTo(
            targetValue = 1f,
            animationSpec = tween(durationMillis = PrismMotion.Duration.INTRO, easing = LinearEasing)
        ) {
            if (!introSettledNotified && value >= HeroTimeline.SETTLED) {
                introSettledNotified = true
                onIntroSettled()
            }
        }
        if (!introSettledNotified) {
            introSettledNotified = true
            onIntroSettled()
        }
    }

    val t = timeline.value
    val e = easter.value
    val catIgnite = smoothPhase(t, HeroTimeline.CAT_IGNITE_START, HeroTimeline.CAT_READY)
    val winkProg = smoothPhase(t, HeroTimeline.SLIDE_START, HeroTimeline.SLIDE_START + HeroTimeline.WINK_LENGTH)
    val slideProg = smoothPhase(t, HeroTimeline.SLIDE_START, HeroTimeline.SLIDE_END)
    val sweepProg = smoothPhase(t, HeroTimeline.SWEEP_START, HeroTimeline.SWEEP_END)
    val btnProg = smoothPhase(t, HeroTimeline.CTA_START, HeroTimeline.CTA_END)
    val easterActive = eggStage == 2

    val taglineVisible = btnProg > 0.05f
    LaunchedEffect(taglineVisible) {
        if (!taglineVisible) return@LaunchedEffect
        while (true) {
            delay(3000L) // each line stays 3 s
            phraseIndex = (phraseIndex + 1) % phrases.size
        }
    }

    // ── Easter egg: the finger or the stick pull the lights around; a live saber hum
    //    ("won", "wan", "wen") follows the movement ───────────────────────────────
    var dragPx by remember { mutableStateOf(Offset.Zero) }
    val minDimPx = with(density) { 360.dp.toPx() }
    val lightRange = 0.48f
    // Light position lives outside composition: a spring integrated every frame and read
    // only when the background draws, so moving the finger never recomposes the page.
    var lightPos by remember { mutableStateOf(Offset.Zero) }
    DisposableEffect(reducedMotion) {
        if (!reducedMotion) SaberHum.start()
        onDispose { SaberHum.stop() }
    }
    LaunchedEffect(Unit) {
        var lastRaw = Offset.Zero
        var shakeEnergy = 0f
        var last = Offset.Zero
        var lastNs = 0L
        var speed = 0f
        var vel = Offset.Zero
        while (true) {
            withFrameNanos { now ->
                val dt = if (lastNs == 0L) 0.016f else ((now - lastNs) / 1e9f).coerceIn(0.001f, 0.05f)
                lastNs = now
                val (sx, sy) = stick?.value ?: (0f to 0f)
                val raw = Offset(sx, sy) * 0.42f + dragPx / minDimPx * 0.9f
                val target = Offset(raw.x.coerceIn(-lightRange, lightRange), raw.y.coerceIn(-lightRange, lightRange))
                // Slightly under-damped spring: follows smoothly, with a little float
                val k = 90f
                val c = 2f * kotlin.math.sqrt(k) * 0.72f
                val acc = (target - lightPos) * k - vel * c
                vel += acc * dt
                lightPos += vel * dt

                val cur = target
                val inst = (cur - last).getDistance() / dt
                last = cur
                speed += (inst - speed) * 0.25f
                val reach = cur.getDistance() / lightRange
                SaberHum.update(
                    gain = (speed * 0.3f + reach * 0.22f).coerceIn(0f, 1f),
                    vowel = cur.x / lightRange,
                    pitch = -cur.y / lightRange
                )
                frameT += dt
                // Shake detector on the raw (unclamped) movement
                val rawSpeed = (raw - lastRaw).getDistance() / dt
                lastRaw = raw
                shakeEnergy = shakeEnergy * kotlin.math.exp(-dt * 0.9f) + (rawSpeed - 1.6f).coerceAtLeast(0f) * dt
                if (shakeEnergy > 2.2f && eggStage == 0 && !isEntering && timeline.value >= 0.98f) {
                    eggStage = 1
                    scope.launch { playEasterEgg() }
                }
            }
        }
    }

    val needsPortalOffscreen = isEntering || revealProgress.value > 0.001f
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .onGloballyPositioned { coords -> heroOriginInRoot = coords.positionInRoot() }
            .graphicsLayer {
                val a = shakeAmp.value
                if (a > 0f) {
                    val px = 11.dp.toPx() * a
                    translationX = (sin(frameT * 71f) + 0.6f * sin(frameT * 113f)) * px
                    translationY = (sin(frameT * 89f + 1f) + 0.6f * sin(frameT * 131f)) * px * 0.8f
                    rotationZ = sin(frameT * 97f) * 1.4f * a
                    scaleX = 1f + 0.05f * a
                    scaleY = 1f + 0.05f * a
                }
            }
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    var pressAt: Offset? = null
                    while (true) {
                        val event = awaitPointerEvent()
                        val pos = event.changes.firstOrNull()?.position
                        when (event.type) {
                            PointerEventType.Press -> pressAt = pos
                            PointerEventType.Move -> {
                                val start = pressAt
                                if (start != null && pos != null) dragPx = pos - start
                            }
                            PointerEventType.Release -> {
                                // A tap (not a drag, which plays with the cat) skips straight to the hub
                                val tapped = pressAt != null && dragPx.getDistance() < 30f
                                pressAt = null
                                dragPx = Offset.Zero
                                if (tapped && eggStage == 0 && !isEntering) launchPortal()
                            }
                        }
                    }
                }
            }
            .graphicsLayer {
                compositingStrategy = if (needsPortalOffscreen) {
                    CompositingStrategy.Offscreen
                } else {
                    CompositingStrategy.Auto
                }
            }
            .drawWithContent {
                drawContent()
                val rp = revealProgress.value
                if (rp > 0.001f) {
                    val center = if (portalFromCat) {
                        // Centre of the sitting cat on the stage (same layout as the figure below)
                        val stage = kotlin.math.min(size.width * 0.30f, size.height * 0.36f)
                        val headCy = (size.height - stage * PrismCatFigureSpace.SITTING_HEIGHT) * 0.5f + stage * 0.5f
                        Offset(size.width * 0.5f, headCy + stage * 0.55f)
                    } else if (buttonCenterInRoot != Offset.Unspecified) {
                        buttonCenterInRoot - heroOriginInRoot
                    } else {
                        Offset(size.width * 0.5f, size.height * 0.80f)
                    }
                    val featherWidth = 120f
                    val maxRadius = hypot(size.width, size.height) * 1.25f
                    val currentRadius = lerp(-featherWidth, maxRadius, rp)
                    portalShader.setFloatUniform("uCenter", center.x, center.y)
                    portalShader.setFloatUniform("uRadius", currentRadius)
                    portalShader.setFloatUniform("uFeather", featherWidth)
                    drawRect(brush = ShaderBrush(portalShader), blendMode = BlendMode.DstIn)
                }
            }
    ) {
        val screenW = constraints.maxWidth.toFloat().coerceAtLeast(1f)
        val screenH = constraints.maxHeight.toFloat().coerceAtLeast(1f)

        fun Modifier.fallAway(spin: Float, lag: Float): Modifier = graphicsLayer {
            val f = ((fall.value - lag) / (1f - lag)).coerceIn(0f, 1f)
            translationY = f * f * screenH * 1.25f
            rotationZ = f * spin
        }

        val wordScale = lerp(0.92f, 1.0f, sweepProg)
        val titleCenterY = lerp(screenH * 0.42f, screenH * 0.28f, sweepProg)
        val brandTopY = titleCenterY - fullH * 0.5f

        HeroBeamBackground(
            beamShader = beamShader,
            t = { timeline.value },
            sweepProg = { smoothPhase(timeline.value, HeroTimeline.SWEEP_START, HeroTimeline.SWEEP_END) },
            reducedMotion = reducedMotion,
            lightOffset = { lightPos }
        )

        // Lockup: [cat] PrismHub. The cat lights up where the P used to, opens both eyes,
        // winks, then slides left while the full name is revealed to its right.
        val catLock = fullH * 1.02f
        val catGap = catLock * 0.16f
        val lockLeft = (screenW - (catLock + catGap + fullW)) * 0.5f
        val wordFinalLeft = lockLeft + catLock + catGap

        val slideRightPx = with(density) { 42.dp.toPx() }
        val wordLeft = lerp(wordFinalLeft + slideRightPx, wordFinalLeft, slideProg)
        val wordBlurDp = (16f * (1f - slideProg)).dp

        val featherW = fullW * 0.65f
        val revealEndX = lerp(0f, fullW + featherW * 1.15f, slideProg)
        val revealStartX = revealEndX - featherW

        val wordColorToWhiteBrush = remember(revealStartX, revealEndX) {
            Brush.horizontalGradient(
                0.00f to Color.White,
                0.28f to Color(0xFF00E5FF),
                0.56f to Color(0xFF8B5CF6),
                0.80f to Color(0xFFF43F5E),
                1.00f to Color.Transparent,
                startX = revealStartX,
                endX = revealEndX
            )
        }
        val wordWhiteShadow = remember(slideProg) {
            Shadow(
                color = Color.White.copy(alpha = 0.35f * slideProg),
                offset = Offset.Zero,
                blurRadius = 14f
            )
        }

        val wordCenterYFrac = ((brandTopY + fullH * 0.5f) / screenH).coerceIn(0.05f, 0.95f)
        Box(
            modifier = Modifier
                .fallAway(spin = 9f, lag = 0.12f)
                .fillMaxSize()
                .graphicsLayer {
                    scaleX = wordScale
                    scaleY = wordScale
                    transformOrigin = TransformOrigin(0.5f, wordCenterYFrac)
                },
            contentAlignment = Alignment.TopStart
        ) {
            if (slideProg > 0.005f) {
                val blurMod = if (wordBlurDp > 0.25.dp) {
                    Modifier.blur(radius = wordBlurDp, edgeTreatment = BlurredEdgeTreatment.Unbounded)
                } else Modifier
                Box(
                    modifier = Modifier
                        .wrapContentSize(align = Alignment.TopStart, unbounded = true)
                        .graphicsLayer {
                            translationX = wordLeft
                            translationY = brandTopY
                            alpha = slideProg
                        }
                        .then(blurMod)
                ) {
                    Text(
                        text = "PrismHub",
                        style = baseTextStyle.copy(brush = wordColorToWhiteBrush, shadow = wordWhiteShadow),
                        softWrap = false,
                        maxLines = 1
                    )
                }
            }
        }

        // The cat: lit at the centre, then part of the lockup; in the shake easter egg its head
        // takes the stage, grows a prismatic body that settles white, sits, lifts its paws,
        // turns ~30° left with ^ ^ eyes and waves its right paw.
        val catLocalX = lerp(screenW * 0.5f, lockLeft + catLock * 0.5f, slideProg)
        val catLocalY = titleCenterY - fullH * 0.03f
        val lockCatX = screenW * 0.5f + (catLocalX - screenW * 0.5f) * wordScale
        val lockCatY = titleCenterY + (catLocalY - titleCenterY) * wordScale
        val lockCatSize = catLock * wordScale * lerp(0.6f, 1f, catIgnite)

        val stageHead = kotlin.math.min(screenW * 0.30f, screenH * 0.36f)
        val stageCx = screenW * 0.5f
        val stageCy = (screenH - stageHead * PrismCatFigureSpace.SITTING_HEIGHT) * 0.5f + stageHead * 0.5f
        val introCx = screenW * 0.5f
        val introCy = screenH * 0.42f - fullH * 0.03f * 0.92f
        val introSize = catLock * 0.92f

        val gatherIn = if (easterActive) CatEasterChoreography.gatherIn(e) else 0f
        // The egg ends in the portal to the hub, so the cat stays on stage (no release)
        val release = 0f
        val headX = lerp(lerp(lockCatX, stageCx, gatherIn), introCx, release)
        val headY = lerp(lerp(lockCatY, stageCy, gatherIn), introCy, release)
        val headSize = lerp(lerp(lockCatSize, stageHead, gatherIn), introSize, release)

        val catPose = if (!easterActive) {
            PrismCatPose(
                rightEyeClosed = winkProg,
                headHalo = catIgnite * lerp(0.85f, 0.35f, slideProg)
            )
        } else {
            val closed = CatEasterChoreography.eyesClosed(e)
            PrismCatPose(
                leftEyeClosed = closed,
                rightEyeClosed = kotlin.math.max(closed, CatEasterChoreography.winkHold(e)),
                headTurn = CatEasterChoreography.headTurn(e),
                headHalo = 0.35f,
                bodyForm = CatEasterChoreography.bodyForm(e),
                bodyGlow = CatEasterChoreography.bodyGlow(e),
                pawsUp = CatEasterChoreography.pawsUp(e),
                waveDegrees = CatEasterChoreography.waveAngle(e),
                shimmerTime = e * PrismMotion.Duration.CAT_EASTER / 1000f
            )
        }
        val catAlpha = if (easterActive) 1f else catIgnite
        val figW = stageHead * PrismCatFigureSpace.WIDTH / PrismCatGeometry.VIEWPORT
        val figH = stageHead * PrismCatFigureSpace.HEIGHT / PrismCatGeometry.VIEWPORT
        if (catAlpha > 0.001f) {
            PrismCatFigure(
                pose = { catPose },
                modifier = Modifier
                    .size(with(density) { figW.toDp() }, with(density) { figH.toDp() })
                    .graphicsLayer {
                        translationX = headX - PrismCatFigureSpace.HEAD_CENTER_FX * figW
                        translationY = headY - PrismCatFigureSpace.HEAD_CENTER_FY * figH
                        val sc = headSize / stageHead
                        scaleX = sc
                        scaleY = sc
                        transformOrigin = TransformOrigin(PrismCatFigureSpace.HEAD_CENTER_FX, PrismCatFigureSpace.HEAD_CENTER_FY)
                        alpha = catAlpha
                    }
            )
        }

        Box(
            modifier = Modifier
                .fallAway(spin = -16f, lag = 0.05f)
                .fillMaxWidth()
                .align(Alignment.Center)
                .padding(horizontal = 32.dp)
                .graphicsLayer { alpha = btnProg },
            contentAlignment = Alignment.Center
        ) {
            Crossfade(
                targetState = phraseIndex,
                animationSpec = tween(durationMillis = 900, easing = FastOutSlowInEasing),
                label = "HeroTaglineCrossfade",
                modifier = Modifier.widthIn(max = 560.dp)
            ) { idx ->
                val (quote, who) = phrases[idx % phrases.size]
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = "\u201C$quote\u201D",
                        color = Color(0xE6FFFFFF),
                        fontFamily = PrismFonts.Outfit,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Light,
                        lineHeight = 22.sp,
                        textAlign = TextAlign.Center,
                        maxLines = 3,
                        modifier = Modifier.fillMaxWidth()
                    )
                    Text(
                        text = "\u2014\u2009$who",
                        color = Color(0x99FFFFFF),
                        fontFamily = PrismFonts.JetBrainsMono,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Medium,
                        letterSpacing = 1.6.sp,
                        textAlign = TextAlign.Center
                    )
                }
            }
        }

        // While the animation plays, a controller/keyboard hint says the same button skips it
        if (btnProg < 0.35f && LocalInputMode.current != InputMode.TOUCH) {
            Row(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(28.dp)
                    .graphicsLayer { alpha = 0.75f },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                KeyHint(ControllerAction.PRIMARY_LAUNCH)
                Text("Pular", color = Color(0xCCFFFFFF), fontFamily = PrismFonts.Inter, fontSize = 12.sp)
            }
        }

        val ctaInteraction = remember { MutableInteractionSource() }
        Box(
            modifier = Modifier
                .fallAway(spin = 22f, lag = 0f)
                .align(Alignment.BottomCenter)
                .navigationBarsPadding()
                .padding(bottom = 52.dp)
                .graphicsLayer {
                    alpha = btnProg
                    translationY = (1f - btnProg) * 28.dp.toPx()
                }
                .onGloballyPositioned { coords ->
                    val pos = coords.positionInRoot()
                    buttonCenterInRoot = Offset(
                        x = pos.x + coords.size.width * 0.5f,
                        y = pos.y + coords.size.height * 0.5f
                    )
                }
                .shadow(22.dp, CircleShape, ambientColor = Color.White, spotColor = Color(0xFF8B5CF6))
                .clip(CircleShape)
                .background(Color.White)
                .clickable(
                    enabled = btnProg > 0.35f && !isEntering && eggStage == 0,
                    interactionSource = ctaInteraction,
                    indication = null,
                    onClick = ::launchPortal
                )
                .padding(horizontal = 28.dp, vertical = 15.dp)
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                KeyHint(ControllerAction.PRIMARY_LAUNCH, onLight = true)
                Text(
                    text = "Entrar no PrismHub",
                    color = Color.Black,
                    fontFamily = PrismFonts.Outfit,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.2.sp
                )
                Icon(
                    imageVector = MIcons.AutoMirrored.Rounded.ArrowForward,
                    contentDescription = null,
                    tint = Color.Black,
                    modifier = Modifier.size(18.dp)
                )
            }
        }
    }
}
