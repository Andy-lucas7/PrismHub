package com.prismhub.app.stream

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.material.icons.rounded.AdminPanelSettings
import androidx.compose.material.icons.rounded.Cast
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.prismButton
import androidx.compose.material.icons.Icons as MIcons

/**
 * Ending the transmission of a game this phone opened: leave it open on the PC or close it there.
 * [choose] gets whether the game closes, or null when the person gives up.
 */
@Composable
internal fun QuitDialog(session: StreamSession, choose: (closeGame: Boolean?) -> Unit) {
    val keep = remember { FocusRequester() }
    Question(
        "Encerrar transmissão", "Fechar ${session.title.ifEmpty { "o jogo" }} no ${session.pcName} também?",
        keep, { choose(null) }
    ) {
        Choice("Deixar o jogo aberto", MIcons.Rounded.Cast, Color(0x1FFFFFFF), keep) { choose(false) }
        Choice("Fechar o jogo também", MIcons.Rounded.PowerSettingsNew, Color(0x40FF453A), null) { choose(true) }
        Choice("Cancelar", null, Color.Transparent, null) { choose(null) }
    }
}

/**
 * The game on the PC runs as administrator: Windows drops the mouse and keys sent by a common program, so
 * the person may reopen PrismHub there as administrator.
 */
@Composable
internal fun AdminDialog(session: StreamSession, game: String, refused: Boolean) {
    val reopen = remember { FocusRequester() }
    val what = game.ifEmpty { "O jogo" }
    val text = "$what está como administrador no ${session.pcName}: mouse e teclado do celular não chegam nele. " +
        "Reabrir o PrismHub como administrador resolve, até ele ser fechado. O jogo continua aberto." +
        if (refused) "\n\nO Windows não liberou. Confirme com \"Sim\" na tela do PC." else ""
    Question("Jogo como administrador", text, reopen, session::dismissAdmin) {
        Choice("Reabrir como administrador", MIcons.Rounded.AdminPanelSettings, Color(0x1FFFFFFF), reopen, session::elevate)
        Choice("Agora não", null, Color.Transparent, null, session::dismissAdmin)
    }
}

/** A question over the video, with its answers below. */
@Composable
internal fun Question(title: String, text: String, initial: FocusRequester, dismiss: () -> Unit, width: Dp = 360.dp, choices: @Composable () -> Unit) {
    val shape = RoundedCornerShape(30.dp)
    PrismDialog(onDismiss = dismiss, controllerActive = true, initialFocus = initial) {
        KeepFullScreen()
        Column(
            Modifier
                .padding(16.dp)
                .widthIn(max = width)
                .fillMaxWidth()
                .clip(shape)
                .background(Color(0xF2101016))
                .border(1.dp, Color(0x26FFFFFF), shape)
                // Short landscape screens
                .verticalScroll(rememberScrollState())
                .padding(18.dp),
            Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally
        ) {
            Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 20.sp)
            if (text.isNotEmpty()) Text(
                text, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp, textAlign = TextAlign.Center,
                modifier = Modifier.padding(bottom = 6.dp)
            )
            choices()
        }
    }
}

@Composable
internal fun Choice(label: String, icon: ImageVector?, tint: Color, focus: FocusRequester?, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .prismButton(onClick = onClick, shape = CircleShape, focusedScale = 1.02f, invertOnFocus = true, idleTint = tint, focusRequester = focus)
            .padding(vertical = 12.dp),
        Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically
    ) {
        if (icon != null) Icon(icon, null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
        Text(label, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    }
}
