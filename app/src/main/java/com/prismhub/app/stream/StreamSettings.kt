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
internal fun StreamSettingsDialog(controllerActive: Boolean, inPlayer: Boolean = false, session: StreamSession? = null, onColor: (() -> Unit)? = null, onControls: (() -> Unit)? = null, onOutside: (() -> Unit)? = null, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    val store = remember(ctx) { StreamStore.get(ctx) }
    val saved by store.prefs.collectAsState()
    val pc by store.pcScreen.collectAsState()
    val screen = remember(ctx) { Devices.screen(ctx) }
    val p = saved.forPc(pc, screen.h, screen.hz)
    val close = remember { FocusRequester() }
    // The player shows the colour panel over the live game; elsewhere it opens over these settings.
    var color by remember { mutableStateOf(false) }
    var controls by remember { mutableStateOf(false) }
    var explain by remember { mutableStateOf(false) }
    val driver by store.driver.collectAsState()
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
                        "${StreamPrefs.heightLabel(p.height)} · ${p.fps} fps · ${p.kbpsFor(screen.w, screen.h) / 1000} Mbps",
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
                    !Decoders.canPlay(if (p.codec == "h264") H264 else HEVC, if (p.widens(screen.w, screen.h)) p.height * screen.w / screen.h else p.height * 16 / 9, p.height, p.fps) ->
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
                    "Até ${p.kbpsFor(screen.w, screen.h) / 1000} Mbps: baixa se a rede não aguentar e volta sozinho. Todo à esquerda, o app escolhe o teto",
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
                if (screen.w * 9 > screen.h * 16) {
                    SettingsSwitchRow(
                        "Ultrawide (beta)",
                        "O jogo no formato desta tela, por um monitor virtual no PC. Alguns jogos pedem para ativar nas opções deles",
                        p.wide
                    ) { v ->
                        if (v && driver != "ours" && driver != "other") explain = true else set { it.copy(wide = v) }
                    }
                    // Only what PrismHub installed, and only with the PC listening.
                    if (session != null && (driver == "ours" || driver == "stale") && !p.wide) {
                        val step by session.driverStep.collectAsState()
                        val label = when (step?.step) {
                            "waiting" -> "Confirme na tela do PC…"
                            "refused" -> "O Windows não liberou. Tentar de novo"
                            "failed" -> "Não removeu. Tentar de novo"
                            else -> "Remover o monitor virtual do PC"
                        }
                        Choice(label, null, Color.Transparent, null) { if (step?.step != "waiting") session.removeDriver() }
                    }
                }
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
                Row(
                    Modifier
                        .fillMaxWidth()
                        .prismButton(onClick = { if (onControls != null) onControls() else controls = true }, shape = RoundedCornerShape(18.dp), invertOnFocus = true, idleTint = Color.Transparent)
                        .padding(horizontal = 8.dp, vertical = 8.dp),
                    Arrangement.spacedBy(12.dp), Alignment.CenterVertically
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Controle", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                        Text("Xbox, PS5 ou Nintendo, botões da tela, toque e vibração", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
                    }
                    Icon(MIcons.Rounded.ChevronRight, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(18.dp))
                }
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
    DialogPresence(if (explain) Unit else null) {
        UltrawideDialog(session, { set { it.copy(wide = true) } }, installing = onDismiss) { explain = false }
    }
    DialogPresence(if (color) Unit else null) { ColorDialog(controllerActive, inPlayer) { color = false } }
    DialogPresence(if (controls) Unit else null) {
        ControlSettingsDialog(controllerActive, onEdit = { ctx.startActivity(android.content.Intent(ctx, PadEditorActivity::class.java)) }) { controls = false }
    }
}

private val FEC = (0..30 step 5).toList()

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
