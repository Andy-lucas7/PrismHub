package com.prismhub.app.ui.theme

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

fun Modifier.pressScale(
    interactionSource: MutableInteractionSource,
    enabled: Boolean = true,
    pressedScale: Float = 0.97f
): Modifier = composed {
    val ctx = LocalContext.current
    val reducedMotion = remember(ctx) { PrismMotion.isReducedMotionEnabled(ctx) }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (enabled && pressed) pressedScale else 1f,
        animationSpec = if (reducedMotion) PrismMotion.fastTween() else PrismMotion.TactileFloatSpring,
        label = "PrismPressScale"
    )
    this.graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

fun Modifier.pressAndFocusScale(
    interactionSource: MutableInteractionSource,
    focused: Boolean,
    enabled: Boolean = true,
    pressedScale: Float = 0.97f,
    focusedScale: Float = 1.035f
): Modifier = composed {
    val ctx = LocalContext.current
    val reducedMotion = remember(ctx) { PrismMotion.isReducedMotionEnabled(ctx) }
    val pressed by interactionSource.collectIsPressedAsState()
    val target = when {
        enabled && pressed -> pressedScale
        focused -> focusedScale
        else -> 1f
    }
    val scale by animateFloatAsState(
        targetValue = target,
        animationSpec = if (reducedMotion) PrismMotion.fastTween() else PrismMotion.TactileFloatSpring,
        label = "PrismPressAndFocusScale"
    )
    this.graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

fun Modifier.prismSpotlight(
    color: Color = Color(0x18FFFFFF),
    centerFraction: Offset = Offset(0.5f, 0f)
): Modifier = this.drawWithCache {
    val radius = maxOf(size.width, size.height).coerceAtLeast(1f) * 0.85f
    val center = Offset(size.width * centerFraction.x, size.height * centerFraction.y)
    val brush = Brush.radialGradient(
        colors = listOf(color, Color.Transparent),
        center = center,
        radius = radius
    )
    onDrawBehind {
        drawRect(brush = brush)
    }
}

@Composable
fun BlurRevealText(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = PrismColors.PureWhite,
    fontFamily: FontFamily = PrismFonts.Outfit,
    fontSize: TextUnit = 14.sp,
    fontWeight: FontWeight = FontWeight.SemiBold,
    letterSpacing: TextUnit = 0.sp,
    maxLines: Int = 1
) {
    val ctx = LocalContext.current
    val reducedMotion = remember(ctx) { PrismMotion.isReducedMotionEnabled(ctx) }
    val dur = if (reducedMotion) PrismMotion.Duration.FAST else PrismMotion.Duration.BASE
    AnimatedContent(
        targetState = text,
        transitionSpec = {
            fadeIn(tween(dur, easing = PrismMotion.Easing.Decelerate)) togetherWith
                fadeOut(tween(PrismMotion.Duration.FAST, easing = PrismMotion.Easing.Accelerate))
        },
        modifier = modifier,
        label = "PrismBlurRevealText"
    ) { label ->
        val blurPx by transition.animateFloat(
            transitionSpec = { tween(dur, easing = PrismMotion.Easing.Decelerate) },
            label = "PrismBlurRevealRadius"
        ) { state ->
            if (reducedMotion) 0f else when (state) {
                EnterExitState.PreEnter -> PrismMotion.Blur.ENTER
                EnterExitState.Visible -> 0f
                EnterExitState.PostExit -> PrismMotion.Blur.EXIT
            }
        }
        val blurMod = if (!reducedMotion && blurPx > 0.25f) {
            Modifier.blur(blurPx.dp, edgeTreatment = BlurredEdgeTreatment.Unbounded)
        } else {
            Modifier
        }
        Text(
            text = label,
            color = color,
            fontFamily = fontFamily,
            fontSize = fontSize,
            fontWeight = fontWeight,
            letterSpacing = letterSpacing,
            maxLines = maxLines,
            overflow = TextOverflow.Ellipsis,
            modifier = blurMod
        )
    }
}

/**
 * True only during a viewport's first entrance. Items composed later (scrolled into view) skip the stagger,
 * so lazy lists do not replay the fade every time a card scrolls in.
 */
@Composable
fun rememberStaggerEntranceActive(): Boolean {
    var active by remember { mutableStateOf(true) }
    LaunchedEffect(Unit) {
        delay((STAGGER_MAX_STEPS * STAGGER_STEP_MS + PrismMotion.Duration.BASE).toLong())
        active = false
    }
    return active
}

private const val STAGGER_MAX_STEPS = 6
private const val STAGGER_STEP_MS = 35

fun Modifier.staggeredEnter(index: Int, entranceActive: Boolean = true, stepMs: Int = STAGGER_STEP_MS): Modifier = composed {
    val ctx = LocalContext.current
    val reducedMotion = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }
    val animate = entranceActive && !reducedMotion
    val prog = remember { Animatable(if (animate) 0f else 1f) }
    LaunchedEffect(Unit) {
        if (prog.value >= 1f) return@LaunchedEffect
        val d = (index.coerceIn(0, STAGGER_MAX_STEPS) * stepMs).toLong()
        if (d > 0L) delay(d)
        prog.animateTo(1f, tween(PrismMotion.Duration.BASE, easing = PrismMotion.Easing.Decelerate))
    }
    this.graphicsLayer {
        val v = prog.value
        alpha = v
        translationY = (1f - v) * 12.dp.toPx()
        val s = PrismMotion.Scale.ENTER + (1f - PrismMotion.Scale.ENTER) * v
        scaleX = s
        scaleY = s
    }
}
