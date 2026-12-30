package com.prismhub.app.stream

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.screens.SettingsSwitchRow
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismPopupPanel
import kotlin.math.abs
import kotlin.math.roundToInt
import androidx.compose.material.icons.Icons as MIcons

/** Everything about the controller: which one it looks like, the on-screen buttons, the finger and the vibration. */
@Composable
internal fun ControlSettingsDialog(
    controllerActive: Boolean, inPlayer: Boolean = false, onEdit: () -> Unit, onOutside: (() -> Unit)? = null, onDismiss: () -> Unit
) {
    val ctx = LocalContext.current
    val store = remember(ctx) { StreamStore.get(ctx) }
    val p by store.prefs.collectAsState()
    val game by store.game.collectAsState()
    val style = p.styleFor(game)
    val first = remember { FocusRequester() }
    fun set(change: (StreamPrefs) -> StreamPrefs) = store.update(change)

    PrismDialog(onDismiss = onDismiss, controllerActive = controllerActive, initialFocus = first, onOutside = onOutside) {
        if (inPlayer) KeepFullScreen()
        Column(
            Modifier
                .padding(16.dp)
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .then(if (inPlayer) Modifier.glass() else Modifier.background(PlayerPanel, RoundedCornerShape(30.dp)).prismPopupPanel(RoundedCornerShape(30.dp)))
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 22.dp, vertical = 20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Controle", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 22.sp)
                    Text(
                        game?.let { "A escolha vale para ${it.title}" } ?: "Sem um jogo do PC identificado",
                        color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp
                    )
                }
                Box(
                    Modifier.size(34.dp).prismButton(onClick = onDismiss, shape = PrismShapes.Pill),
                    contentAlignment = Alignment.Center
                ) { Icon(MIcons.Rounded.Close, "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp)) }
            }

            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                PadStyle.entries.forEach { s ->
                    StyleCard(s, s == style, Modifier.weight(1f), first.takeIf { s == style }) { set { it.withStyle(game, s) } }
                }
            }
            game?.let { g ->
                if (p.games[g.id]?.style != null) Action("Voltar ao do console (${PadStyle.ofPlatform(g.platform).label})") { set { it.withStyle(g, null) } }
            }
            if (style == PadStyle.PS5) {
                val ds4 = p.playStationFor(game)
                Pills(
                    "O PC vê",
                    if (ds4) "Um DualShock 4. Jogos que só aceitam controle de Xbox não o enxergam: aí escolha Xbox"
                    else "Um controle de Xbox, que todo jogo e emulador aceita. Só os desenhos são de PS5",
                    listOf(true, false), ds4, { if (it) "PlayStation" else "Xbox" }
                ) { v -> set { it.withPlayStation(game, v) } }
            }

            Group("BOTÕES DA TELA") {
                Pills("Controles na tela", "No automático, somem com controle, mouse ou teclado conectado",
                    PadShow.entries, p.pad, { it.label }) { v -> set { it.copy(pad = v) } }
                SettingsSwitchRow("Esconder sem toque", "Somem após 5 s e voltam quando você toca na tela", p.padAutoHide) { v -> set { it.copy(padAutoHide = v) } }
                Action("Personalizar posição e tamanho", onEdit)
                Percent("Tamanho", SIZES, p.padScale) { v -> set { it.copy(padScale = v) } }
                Percent("Opacidade", ALPHAS, p.padAlpha) { v -> set { it.copy(padAlpha = v) } }
                Percent("Opacidade do gato com controle", ALPHAS, p.menuAlpha) { v -> set { it.copy(menuAlpha = v) } }
            }
            Group("TOQUE E VIBRAÇÃO") {
                Pills("Toque na tela", if (p.touch == TouchMode.TRACKPAD) "Arrastar move o cursor, dois dedos rolam" else "O dedo é o cursor",
                    TouchMode.entries, p.touch, { it.label }) { v -> set { it.copy(touch = v) } }
                Percent("Velocidade do cursor", SPEEDS, p.cursor) { v -> set { it.copy(cursor = v) } }
                SettingsSwitchRow("Vibração", "Ao apertar os botões da tela e quando o jogo pede", p.haptics) { v -> set { it.copy(haptics = v) } }
            }
        }
    }
}

/** One controller, shown by its four face buttons. */
@Composable
private fun StyleCard(style: PadStyle, on: Boolean, modifier: Modifier, focus: FocusRequester?, pick: () -> Unit) {
    val context = LocalContext.current
    val painter = remember { PadPainter(context) }
    val shape = RoundedCornerShape(24.dp)
    Column(
        modifier
            .prismButton(onClick = pick, shape = shape, focusedScale = 1.04f, idleTint = if (on) Color(0x33FFFFFF) else Color(0x0FFFFFFF), focusRequester = focus)
            .border(if (on) 2.dp else 1.dp, if (on) PrismColors.PureWhite else Color(0x26FFFFFF), shape)
            .padding(vertical = 14.dp),
        Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally
    ) {
        Canvas(Modifier.size(96.dp)) {
            painter.style = style
            painter.alpha = 1f
            val side = size.width * 0.33f
            val mid = size.width / 2
            drawIntoCanvas {
                for ((code, dx, dy) in FACE) painter.control(
                    it.nativeCanvas, mid + dx * side, mid + dy * side, side, side,
                    PadElement(PadKind.BUTTON, 0f, 0f, side, side, actions = listOf(PadAction(ActionType.PAD, code))), false
                )
            }
        }
        Text(style.label, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
    }
}

/** The code each place sends, and where the place is. */
private val FACE = listOf(Triple(PadState.A, 0, 1), Triple(PadState.B, 1, 0), Triple(PadState.X, -1, 0), Triple(PadState.Y, 0, -1))

@Composable
private fun Action(text: String, onClick: () -> Unit) {
    Text(
        text,
        color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium,
        modifier = Modifier
            .fillMaxWidth()
            .prismButton(onClick = onClick, shape = CircleShape, invertOnFocus = true)
            .padding(horizontal = 14.dp, vertical = 12.dp)
    )
}

private val SIZES = (70..140 step 5).toList()
private val ALPHAS = (15..100 step 5).toList()
private val SPEEDS = (50..300 step 10).toList()

/** A factor kept as a fraction and shown as a percentage. */
@Composable
private fun Percent(title: String, stops: List<Int>, value: Float, onPick: (Float) -> Unit) {
    val now = (value * 100).roundToInt()
    val near = stops.minBy { abs(it - now) }
    ValueSlider(title, null, stops, near, { "$it%" }) { onPick(it / 100f) }
}
