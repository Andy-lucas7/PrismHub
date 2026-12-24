package com.prismhub.app.ui.theme

import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.sp
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * PrismHub glass button language: frosted backdrop blur + whitish translucent fill, no outline.
 * Focus (controller / keyboard) is shown by a brighter fill, a soft white glow and a slight scale-up.
 */
object PrismGlass {
    val BlurRadius: Dp = 20.dp

    val Idle = Color(0x24FFFFFF)
    val Focused = Color(0x4DFFFFFF)
    val Pressed = Color(0x5CFFFFFF)
    /** Selected / primary buttons: near-opaque white glass, content goes dark. */
    val Selected = Color(0xEBFFFFFF)
    val SelectedFocused = Color(0xFFFFFFFF)

    val FocusGlow: Dp = 14.dp

    /** Focus / press colour change of options: ~180 ms, emphasized. */
    fun <T> invertTween(): androidx.compose.animation.core.TweenSpec<T> =
        androidx.compose.animation.core.tween(180, easing = PrismMotion.Easing.Emphasized)

    fun contentColor(selected: Boolean): Color = if (selected) PrismColors.PureBlack else PrismColors.PureWhite
}

/** Frosted glass surface (backdrop blur from [LocalPrismBackdrop] + whitish tint). No border. */
@Composable
fun Modifier.prismGlass(
    shape: Shape = RoundedCornerShape(10.dp),
    tint: Color = PrismGlass.Idle
): Modifier = this
    .clip(shape)
    .prismBackdropBlur(LocalPrismBackdrop.current)
    .background(
        Brush.verticalGradient(
            listOf(
                tint.copy(alpha = (tint.alpha + 0.05f).coerceAtMost(1f)),
                tint
            )
        )
    )

/**
 * Glass button: clickable + focusable (D-pad / joystick via Compose focus) with press, focus and selected feedback.
 * Put padding/size AFTER this modifier so the glass covers the whole touch target.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.prismButton(
    onClick: () -> Unit,
    shape: Shape = RoundedCornerShape(10.dp),
    selected: Boolean = false,
    enabled: Boolean = true,
    onLongClick: (() -> Unit)? = null,
    focusRequester: FocusRequester? = null,
    interactionSource: MutableInteractionSource? = null,
    focusedScale: Float = 1.06f,
    invertOnFocus: Boolean = false,
    idleTint: Color = PrismGlass.Idle
): Modifier {
    val source = interactionSource ?: remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val pressed by source.collectIsPressedAsState()
    // Menu / list options: focus (or a press) turns the option solid white with black content
    val inverted = invertOnFocus && !selected && (focused || pressed)
    val targetTint = when {
        selected && focused -> PrismGlass.SelectedFocused
        selected -> PrismGlass.Selected
        inverted -> PrismGlass.SelectedFocused
        pressed -> PrismGlass.Pressed
        focused -> PrismGlass.Focused
        else -> idleTint
    }
    PrismFocusMoveSound(focused)
    val tint by animateColorAsState(targetTint, PrismGlass.invertTween(), label = "PrismGlassTint")
    val invert by animateFloatAsState(if (inverted) 1f else 0f, PrismGlass.invertTween(), label = "PrismGlassInvert")
    // No elevation glow: a white elevation shadow rendered as a dark line under the option
    return this
        .pressAndFocusScale(source, focused = focused, enabled = enabled, focusedScale = focusedScale)
        .prismGlass(shape, tint)
        .then(if (invertOnFocus) Modifier.prismInvertContent { invert } else Modifier)
        .then(if (focusRequester != null) Modifier.focusRequester(focusRequester) else Modifier)
        .combinedClickable(
            interactionSource = source,
            indication = null,
            enabled = enabled,
            onLongClick = onLongClick,
            onClick = { if (enabled) com.prismhub.app.audio.PrismSounds.play(com.prismhub.app.audio.Sfx.SELECT); onClick() }
        )
}

/** Controller / keyboard focus arriving on a control ticks, except the focus a dialog gives on opening. */
@Composable
internal fun PrismFocusMoveSound(focused: Boolean) {
    val born = remember { System.nanoTime() }
    androidx.compose.runtime.LaunchedEffect(focused) {
        if (focused && System.nanoTime() - born > 400_000_000L) {
            com.prismhub.app.audio.PrismSounds.play(com.prismhub.app.audio.Sfx.MOVE)
        }
    }
}

