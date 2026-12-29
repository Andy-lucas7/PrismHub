package com.prismhub.app.stream

import android.view.WindowManager
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.screens.SettingsSwitchRow
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.prismButton
import kotlinx.coroutines.flow.StateFlow
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import androidx.compose.material.icons.Icons as MIcons

@Composable
internal fun PlayerOverlay(
    session: StreamSession,
    ui: StateFlow<PlayerUi>,
    store: StreamStore,
    openMenu: (Boolean) -> Unit,
    keyboard: (Boolean) -> Unit,
    key: (code: Int, down: Boolean) -> Unit,
    guide: () -> Unit,
    quit: () -> Unit,
    pictureReady: () -> Boolean,
    end: (closeGame: Boolean?) -> Unit
) {
    val state by ui.collectAsState()
    val phase by session.phase.collectAsState()
    val incoming by StreamHub.transfer.collectAsState()
    // A protected screen or a lost network has its own message
    val transfer = incoming?.takeIf { phase != StreamPhase.ENDED }
    val prefs by store.prefs.collectAsState()
    var settings by remember { mutableStateOf(false) }

    Box(Modifier.fillMaxSize()) {
        AnimatedVisibility(phase != StreamPhase.LIVE && transfer == null, enter = fadeIn(PrismMotion.baseTween()), exit = fadeOut(PrismMotion.baseTween())) {
            Waiting(session, phase)
        }
        if (prefs.stats) Stats(session, store, state.padShown)
        transfer?.let { TransferScene(it, pictureReady, StreamHub::endTransfer, overBackdrop = true) }

        // With a gamepad the handle leaves after 3 s and comes back with a touch on the screen.
        var handle by remember { mutableStateOf(true) }
        LaunchedEffect(state.gamepad, state.touched, state.menu) {
            handle = true
            if (state.gamepad) {
                delay(3000)
                handle = false
            }
        }
        // Small handle for the menu: thin on the screen, wide for the finger
        if (!state.menu && handle && transfer == null) Box(
            Modifier
                .align(Alignment.TopCenter)
                .size(64.dp, 30.dp)
                .clickable(remember { MutableInteractionSource() }, indication = null) { openMenu(true) },
            contentAlignment = Alignment.TopCenter
        ) { Box(Modifier.padding(top = 5.dp).size(34.dp, 4.dp).clip(CircleShape).background(Color(0x59FFFFFF))) }

        // Mouse mode, under the handle (the pad has its own buttons on both sides): only with the pad.
        if (state.padShown && !state.menu && transfer == null) Box(
            Modifier
                .align(Alignment.TopCenter)
                .offset(y = 30.dp)
                .size(34.dp)
                .clip(CircleShape)
                .background(if (prefs.mouseMode) Color(0xE6FFFFFF) else Color(0x40FFFFFF))
                .clickable(remember { MutableInteractionSource() }, indication = null) {
                    store.update { it.copy(mouseMode = !it.mouseMode) }
                },
            contentAlignment = Alignment.Center
        ) {
            Icon(
                MIcons.Rounded.TouchApp, "Modo mouse",
                tint = if (prefs.mouseMode) PrismColors.PureBlack else PrismColors.PureWhite, modifier = Modifier.size(19.dp)
            )
        }

        val block by session.adminBlock.collectAsState()
        var ignored by remember { mutableStateOf(false) }
        block?.takeIf { !ignored && !state.menu && transfer == null && phase == StreamPhase.LIVE }?.let {
            AdminCard(it, session::elevate, { ignored = true }, Modifier.align(Alignment.TopCenter).padding(top = 72.dp))
        }

        if (state.typing && !state.menu && transfer == null) FunctionKeys(
            prefs.haptics, key,
            Modifier
                .align(Alignment.BottomCenter)
                .windowInsetsPadding(WindowInsets.ime.union(WindowInsets.displayCutout))
                .padding(horizontal = 8.dp, vertical = 6.dp)
        )

        AnimatedVisibility(
            state.notice != null, Modifier.align(Alignment.BottomCenter).padding(bottom = 22.dp),
            enter = fadeIn(PrismMotion.fastTween()), exit = fadeOut(PrismMotion.fastTween())
        ) {
            var last by remember { mutableStateOf("") }
            state.notice?.let { last = it }
            Text(
                last, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp, fontWeight = FontWeight.Medium,
                modifier = Modifier.clip(CircleShape).background(PrismColors.GlassCarbonDense).padding(horizontal = 18.dp, vertical = 10.dp)
            )
        }
    }

    if (state.menu) {
        if (settings) StreamSettingsDialog(controllerActive = true, inPlayer = true) { settings = false }
        else PlayerMenu(prefs, store, session, close = { openMenu(false) }, settings = { settings = true }, keyboard = { openMenu(false); keyboard(true) },
            guide = { openMenu(false); guide() }, quit = quit)
    }
    if (state.confirmQuit) QuitDialog(session, end)
}

