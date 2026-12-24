package com.prismhub.app.stream

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.material.icons.rounded.Cast
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
import com.prismhub.app.ui.screens.SettingsSwitchRow
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismPopupPanel
import kotlin.math.roundToInt
import androidx.compose.material.icons.Icons as MIcons

/** The row in the hub's settings, with the current choice. */
@Composable
fun StreamSettingsEntry(controllerActive: Boolean) {
    val ctx = LocalContext.current
    val store = remember(ctx) { StreamStore.get(ctx) }
    val saved by store.prefs.collectAsState()
    val pc by store.pcScreen.collectAsState()
    val screen = remember(ctx) { Devices.screen(ctx) }
    val p = saved.forPc(pc, screen.h, screen.hz)
    var open by remember { mutableStateOf(false) }
    Group("TRANSMISSÃO") {
        Row(
            Modifier
                .fillMaxWidth()
                .prismButton(onClick = { open = true }, shape = RoundedCornerShape(18.dp), focusedScale = 1.02f, invertOnFocus = true, idleTint = Color.Transparent)
                .padding(10.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically
        ) {
            Box(Modifier.size(36.dp).clip(RoundedCornerShape(12.dp)).background(Color(0x1FFFFFFF)), contentAlignment = Alignment.Center) {
                Icon(MIcons.Rounded.Cast, null, tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
            }
            Column(Modifier.weight(1f)) {
                Text("Jogar do PC neste celular", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                Text(
                    "${StreamPrefs.heightLabel(p.height)}, ${p.fps} fps, ${p.kbps / 1000} Mbps, controles e som",
                    color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp
                )
            }
            Icon(MIcons.Rounded.ChevronRight, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(18.dp))
        }
    }
    if (open) StreamSettingsDialog(controllerActive) { open = false }
}

/** Every streaming option; opened from the hub's settings and from the player's menu. */
@Composable
fun StreamSettingsDialog(controllerActive: Boolean, inPlayer: Boolean = false, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val store = remember(ctx) { StreamStore.get(ctx) }
    val saved by store.prefs.collectAsState()
    val pc by store.pcScreen.collectAsState()
    val screen = remember(ctx) { Devices.screen(ctx) }
    val p = saved.forPc(pc, screen.h, screen.hz)
    val close = remember { FocusRequester() }
    fun set(change: (StreamPrefs) -> StreamPrefs) = store.update(change)
    fun custom(change: (StreamPrefs) -> StreamPrefs) = store.update { change(it.forPc(pc, screen.h, screen.hz)).copy(quality = StreamQuality.CUSTOM) }

    PrismDialog(onDismiss = onDismiss, controllerActive = controllerActive, initialFocus = close) {
        if (inPlayer) KeepFullScreen()
        Column(
            Modifier
                .padding(16.dp)
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .background(PlayerPanel, RoundedCornerShape(30.dp))
                .prismPopupPanel(RoundedCornerShape(30.dp))
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 22.dp, vertical = 20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Column {
                    Text("Transmissão do PC", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 22.sp)
                    Text(
                        "${StreamPrefs.heightLabel(p.height)} · ${p.fps} fps · ${p.kbps / 1000} Mbps",
                        color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp
                    )
                }
                Box(
                    Modifier.size(34.dp).prismButton(onClick = onDismiss, shape = PrismShapes.Pill, focusRequester = close),
                    contentAlignment = Alignment.Center
                ) { Icon(MIcons.Rounded.Close, "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp)) }
            }

            Group("IMAGEM") {
                Pills("Qualidade", when (p.quality) {
                    StreamQuality.MAX -> "O melhor que o monitor do PC e a tela deste celular mostram"
                    StreamQuality.BALANCED -> "Full HD a 60 fps, para qualquer Wi-Fi de 5 GHz"
                    StreamQuality.ECONOMY -> "HD a 60 fps com pouca rede e pouca bateria"
                    StreamQuality.CUSTOM -> "Os valores escolhidos abaixo"
                }, StreamQuality.entries, p.quality, { it.label }) { q -> set { it.with(q, screen.h, screen.hz, pc) } }
                Pills("Resolução", when {
                    p.height > screen.h -> "A tela deste celular tem ${screen.h} linhas: acima disso a diferença é pequena"
                    !Decoders.canPlay(if (p.codec == "h264") H264 else HEVC, p.height * 16 / 9, p.height, p.fps) ->
                        "O decodificador deste celular pode não acompanhar ${p.height}p a ${p.fps} fps"
                    else -> pc?.let { "Vai até ${it.w}×${it.h}, a resolução atual do PC" } ?: "Vai até a resolução atual do PC"
                }, StreamPrefs.heights(pc), p.height, StreamPrefs::heightLabel) { h -> custom { it.copy(height = h) } }
                Pills(
                    "Quadros por segundo",
                    when {
                        p.fps > screen.hz -> "A tela deste celular é de ${screen.hz} Hz"
                        else -> pc?.let { "Vai até ${it.hz}, os hertz atuais do monitor do PC" } ?: "Mais quadros também diminuem o atraso"
                    },
                    StreamPrefs.rates(pc), p.fps, { "$it" }
                ) { f -> custom { it.copy(fps = f) } }
                Pills(
                    "Bitrate",
                    if (p.mbps == 0) "Automático: ${p.kbps / 1000} Mbps para esta resolução e fps" else "${p.mbps} Mbps",
                    listOf(0, 2, 5, 10, 15, 20, 30, 50, 80, 100, 150, 200, 250, 300).let { l -> if (p.mbps in l) l else (l + p.mbps).sorted() },
                    p.mbps, { if (it == 0) "Automático" else "$it Mbps" }
                ) { m -> custom { it.copy(mbps = m) } }
                Pills("Codec", "HEVC tem mais imagem com a mesma rede; H.264 serve em aparelhos antigos", listOf("auto", "hevc", "h264"), p.codec, {
                    when (it) { "hevc" -> "HEVC"; "h264" -> "H.264"; else -> "Automático" }
                }) { c -> set { it.copy(codec = c) } }
                Pills("Apresentação", if (p.smooth) "Até um quadro de espera, no ritmo da tela" else "Cada quadro aparece assim que fica pronto",
                    listOf(false, true), p.smooth, { if (it) "Mais suave" else "Menor latência" }) { s -> set { it.copy(smooth = s) } }
                Pills("Proteção contra perda", "Dados a mais para refazer o que a rede perder",
                    listOf(0, 10, 25), p.fec, { when (it) { 0 -> "Desligada"; 10 -> "Baixa 10%"; else -> "Alta 25%" } }) { f -> set { it.copy(fec = f) } }
                SettingsSwitchRow("Preencher a tela", "Corta as bordas em vez de mostrar faixas pretas", p.fill) { v -> set { it.copy(fill = v) } }
            }

            Group("SOM") {
                SettingsSwitchRow("Som no celular", "Toca o som do PC aqui", p.audio) { v -> set { it.copy(audio = v) } }
                SettingsSwitchRow("Silenciar o PC", "Só durante a transmissão", p.mutePc) { v -> set { it.copy(mutePc = v) } }
            }

            Group("CONTROLES") {
                Pills("Controles na tela", "No automático, somem com controle, mouse ou teclado conectado",
                    PadShow.entries, p.pad, { it.label }) { v -> set { it.copy(pad = v) } }
                Pills("Tamanho", null, listOf(0.7f, 0.85f, 1f, 1.15f, 1.3f, 1.4f), p.padScale, { "${(it * 100).roundToInt()}%" }) { v -> set { it.copy(padScale = v) } }
                Pills("Opacidade", null, listOf(0.15f, 0.3f, 0.55f, 0.75f, 1f), p.padAlpha, { "${(it * 100).roundToInt()}%" }) { v -> set { it.copy(padAlpha = v) } }
                Pills("Toque na tela", if (p.touch == TouchMode.TRACKPAD) "Arrastar move o cursor, dois dedos rolam" else "O dedo é o cursor",
                    TouchMode.entries, p.touch, { it.label }) { v -> set { it.copy(touch = v) } }
                Pills("Velocidade do cursor", null, listOf(0.5f, 0.75f, 1f, 1.5f, 2f, 3f), p.cursor, { "${(it * 100).roundToInt()}%" }) { v -> set { it.copy(cursor = v) } }
                SettingsSwitchRow("Vibração", "Ao apertar os botões da tela e quando o jogo pede", p.haptics) { v -> set { it.copy(haptics = v) } }
                SettingsSwitchRow("Trocar A/B e X/Y", "Ordem da Nintendo nos controles da tela", p.swapAB) { v -> set { it.copy(swapAB = v) } }
            }

            Group("GERAL") {
                SettingsSwitchRow("Painel de desempenho", "Fps, Mbps, perda e atraso no canto do player", p.stats) { v -> set { it.copy(stats = v) } }
                SettingsSwitchRow("Mostrar jogos da rede", "O card aparece quando alguém joga com o PrismHub no PC", p.discover) { v -> set { it.copy(discover = v) } }
            }
        }
    }
}

@Composable
internal fun Group(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            title, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp,
            letterSpacing = 1.sp, modifier = Modifier.padding(start = 6.dp)
        )
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(Color(0x0FFFFFFF)).padding(8.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) { content() }
    }
}

/** One choice among a few, like the sound themes. */
@Composable
internal fun <T> Pills(title: String, subtitle: String?, options: List<T>, current: T, label: (T) -> String, onPick: (T) -> Unit) {
    Column(Modifier.padding(horizontal = 8.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
        if (subtitle != null) Text(subtitle, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) {
            options.forEach { o ->
                val on = o == current
                Text(
                    label(o),
                    color = if (on) PrismColors.PureBlack else PrismColors.PureWhite,
                    fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp, maxLines = 1,
                    modifier = Modifier
                        .prismButton(onClick = { onPick(o) }, shape = CircleShape, selected = on, invertOnFocus = true)
                        .padding(horizontal = 14.dp, vertical = 8.dp)
                )
            }
        }
    }
}
