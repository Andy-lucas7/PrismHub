package com.prismhub.app.stream

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import androidx.compose.material.icons.Icons as MIcons

/**
 * Explains the virtual monitor before anything is installed on the PC, and installs it when a session is
 * open ([session]), calling [installing] so nothing stays over the video. Without one, turning the option on is all it does: the offer comes back on the PC's
 * first stream. [enable] turns ultrawide on; [dismiss] closes the panel.
 */
@Composable
internal fun UltrawideDialog(session: StreamSession?, enable: () -> Unit, installing: () -> Unit = {}, dismiss: () -> Unit) {
    val ctx = LocalContext.current
    val store = remember(ctx) { StreamStore.get(ctx) }
    val have by store.driver.collectAsState()
    // Not installed, or installed without this screen's size: installing (again) adds it.
    val needed = have == "none" || have == "stale"
    // A "done" left from before a removal does not count.
    val step = session?.driverStep?.collectAsState()?.value?.takeUnless { it.step == "done" && needed }
    val first = remember { FocusRequester() }
    val busy = step?.step == "downloading" || step?.step == "waiting"

    Question("Ultrawide (beta)", "", first, dismiss, width = 460.dp) {
        Column(Modifier.fillMaxWidth()) {
            Part("O que muda", "O jogo é desenhado no formato da tela deste celular e preenche ela inteira, sem esticar nem cortar. A resolução escolhida continua sendo a altura; a largura cresce junto.")
            Part("Por que precisa instalar algo no PC", "O monitor do PC não tem esse formato. O Virtual Display Driver cria um segundo monitor, só de software, do tamanho certo. O jogo abre nele enquanto você joga, e no fim as telas voltam ao normal. É gratuito, de código aberto e assinado pela SignPath Foundation (cerca de 200 KB).")
            Part("Na hora de instalar", "Este painel fecha e a proteção de tela do PC sai da frente. O Windows pede permissão na tela do PC: alguém precisa estar lá para clicar em Sim. Ele pode perguntar também se confia no software da SignPath Foundation. A tela do PC pode piscar.")
            Part("Bom saber", "Alguns jogos só usam o formato largo depois de ativar \"ultrawide\" nas opções deles. Antes de uma atualização grande do driver de vídeo, remova o monitor virtual aqui e instale de novo depois: os dois podem conflitar e deixar a tela preta.")
        }
        val status = when (step?.step) {
            "downloading" -> "O PC está baixando o driver…"
            "waiting" -> "Confirme na tela do PC. A instalação continua sozinha."
            "refused" -> "O Windows não liberou. Clique em Sim na tela do PC para instalar."
            "failed" -> step.why
            "done" -> "Instalado. O ultrawide já está valendo."
            else -> if (session != null && have.isEmpty()) "O PrismHub deste PC é de uma versão sem ultrawide. Atualize-o." else null
        }
        if (status != null) {
            Text(status, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
        }
        when {
            busy -> Choice("Fechar", null, Color.Transparent, first, dismiss)
            session != null && have.isEmpty() -> Choice("Fechar", null, Color.Transparent, first, dismiss)
            step?.step == "done" -> Choice("Pronto", null, Color(0x1FFFFFFF), first, dismiss)
            session != null && needed -> {
                Choice("Instalar no PC", MIcons.Rounded.Download, Color(0x1FFFFFFF), first) {
                    enable()
                    session.installDriver()
                    // Out of the way: the person may need to see the PC's screen.
                    dismiss()
                    installing()
                }
                Choice("Agora não", null, Color.Transparent, null, dismiss)
            }
            else -> {
                Choice("Ativar ultrawide", null, Color(0x1FFFFFFF), first) {
                    enable()
                    dismiss()
                }
                Choice("Agora não", null, Color.Transparent, null, dismiss)
            }
        }
    }
}

@Composable
private fun Part(title: String, text: String) {
    Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    Text(text, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp, modifier = Modifier.padding(bottom = 10.dp))
}
