package com.prismhub.app.stream

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/**
 * A number, on a thick bar that fills up to the finger. It stops at each of [stops], evenly spaced however
 * far apart the values are. On a gamepad or keyboard, left and right change it one stop at a time.
 */
@Composable
internal fun <T> ValueSlider(title: String, subtitle: String?, stops: List<T>, current: T, label: (T) -> String, onDrag: (Boolean) -> Unit = {}, onPick: (T) -> Unit) {
    val last = (stops.size - 1).coerceAtLeast(1)
    val at = stops.indexOf(current).coerceAtLeast(0)
    val now by rememberUpdatedState(at)
    val pick by rememberUpdatedState(onPick)
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    var dragging by remember { mutableStateOf(false) }
    val drag by rememberUpdatedState(onDrag)
    LaunchedEffect(dragging) { drag(dragging) }
    val fill = remember { Animatable(at.toFloat() / last) }
    val ring by animateFloatAsState(if (focused) 1f else 0f, PrismMotion.fastTween(), label = "SliderRing")
    val grip by animateFloatAsState(if (dragging) 1f else 0f, PrismMotion.fastTween(), label = "SliderGrip")

    // Settles on the stop, also when the value changes elsewhere, such as by a preset.
    LaunchedEffect(at, last, dragging) { if (!dragging) fill.animateTo(at.toFloat() / last, PrismMotion.TactileFloatSpring) }

    fun go(i: Int) {
        val to = i.coerceIn(0, stops.lastIndex)
        if (to == now) return
        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        pick(stops[to])
    }

    Column(Modifier.padding(horizontal = 8.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f), color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            Text(label(current), color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
        if (subtitle != null) Text(subtitle, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
        Box(
            Modifier
                .padding(vertical = 3.dp)
                .fillMaxWidth()
                .height(36.dp)
                .semantics {
                    contentDescription = title
                    stateDescription = label(current)
                    progressBarRangeInfo = ProgressBarRangeInfo(at.toFloat(), 0f..last.toFloat(), (last - 1).coerceAtLeast(0))
                    setProgress { go(it.roundToInt()); true }
                }
                .onKeyEvent { e ->
                    val step = when (e.key) { Key.DirectionLeft -> -1; Key.DirectionRight -> 1; else -> return@onKeyEvent false }
                    if (e.type == KeyEventType.KeyDown) go(now + step)
                    true
                }
                .focusable(interactionSource = source)
                .pointerInput(stops) {
                    detectTapGestures { go(((it.x - size.height / 2f) / (size.width - size.height) * last).roundToInt()) }
                }
                .pointerInput(stops) {
                    detectHorizontalDragGestures(
                        onDragStart = { dragging = true },
                        onDragEnd = { dragging = false },
                        onDragCancel = { dragging = false }
                    ) { change, _ ->
                        change.consume()
                        val f = ((change.position.x - size.height / 2f) / (size.width - size.height)).coerceIn(0f, 1f)
                        scope.launch { fill.snapTo(f) }
                        go((f * last).roundToInt())
                    }
                }
                .drawBehind {
                    // Everything that moves is read here, so a drag only draws again.
                    val h = size.height
                    val round = CornerRadius(h / 2)
                    val end = h + (size.width - h) * fill.value.coerceIn(0f, 1f)
                    drawRoundRect(Color(0x1FFFFFFF), cornerRadius = round)
                    if (stops.size in 3..12) for (i in 0..last) {
                        val x = h / 2 + (size.width - h) * i / last
                        if (x > end) drawCircle(Color(0x59FFFFFF), 1.5.dp.toPx(), Offset(x, h / 2))
                    }
                    drawRoundRect(PrismColors.PureWhite, size = Size(end, h), cornerRadius = round)
                    val gh = h * (0.36f + 0.14f * grip)
                    val gw = 3.dp.toPx()
                    drawRoundRect(Color(0x8C000000), Offset(end - h / 2 - gw / 2, (h - gh) / 2), Size(gw, gh), CornerRadius(gw / 2))
                    if (ring > 0f) {
                        val gap = 3.dp.toPx()
                        drawRoundRect(
                            PrismColors.PureWhite, Offset(-gap, -gap), Size(size.width + gap * 2, h + gap * 2),
                            CornerRadius(h / 2 + gap), Stroke(1.5.dp.toPx()), ring
                        )
                    }
                }
        )
    }
}