/** Does not take the focus: a gamepad keeps playing, it works in these games. */
@Composable
private fun AdminCard(block: AdminBlock, elevate: () -> Unit, ignore: () -> Unit, modifier: Modifier) {
    Column(
        modifier
            .padding(horizontal = 16.dp)
            .widthIn(max = 380.dp)
            .clip(RoundedCornerShape(22.dp))
            .background(PlayerPanel)
            .padding(16.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally
    ) {
        Text(
            when {
                block.asking -> "Reabrindo o PrismHub no PC. Se o Windows pedir, confirme lá."
                block.why.isNotEmpty() -> block.why
                else -> "Este jogo está rodando como administrador no PC: mouse e teclado não funcionam."
            },
            color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp, textAlign = TextAlign.Center
        )
        if (!block.asking) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            CardButton("Agora não", Color(0x1FFFFFFF), ignore)
            CardButton("Abrir como administrador", Color(0x59FFFFFF), elevate)
        }
    }
}

@Composable
private fun CardButton(label: String, tint: Color, onClick: () -> Unit) {
    Text(
        label, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.clip(CircleShape).background(tint).clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp)
    )
}

/** Over the video there is no hub to blur, and the picture would show through the options. */
internal val PlayerPanel = Color(0xF2101014)

/** The dialog has a window of its own: without this the system bars come back over the game. */
@Composable
internal fun KeepFullScreen() {
    val window = (LocalView.current.parent as? DialogWindowProvider)?.window ?: return
    LaunchedEffect(window) {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.getInsetsController(window, window.decorView).hide(WindowInsetsCompat.Type.systemBars())
    }
}

