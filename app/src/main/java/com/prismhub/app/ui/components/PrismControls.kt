package com.prismhub.app.ui.components

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.input.InputMode
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.pressScale

/** Current input device, provided at the root of the hub. */
val LocalInputMode = compositionLocalOf { InputMode.TOUCH }

/** Symbol shown next to a button for the given input device (null = no hint, e.g. touch). */
fun keyHintLabel(action: ControllerAction, mode: InputMode): String? = when (mode) {
    InputMode.TOUCH -> null
    InputMode.GAMEPAD -> when (action) {
        ControllerAction.PRIMARY_LAUNCH -> "A"
        ControllerAction.BACK_OR_DISMISS -> "B"
        ControllerAction.EDIT_STEAM_ARTWORK -> "X"
        ControllerAction.ADD_GAME_APK -> "Y"
        ControllerAction.PREV_SECTION -> "L1"
        ControllerAction.NEXT_SECTION -> "R1"
        ControllerAction.CYCLE_LAYOUT -> "R2"
        ControllerAction.CYCLE_LAYOUT_BACK -> "L2"
        ControllerAction.OPEN_SETTINGS -> "☰"
        ControllerAction.TOGGLE_FAVORITE -> "⧉"
        ControllerAction.OPEN_SEARCH -> "L3"
        ControllerAction.MOVE_LEFT, ControllerAction.MOVE_RIGHT,
        ControllerAction.MOVE_UP, ControllerAction.MOVE_DOWN -> "✥"
    }
    InputMode.KEYBOARD -> when (action) {
        ControllerAction.PRIMARY_LAUNCH -> "Enter"
        ControllerAction.BACK_OR_DISMISS -> "Esc"
        ControllerAction.EDIT_STEAM_ARTWORK -> "X"
        ControllerAction.ADD_GAME_APK -> "N"
        ControllerAction.PREV_SECTION -> "Q"
        ControllerAction.NEXT_SECTION -> "E"
        ControllerAction.CYCLE_LAYOUT -> "Tab"
        ControllerAction.CYCLE_LAYOUT_BACK -> "⇧Tab"
        ControllerAction.OPEN_SETTINGS -> "M"
        ControllerAction.TOGGLE_FAVORITE -> "F"
        ControllerAction.OPEN_SEARCH -> "/"
        ControllerAction.MOVE_LEFT, ControllerAction.MOVE_RIGHT,
        ControllerAction.MOVE_UP, ControllerAction.MOVE_DOWN -> "←→"
    }
}

/**
 * Small key/button glyph. Gamepad face buttons render as circles (A B X Y),
 * everything else as a rounded key cap. [onLight] = drawn over a white button.
 */
@Composable
fun KeyHint(
    action: ControllerAction,
    modifier: Modifier = Modifier,
    onLight: Boolean = false
) {
    val mode = LocalInputMode.current
    val label = keyHintLabel(action, mode) ?: return
    val round = mode == InputMode.GAMEPAD && label.length == 1
    Box(
        modifier = modifier
            .defaultMinSize(minWidth = 18.dp, minHeight = 18.dp)
            .clip(if (round) PrismShapes.Pill else androidx.compose.foundation.shape.RoundedCornerShape(5.dp))
            .background(if (onLight) PrismColors.PureBlack else Color(0x33FFFFFF))
            .border(
                1.dp,
                if (onLight) PrismColors.PureBlack else Color(0x40FFFFFF),
                if (round) PrismShapes.Pill else androidx.compose.foundation.shape.RoundedCornerShape(5.dp)
            )
            .padding(horizontal = if (round) 0.dp else 5.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(
            text = label,
            color = PrismColors.PureWhite,
            fontFamily = PrismFonts.JetBrainsMono,
            fontWeight = FontWeight.SemiBold,
            fontSize = 9.sp,
            maxLines = 1
        )
    }
}

/** Main CTA: white pill, icon + label + key hint ("▶ Jogar  Ⓐ"). */
@Composable
fun PrimaryPillButton(
    label: String,
    icon: ImageVector,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    hint: ControllerAction? = null
) {
    val inter = remember { MutableInteractionSource() }
    Row(
        modifier = modifier
            .pressScale(inter)
            .clip(PrismShapes.Pill)
            .background(PrismColors.PureWhite)
            .clickable(interactionSource = inter, indication = null, onClick = onClick)
            .padding(start = 16.dp, end = if (hint != null) 10.dp else 20.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(7.dp)
    ) {
        Icon(icon, contentDescription = null, tint = PrismColors.PureBlack, modifier = Modifier.size(18.dp))
        Text(
            text = label,
            color = PrismColors.PureBlack,
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.SemiBold,
            fontSize = 14.sp,
            maxLines = 1
        )
        if (hint != null) KeyHint(hint, onLight = true)
    }
}

/** Secondary action: glass pill, icon + label + key hint. */
@Composable
fun GlassPillButton(
    label: String,
    icon: ImageVector,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    hint: ControllerAction? = null,
    active: Boolean = false
) {
    val inter = remember { MutableInteractionSource() }
    Row(
        modifier = modifier
            .pressScale(inter)
            .clip(PrismShapes.Pill)
            .background(if (active) Color(0x33FFFFFF) else Color(0x1FFFFFFF))
            .border(1.dp, if (active) PrismColors.GlassBorderStrong else PrismColors.GlassBorder, PrismShapes.Pill)
            .clickable(interactionSource = inter, indication = null, onClick = onClick)
            .padding(start = 13.dp, end = if (hint != null) 9.dp else 15.dp, top = 9.dp, bottom = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Icon(icon, contentDescription = null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
        Text(
            text = label,
            color = PrismColors.PureWhite,
            fontFamily = PrismFonts.Inter,
            fontWeight = FontWeight.Medium,
            fontSize = 13.sp,
            maxLines = 1
        )
        if (hint != null) KeyHint(hint)
    }
}

/** Round glass icon button; the key hint sits on its lower-right corner. */
@Composable
fun GlassIconButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 42.dp,
    hint: ControllerAction? = null,
    active: Boolean = false,
    onLongClick: (() -> Unit)? = null
) {
    val inter = remember { MutableInteractionSource() }
    Box(modifier = modifier.size(size + 6.dp)) {
        Box(
            modifier = Modifier
                .align(Alignment.Center)
                .size(size)
                .pressScale(inter)
                .clip(PrismShapes.Pill)
                .background(if (active) PrismColors.PureWhite else Color(0x1FFFFFFF))
                .border(1.dp, if (active) PrismColors.PureWhite else PrismColors.GlassBorder, PrismShapes.Pill)
                .combinedClickable(
                    interactionSource = inter, indication = null,
                    onClick = onClick, onLongClick = onLongClick
                ),
            contentAlignment = Alignment.Center
        ) {
            Icon(
                icon,
                contentDescription = contentDescription,
                tint = if (active) PrismColors.PureBlack else PrismColors.PureWhite,
                modifier = Modifier.size(size * 0.44f)
            )
        }
        if (hint != null) {
            KeyHint(hint, modifier = Modifier.align(Alignment.BottomEnd).offset(x = 2.dp, y = 2.dp))
        }
    }
}
