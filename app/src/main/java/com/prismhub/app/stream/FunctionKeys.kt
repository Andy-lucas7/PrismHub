package com.prismhub.app.stream

import android.view.HapticFeedbackConstants
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismGlass
import com.prismhub.app.ui.theme.prismGlass

/** F1 to F12, which Android's keyboard does not have: each one stays down while the finger does. */
@Composable
internal fun FunctionKeys(haptics: Boolean, key: (code: Int, down: Boolean) -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().glass().padding(5.dp),
        Arrangement.spacedBy(4.dp)
    ) {
        PadKeys.FUNCTION.forEach { (code, name) -> FunctionKey(name, code, haptics, key, Modifier.weight(1f)) }
    }
}

@Composable
private fun FunctionKey(name: String, code: Int, haptics: Boolean, key: (Int, Boolean) -> Unit, modifier: Modifier) {
    val view = LocalView.current
    val send by rememberUpdatedState(key)
    val tick by rememberUpdatedState(haptics)
    var held by remember { mutableStateOf(false) }
    val tint by animateColorAsState(if (held) PrismGlass.SelectedFocused else PrismGlass.Idle, PrismGlass.invertTween(), label = "FunctionKeyTint")
    Box(
        modifier
            .height(36.dp)
            .prismGlass(RoundedCornerShape(18.dp), tint)
            .pointerInput(code) {
                detectTapGestures(onPress = {
                    held = true
                    if (tick) view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    send(code, true)
                    // Also released when the keyboard closes under the finger
                    try {
                        tryAwaitRelease()
                    } finally {
                        send(code, false)
                        held = false
                    }
                })
            },
        contentAlignment = Alignment.Center
    ) {
        Text(
            name, color = if (held) PrismColors.PureBlack else PrismColors.PureWhite,
            fontFamily = PrismFonts.Inter, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1
        )
    }
}