@Composable
private fun PlayerMenu(
    prefs: StreamPrefs, store: StreamStore, session: StreamSession, close: () -> Unit, settings: () -> Unit,
    keyboard: () -> Unit, guide: () -> Unit, quit: () -> Unit
) {
    val first = remember { FocusRequester() }
    val info by session.info.collectAsState()
    PrismDialog(onDismiss = close, controllerActive = true, initialFocus = first, contentAlignment = Alignment.CenterEnd) {
        KeepFullScreen()
        Column(
            Modifier
                .padding(12.dp)
                .width(360.dp)
                .glass()
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Column(Modifier.padding(start = 6.dp)) {
                Text(session.title.ifEmpty { session.pcName }, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 20.sp, maxLines = 1)
                Text(
                    info?.let { "${session.pcName} · ${it.w}×${it.h} · ${it.fps} fps · ${it.codec.uppercase(Locale.ROOT)}" } ?: session.pcName,
                    color = Color(0xB3FFFFFF), fontFamily = PrismFonts.Inter, fontSize = 11.sp
                )
            }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                Tile(MIcons.Rounded.PlayArrow, "Continuar", Modifier.weight(1f), first, close)
                Tile(MIcons.Rounded.Keyboard, "Teclado", Modifier.weight(1f), null, keyboard)
                Tile(MIcons.Rounded.SportsEsports, "Guia", Modifier.weight(1f), null, guide)
                Tile(MIcons.Rounded.Tune, "Ajustes", Modifier.weight(1f), null, settings)
            }
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(Color(0x14FFFFFF)).padding(6.dp)) {
                Pills("Controles na tela", null, PadShow.entries, prefs.pad, { it.label }) { v -> store.update { it.copy(pad = v) } }
                Pills("Toque na tela", null, TouchMode.entries, prefs.touch, { it.label }) { v -> store.update { it.copy(touch = v) } }
                SettingsSwitchRow("Painel de desempenho", "Fps, Mbps, perda e atraso", prefs.stats) { v -> store.update { it.copy(stats = v) } }
            }
            Row(
                Modifier
                    .fillMaxWidth()
                    .prismButton(onClick = quit, shape = CircleShape, focusedScale = 1.02f, invertOnFocus = true, idleTint = Color(0x40FF453A))
                    .padding(vertical = 12.dp),
                Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically
            ) {
                Icon(MIcons.Rounded.PowerSettingsNew, null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
                Text("Encerrar transmissão", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/** Dark glass over the blurred game, with a thin edge of light. */
internal fun Modifier.glass(): Modifier {
    val shape = RoundedCornerShape(30.dp)
    return clip(shape).background(Color(0x80101016)).border(1.dp, Color(0x26FFFFFF), shape)
}

@Composable
private fun Tile(icon: ImageVector, label: String, modifier: Modifier, focus: FocusRequester?, onClick: () -> Unit) {
    Column(
        modifier
            .prismButton(onClick = onClick, shape = RoundedCornerShape(20.dp), focusedScale = 1.05f, invertOnFocus = true, idleTint = Color(0x1AFFFFFF), focusRequester = focus)
            .padding(vertical = 13.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally
    ) {
        Icon(icon, null, tint = PrismColors.PureWhite, modifier = Modifier.size(22.dp))
        Text(label, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 11.sp, fontWeight = FontWeight.Medium, maxLines = 1)
    }
}

@Composable
private fun Waiting(session: StreamSession, phase: StreamPhase) {
    val pcs by StreamHub.pcs.collectAsState()
    val art = pcs.find { it.pc == session.pcId }?.art
    val image = remember(art) { art?.asImageBitmap() }
    // While it comes back, the last picture stays under a dark veil
    val veil = if (phase == StreamPhase.LAUNCHING) Color.Black else Color(0xB3000000)
    Box(Modifier.fillMaxSize().background(veil), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
            if (image != null && phase == StreamPhase.LAUNCHING) {
                Image(image, null, Modifier.size(104.dp, 156.dp).clip(RoundedCornerShape(16.dp)), contentScale = ContentScale.Crop)
            }
            Text(
                when (phase) {
                    StreamPhase.LAUNCHING -> if (session.title.isEmpty()) "Abrindo no ${session.pcName}" else "Abrindo ${session.title}"
                    StreamPhase.PAUSED -> "O Windows está em uma tela protegida"
                    StreamPhase.RECONNECTING -> "Reconectando ao ${session.pcName}"
                    else -> "Encerrando"
                },
                color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 17.sp
            )
            if (phase == StreamPhase.PAUSED) {
                Text("A imagem volta quando ela fechar no PC.", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp)
            } else {
                CircularProgressIndicator(Modifier.size(22.dp), color = PrismColors.PureWhite, strokeWidth = 2.dp)
            }
        }
    }
}

/** Dragged anywhere; a tap switches between everything and just fps and total delay. */
@Composable
private fun Stats(session: StreamSession, store: StreamStore, padShown: Boolean) {
    val s by session.stats.collectAsState()
    val i by session.info.collectAsState()
    val prefs by store.prefs.collectAsState()
    val v = s ?: return
    fun f(x: Float) = String.format(Locale.ROOT, "%.1f", x)
    val corner = with(LocalDensity.current) { Offset(8.dp.toPx(), (if (padShown) 72.dp else 6.dp).toPx()) }
    val cutout = WindowInsets.displayCutout.getLeft(LocalDensity.current, LocalLayoutDirection.current)
    var room by remember { mutableStateOf(IntSize.Zero) }
    var own by remember { mutableStateOf(IntSize.Zero) }
    var drag by remember { mutableStateOf<Offset?>(null) }
    fun inside(o: Offset) = Offset(
        o.x.coerceIn(0f, (room.width - own.width).coerceAtLeast(0).toFloat()),
        o.y.coerceIn(0f, (room.height - own.height).coerceAtLeast(0).toFloat())
    )
    val saved = if (prefs.statsX < 0) Offset(corner.x + cutout, corner.y) else Offset(prefs.statsX * room.width, prefs.statsY * room.height)
    Box(Modifier.fillMaxSize().onSizeChanged { room = it }) {
        Text(
            if (prefs.statsCompact) "${v.shown} fps  ${f(v.totalMs)} ms" else
                "${v.received}/${v.shown} fps  ${i?.h ?: 0}p ${i?.codec.orEmpty()}  ${f(v.mbps)} Mbps  " +
                    "PC ${f(v.hostMs)}  rede ${f(v.netMs)}  decod. ${f(v.decodeMs)}  total ${f(v.totalMs)} ms  perda ${f(v.loss)}%",
            color = PrismColors.PureWhite, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp,
            modifier = Modifier
                .offset { inside(drag ?: saved).let { IntOffset(it.x.roundToInt(), it.y.roundToInt()) } }
                .onSizeChanged { own = it }
                .pointerInput(Unit) { detectTapGestures { store.update { it.copy(statsCompact = !it.statsCompact) } } }
                .pointerInput(room, saved) {
                    detectDragGestures(
                        onDragStart = { drag = inside(saved) },
                        onDragCancel = { drag = null },
                        onDragEnd = {
                            val end = drag
                            if (end != null && room.width > 0) store.update { it.copy(statsX = end.x / room.width, statsY = end.y / room.height) }
                            drag = null
                        }
                    ) { change, by ->
                        change.consume()
                        drag = inside((drag ?: saved) + by)
                    }
                }
                .clip(RoundedCornerShape(7.dp)).background(Color(0x99000000)).padding(horizontal = 8.dp, vertical = 5.dp)
        )
    }
}
