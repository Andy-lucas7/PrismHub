package com.prismhub.app.stream

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.prismButton
import java.util.Locale
import androidx.compose.material.icons.Icons as MIcons

private val SATURATION = (50..160 step 5).toList()
private val CONTRAST = (70..140 step 5).toList()
private val GAMMA = (70..160 step 5).toList()

private fun percent(v: Int) = "$v%"
private fun gamma(v: Int) = String.format(Locale.forLanguageTag("pt-BR"), "%.2f", v / 100f)

internal fun ColorGrade.summary() =
    if (neutral) "Padrão: a imagem como o PC envia"
    else "Saturação ${percent(saturation)} · contraste ${percent(contrast)} · gama ${gamma(this.gamma)}"

/** A small panel in the corner, with nothing darkened around it, so the game is judged as it really looks. */
@Composable
internal fun ColorDialog(controllerActive: Boolean, inPlayer: Boolean, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val store = remember(ctx) { StreamStore.get(ctx) }
    val p by store.prefs.collectAsState()
    val close = remember { FocusRequester() }

    PrismDialog(onDismiss = onDismiss, controllerActive = controllerActive, initialFocus = close, contentAlignment = Alignment.BottomEnd, dim = false) {
        if (inPlayer) KeepFullScreen()
        Column(
            Modifier
                .padding(12.dp)
                .width(320.dp)
                .clip(RoundedCornerShape(26.dp))
                .background(PlayerPanel)
                .verticalScroll(rememberScrollState())
                .padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Row(Modifier.fillMaxWidth().padding(start = 8.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Text("Cor neste celular", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                Box(
                    Modifier.size(32.dp).prismButton(onClick = onDismiss, shape = PrismShapes.Pill, focusRequester = close),
                    contentAlignment = Alignment.Center
                ) { Icon(MIcons.Rounded.Close, "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp)) }
            }
            ValueSlider("Saturação", null, SATURATION, p.saturation, ::percent) { v -> store.update { it.copy(saturation = v) } }
            ValueSlider("Contraste", null, CONTRAST, p.contrast, ::percent) { v -> store.update { it.copy(contrast = v) } }
            ValueSlider("Gama", "Acima de 1,00 escurece os tons médios", GAMMA, p.gamma, ::gamma) { v -> store.update { it.copy(gamma = v) } }
            Text(
                "Voltar ao padrão",
                color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp, fontWeight = FontWeight.Medium,
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .prismButton(onClick = { store.update { it.copy(saturation = 100, contrast = 100, gamma = 100) } }, shape = CircleShape, invertOnFocus = true)
                    .padding(horizontal = 16.dp, vertical = 8.dp)
            )
        }
    }
}
