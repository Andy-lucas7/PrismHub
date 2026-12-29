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
import com.prismhub.app.ui.components.DialogPresence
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
    DialogPresence(if (open) Unit else null) { StreamSettingsDialog(controllerActive) { open = false } }
}

/** Every streaming option; opened from the hub's settings and from the player's menu. */
@Composable
fun StreamSettingsDialog(controllerActive: Boolean, inPlayer: Boolean = false, onColor: (() -> Unit)? = null, onOutside: (() -> Unit)? = null, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val store = remember(ctx) { StreamStore.get(ctx) }
    val saved by store.prefs.collectAsState()
    val pc by store.pcScreen.collectAsState()
    val screen = remember(ctx) { Devices.screen(ctx) }
    val p = saved.forPc(pc, screen.h, screen.hz)
    val close = remember { FocusRequester() }
    // The player shows the colour panel over the live game; elsewhere it opens over these settings.
    var color by remember { mutableStateOf(false) }
    fun set(change: (StreamPrefs) -> StreamPrefs) = store.update(change)
    fun custom(change: (StreamPrefs) -> StreamPrefs) = store.update { change(it.forPc(pc, screen.h, screen.hz)).copy(quality = StreamQuality.CUSTOM) }

    PrismDialog(onDismiss = onDismiss, controllerActive = controllerActive, initialFocus = close, onOutside = onOutside) {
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
                ValueSlider("Resolução", when {
                    p.height > screen.h -> "A tela deste celular tem ${screen.h} linhas: acima disso a diferença é pequena"
                    !Decoders.canPlay(if (p.codec == "h264") H264 else HEVC, p.height * 16 / 9, p.height, p.fps) ->
                        "O decodificador deste celular pode não acompanhar ${p.height}p a ${p.fps} fps"
                    else -> pc?.let { "Vai até ${it.w}×${it.h}, a resolução atual do PC" } ?: "Vai até a resolução atual do PC"
                }, StreamPrefs.heights(pc), p.height, StreamPrefs::heightLabel) { h -> custom { it.copy(height = h) } }
                ValueSlider(
                    "Quadros por segundo",
                    when {
                        p.fps > screen.hz -> "A tela deste celular é de ${screen.hz} Hz"
                        else -> pc?.let { "Vai até ${it.hz}, os hertz atuais do monitor do PC" } ?: "Mais quadros também diminuem o atraso"
                    },
                    StreamPrefs.rates(pc), p.fps, { "$it fps" }
                ) { f -> custom { it.copy(fps = f) } }
                ValueSlider(
                    "Bitrate",
                    if (p.autoRate) "Até ${p.kbps / 1000} Mbps: baixa se a rede piorar e volta sozinho" else "Fixo. Todo à esquerda, o app escolhe e acompanha a rede",
                    remember(p.mbps) { StreamPrefs.BITRATES.let { l -> if (p.mbps in l) l else (l + p.mbps).sorted() } },
                    p.mbps, { if (it == 0) "Automático" else "$it Mbps" }
                ) { m -> custom { it.copy(mbps = m) } }
                SettingsSwitchRow(
                    "Poupar bateria",
                    "Tela e decodificador no ritmo do vídeo, por alguns milissegundos a mais. A imagem é a mesma",
                    p.saver
                ) { v -> set { it.copy(saver = v) } }
                Pills("Codec", "HEVC tem mais imagem com a mesma rede; H.264 serve em aparelhos antigos", listOf("auto", "hevc", "h264"), p.codec, {
                    when (it) { "hevc" -> "HEVC"; "h264" -> "H.264"; else -> "Automático" }
                }) { c -> set { it.copy(codec = c) } }
                Pills("Apresentação", if (p.smooth) "Até um quadro de espera, no ritmo da tela" else "Cada quadro aparece assim que fica pronto",
                    listOf(false, true), p.smooth, { if (it) "Mais suave" else "Menor latência" }) { s -> set { it.copy(smooth = s) } }
                ValueSlider("Proteção contra perda", "Dados a mais para refazer o que a rede perder",
                    FEC, p.fec, { if (it == 0) "Desligada" else "$it%" }) { f -> set { it.copy(fec = f) } }
                SettingsSwitchRow("Preencher a tela", "Corta as bordas em vez de mostrar faixas pretas", p.fill) { v -> set { it.copy(fill = v) } }
                Row(
                    Modifier
                        .fillMaxWidth()
                        .prismButton(onClick = { if (onColor != null) onColor() else color = true }, shape = RoundedCornerShape(18.dp), invertOnFocus = true, idleTint = Color.Transparent)
                        .padding(horizontal = 8.dp, vertical = 8.dp),
                    Arrangement.spacedBy(12.dp), Alignment.CenterVertically
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Cor neste celular", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                        Text(p.grade.summary(), color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
                    }
                    Icon(MIcons.Rounded.ChevronRight, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(18.dp))
                }
            }

            Group("SOM") {
                SettingsSwitchRow("Som no celular", "Toca o som do PC aqui", p.audio) { v -> set { it.copy(audio = v) } }
                SettingsSwitchRow("Silenciar o PC", "Só durante a transmissão", p.mutePc) { v -> set { it.copy(mutePc = v) } }
            }

            Group("CONTROLES") {
                Pills("Controles na tela", "No automático, somem com controle, mouse ou teclado conectado",
                    PadShow.entries, p.pad, { it.label }) { v -> set { it.copy(pad = v) } }
                Percent("Tamanho", SIZES, p.padScale) { v -> set { it.copy(padScale = v) } }
                Percent("Opacidade", ALPHAS, p.padAlpha) { v -> set { it.copy(padAlpha = v) } }
                Percent("Opacidade do gato com controle", ALPHAS, p.menuAlpha) { v -> set { it.copy(menuAlpha = v) } }
                Pills("Toque na tela", if (p.touch == TouchMode.TRACKPAD) "Arrastar move o cursor, dois dedos rolam" else "O dedo é o cursor",
                    TouchMode.entries, p.touch, { it.label }) { v -> set { it.copy(touch = v) } }
                Percent("Velocidade do cursor", SPEEDS, p.cursor) { v -> set { it.copy(cursor = v) } }
                SettingsSwitchRow("Vibração", "Ao apertar os botões da tela e quando o jogo pede", p.haptics) { v -> set { it.copy(haptics = v) } }
                SettingsSwitchRow("Trocar A/B e X/Y", "Ordem da Nintendo nos controles da tela", p.swapAB) { v -> set { it.copy(swapAB = v) } }
                Text(
                    "Personalizar os botões da tela",
                    color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium,
                    modifier = Modifier
                        .fillMaxWidth()
                        .prismButton(onClick = { ctx.startActivity(android.content.Intent(ctx, PadEditorActivity::class.java)) }, shape = RoundedCornerShape(18.dp), invertOnFocus = true)
                        .padding(horizontal = 14.dp, vertical = 12.dp)
                )
            }

            val pcs by store.paired.collectAsState()
            Group("APARELHOS PAREADOS") {
                if (pcs.isEmpty()) {
                    Text(
                        "Nenhum ainda. Depois do primeiro código, o PC conecta sem pedir outro.",
                        color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp, modifier = Modifier.padding(8.dp)
                    )
                }
                pcs.forEach { paired ->
                    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(paired.name, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                            Text(
                                "Última conexão: " + android.text.format.DateUtils.getRelativeTimeSpanString(paired.last),
                                color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp
                            )
                        }
                        Text(
                            "Esquecer", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp,
                            modifier = Modifier
                                .prismButton(onClick = { store.forgetPc(paired.id) }, shape = CircleShape, invertOnFocus = true)
                                .padding(horizontal = 14.dp, vertical = 8.dp)
                        )
                    }
                }
            }

            Group("GERAL") {
                SettingsSwitchRow("Painel de desempenho", "Fps, Mbps, perda e atraso no canto do player", p.stats) { v -> set { it.copy(stats = v) } }
                SettingsSwitchRow("Mostrar jogos da rede", "O card aparece quando alguém joga com o PrismHub no PC", p.discover) { v -> set { it.copy(discover = v) } }
            }
        }
    }
    DialogPresence(if (color) Unit else null) { ColorDialog(controllerActive, inPlayer) { color = false } }
}

private val FEC = (0..30 step 5).toList()
private val SIZES = (70..140 step 5).toList()
private val ALPHAS = (15..100 step 5).toList()
private val SPEEDS = (50..300 step 10).toList()

/** A factor kept as a fraction and shown as a percentage. */
@Composable
private fun Percent(title: String, stops: List<Int>, value: Float, onPick: (Float) -> Unit) {
    val now = (value * 100).roundToInt()
    val near = stops.minBy { kotlin.math.abs(it - now) }
    ValueSlider(title, null, stops, near, { "$it%" }) { onPick(it / 100f) }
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