/**
 * Focus highlight only (no resting fill) for text-like controls such as underline tabs:
 * glass + glow appear while focused or pressed.
 */
@Composable
fun Modifier.prismFocusHighlight(
    interactionSource: MutableInteractionSource,
    shape: Shape = RoundedCornerShape(8.dp)
): Modifier {
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val tint by animateColorAsState(
        when {
            pressed -> PrismGlass.Pressed
            focused -> PrismGlass.Focused
            else -> Color.Transparent
        },
        PrismMotion.fastTween(),
        label = "PrismFocusHighlight"
    )
    return this
        .pressAndFocusScale(interactionSource, focused = focused)
        .clip(shape)
        .background(tint)
}

/**
 * Turns the content drawn after it (text, vector icons) black by [progress], keeping its
 * anti-aliasing: the inverted look of a focused option. Offscreen only while it is non-zero.
 */
fun Modifier.prismInvertContent(progress: () -> Float): Modifier = this
    .graphicsLayer {
        compositingStrategy = if (progress() > 0.001f) CompositingStrategy.Offscreen else CompositingStrategy.Auto
    }
    .drawWithContent {
        drawContent()
        val p = progress()
        if (p > 0.001f) drawRect(Color.Black.copy(alpha = p), blendMode = BlendMode.SrcAtop)
    }

/**
 * Clickable that is also reachable by D-pad / joystick and shows the glass focus highlight
 * (brighter fill + soft white glow) while focused. Put the element's own background after it.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.prismClickable(
    shape: Shape = RoundedCornerShape(10.dp),
    enabled: Boolean = true,
    onLongClick: (() -> Unit)? = null,
    interactionSource: MutableInteractionSource? = null,
    onClick: () -> Unit
): Modifier {
    val source = interactionSource ?: remember { MutableInteractionSource() }
    return this
        .prismFocusHighlight(source, shape)
        .combinedClickable(
            interactionSource = source,
            indication = null,
            enabled = enabled,
            onLongClick = onLongClick,
            onClick = { if (enabled) com.prismhub.app.audio.PrismSounds.play(com.prismhub.app.audio.Sfx.SELECT); onClick() }
        )
}

/**
 * Marks a group of controls navigated by Compose focus (D-pad / joystick).
 * [onExit] is asked for every directional key press inside the zone and returns true when it consumed it
 * (e.g. to hand navigation back to the card selection model).
 */
fun Modifier.prismFocusZone(
    onZoneFocusChanged: (Boolean) -> Unit,
    onExit: (FocusDirection) -> Boolean
): Modifier = this
    .onFocusChanged { onZoneFocusChanged(it.hasFocus) }
    .onPreviewKeyEvent { ev ->
        if (ev.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
        val dir = when (ev.key) {
            Key.DirectionUp -> FocusDirection.Up
            Key.DirectionDown -> FocusDirection.Down
            Key.DirectionLeft -> FocusDirection.Left
            Key.DirectionRight -> FocusDirection.Right
            else -> return@onPreviewKeyEvent false
        }
        onExit(dir)
    }
    .focusGroup()


/** Small square tag (PORT, APK, LOJA…): rounded corners, real blur of what is behind, white text. */
@Composable
fun PrismTag(text: String, modifier: Modifier = Modifier, fontSize: androidx.compose.ui.unit.TextUnit = 9.sp) {
    androidx.compose.material3.Text(
        text = text,
        color = PrismColors.PureWhite,
        fontFamily = PrismFonts.JetBrainsMono,
        fontWeight = androidx.compose.ui.text.font.FontWeight.Medium,
        fontSize = fontSize,
        letterSpacing = 0.6.sp,
        maxLines = 1,
        modifier = modifier
            .prismGlass(RoundedCornerShape(6.dp), Color(0x33000000))
            .padding(horizontal = 7.dp, vertical = 3.dp)
    )
}

/** Several tags side by side, no separators. */
@Composable
fun PrismTagRow(tags: List<String>, modifier: Modifier = Modifier, fontSize: androidx.compose.ui.unit.TextUnit = 9.sp) {
    androidx.compose.foundation.layout.Row(
        modifier = modifier,
        horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(5.dp),
        verticalAlignment = androidx.compose.ui.Alignment.CenterVertically
    ) { tags.forEach { PrismTag(it, fontSize = fontSize) } }
}
