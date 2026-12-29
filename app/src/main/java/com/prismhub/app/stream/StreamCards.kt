package com.prismhub.app.stream

import androidx.compose.ui.graphics.asComposeRenderEffect
import android.graphics.Shader
import android.graphics.RuntimeShader
import android.graphics.RenderEffect
import com.prismhub.app.ui.theme.staggeredEnter
import com.prismhub.app.ui.theme.rememberStaggerEntranceActive
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.animation.core.tween
import kotlin.math.roundToInt
import com.prismhub.app.ui.components.LocalDialogLeaving
import com.prismhub.app.ui.theme.PrismFocusMoveSound
import com.prismhub.app.ui.theme.prismGlass
import com.prismhub.app.ui.theme.PrismGlass
import com.prismhub.app.audio.Sfx
import com.prismhub.app.audio.PrismSounds
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.layout.positionOnScreen
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.layout
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.BiasAlignment
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.R
import androidx.compose.animation.core.spring
import androidx.compose.foundation.border
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Brush
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.ui.components.GlassPillButton
import com.prismhub.app.ui.components.KeyHint
import com.prismhub.app.ui.components.DialogPresence
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.components.lateArtFade
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.prismPopupPanel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import androidx.compose.material.icons.Icons as MIcons

/**
 * What the paired PCs of this network offer, in the header beside the left-hand items: the game running
 * there and the way into its library.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StreamCards(modifier: Modifier = Modifier) {
    val pcs by StreamHub.pcs.collectAsState()
    val session by StreamHub.session.collectAsState()
    val code by StreamHub.code.collectAsState()
    val hosts by StreamHub.hosts.collectAsState()
    val hidden = remember { mutableStateListOf<String>() }
    var ending by remember { mutableStateOf<StreamSession?>(null) }
    ending?.takeIf { it === session }?.let { s ->
        QuitDialog(s) { closeGame ->
            ending = null
            if (closeGame != null) s.end(closeGame)
        }
    }
    val ctx = LocalContext.current
    val shelf by StreamHub.library.collectAsState()
    val transfer by StreamHub.transfer.collectAsState()
    val out = shelf != null && transfer == null
    val pill by animateFloatAsState(if (out) 0f else 1f, tween(60, delayMillis = if (out) 0 else LIBRARY_EXIT_MS - 60), label = "pill")
    // The code's window already shows the same game
    if (code != null) return
    // Side by side where there is room, as in the landscape header; wrapped where there is not
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val s = session
        if (s != null) {
            PlayerCapsule(
                name = s.title.ifEmpty { "Voltar à transmissão" },
                art = pcs.find { it.pc == s.pcId }?.art,
                onPlay = { StreamHub.resume(ctx, pcs.find { it.pc == s.pcId }?.art, playerPad) },
                onClose = { if (s.canCloseGame) ending = s else s.end() }
            )
        } else {
            pcs.filter { "${it.pc}/${it.title}" !in hidden }.take(1).forEach { g ->
                key(g.pc, g.title) {
                    PlayerCapsule(
                        name = g.title.ifEmpty { "Jogo no PC" },
                        art = g.art,
                        onPlay = { StreamHub.play(g, playerPad) },
                        onClose = { hidden.add("${g.pc}/${g.title}") }
                    )
                }
            }
            // No way to dismiss it: it is there whenever a paired PC has PrismHub open.
            hosts.firstOrNull()?.let { h ->
                GlassPillButton(
                    "Jogar no PC", WindowsMark, onClick = { StreamHub.openLibrary(h) },
                    modifier = Modifier
                        .height(CAPSULE)
                        // While the menu is out it *is* this button: the button is not left behind
                        .graphicsLayer { alpha = pill }
                        .onGloballyPositioned { libraryOrigin = Rect(it.positionOnScreen(), it.size.toSize()) },
                    // Only what the controller button opens shows its key
                    hint = ControllerAction.OPEN_STREAM.takeIf { pcs.isEmpty() }
                )
            }
        }
    }
}

/** What a controller button opens: the first card, when there is one. */
fun openStreamFromPad(context: android.content.Context) {
    if (StreamHub.session.value != null) {
        context.startActivity(
            android.content.Intent(context, StreamActivity::class.java).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        )
    } else {
        StreamHub.pcs.value.firstOrNull()?.let { StreamHub.play(it, playerPad) }
            ?: StreamHub.hosts.value.firstOrNull()?.let(StreamHub::openLibrary)
    }
}

/**
 * A game of a PC, as one more piece of the header: a glass capsule as tall as the round buttons, with the
 * cover, the name, the Windows mark, play and close. It is born a round button with the cover, opens with
 * the expand spring and then stays still.
 */
@Composable
private fun PlayerCapsule(
    name: String,
    art: android.graphics.Bitmap?,
    onPlay: () -> Unit,
    onClose: () -> Unit
) {
    val ctx = LocalContext.current
    val still = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }
    val open = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(Unit) { open.animateTo(1f, PrismMotion.ExpandFloatSpring) }
    val image = remember(art) { art?.asImageBitmap() }

    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val pressed by source.collectIsPressedAsState()
    PrismFocusMoveSound(focused)
    // Controller focus turns it solid white with black content, like the menus
    val glass by animateColorAsState(
        when { focused -> PrismGlass.SelectedFocused; pressed -> PrismGlass.Pressed; else -> PrismGlass.Idle },
        PrismGlass.invertTween(), label = "capsule"
    )
    val ink by animateColorAsState(if (focused) PrismColors.PureBlack else PrismColors.PureWhite, PrismGlass.invertTween(), label = "ink")
    val scale by animateFloatAsState(if (pressed) 0.96f else if (focused) 1.04f else 1f, label = "capsule")
    // Once pressed it is the card in flight: the one here gives its place up
    val flying = StreamHub.transfer.collectAsState().value != null
    val parts = remember { arrayOfNulls<Rect>(4) }
    val radius = with(LocalDensity.current) { CAPSULE.toPx() / 2 }
    fun note(i: Int) = Modifier.onGloballyPositioned {
        parts[i] = Rect(it.positionOnScreen(), it.size.toSize())
        val (bounds, cover, title, play) = parts
        if (bounds != null && cover != null) playerPad = Launchpad(bounds, cover, title, radius, play)
    }

    Row(
        Modifier
            .graphicsLayer { scaleX = scale; scaleY = scale; alpha = if (flying) 0f else 1f }
            .then(note(0))
            // Only the layout follows the spring: the capsule grows without recomposing
            .layout { measurable, constraints ->
                val p = measurable.measure(constraints.copy(minWidth = 0))
                val round = CAPSULE.roundToPx()
                val width = (round + (p.width - round) * open.value).roundToInt().coerceAtLeast(round)
                layout(width, p.height) { p.place(0, 0) }
            }
            .prismGlass(PrismShapes.Pill, glass)
            .height(CAPSULE)
            .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Row(
            Modifier
                .weight(1f, fill = false)
                .clickable(source, indication = null) {
                    PrismSounds.play(Sfx.SELECT)
                    onPlay()
                },
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(Modifier.size(ROUND).then(note(1)).clip(CircleShape).background(Color(0x1FFFFFFF)), contentAlignment = Alignment.Center) {
                if (image != null) Image(image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alignment = BiasAlignment(0f, -0.3f))
                else Image(painterResource(R.drawable.ic_prism_cat_logo), null, Modifier.size(24.dp), colorFilter = ColorFilter.tint(ink))
            }
            Text(
                name, Modifier.weight(1f, fill = false).widthIn(max = 180.dp).padding(start = 10.dp, end = 7.dp).then(note(2)),
                color = ink, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 14.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis
            )
            Icon(WindowsMark, "Do PC", tint = ink, modifier = Modifier.size(13.dp))
            Box(Modifier.padding(start = 12.dp)) {
                Box(
                    Modifier.size(ROUND).then(note(3)).clip(CircleShape).background(if (focused) PrismColors.PureBlack else PrismGlass.Selected),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        MIcons.Rounded.PlayArrow, "Jogar", modifier = Modifier.size(20.dp),
                        tint = if (focused) PrismColors.PureWhite else PrismColors.PureBlack
                    )
                }
                KeyHint(ControllerAction.OPEN_STREAM, Modifier.align(Alignment.BottomEnd).offset(5.dp, 4.dp))
            }
        }
        Box(
            Modifier.padding(start = 2.dp).size(ROUND).prismButton(onClick = onClose, shape = CircleShape, invertOnFocus = true, idleTint = Color.Transparent),
            contentAlignment = Alignment.Center
        ) { Icon(MIcons.Rounded.Close, "Fechar", tint = ink, modifier = Modifier.size(17.dp)) }
    }
}

private val CAPSULE = 42.dp
private val ROUND = 34.dp

/** The four panes: what says "this is on the PC". */
internal val WindowsMark: ImageVector by lazy {
    ImageVector.Builder("WindowsMark", 10.dp, 10.dp, 10f, 10f).apply {
        for (x in listOf(0f, 5.4f)) for (y in listOf(0f, 5.4f)) {
            path(fill = SolidColor(Color.White)) {
                moveTo(x, y); horizontalLineToRelative(4.6f); verticalLineToRelative(4.6f); horizontalLineToRelative(-4.6f); close()
            }
        }
    }.build()
}

/** The player as it is on screen, to turn into the card. */
private var playerPad: Launchpad? = null

/** Where the glass of the menu is on screen, for the hub to bend what shows through it. */
private var glassAt by mutableStateOf<Rect?>(null)

/** Where the library was opened from, in screen coordinates. */
private var libraryOrigin: Rect? = null

/**
 * The window grows out of the button that opened it and goes back into it: a container that travels and
 * widens, with the content fading in once there is room. Without an origin (a controller shortcut before
 * the header is laid out) it grows from its own centre.
 */
@Composable
private fun Modifier.growFrom(origin: Rect?): Modifier {
    val context = LocalContext.current
    val leaving = LocalDialogLeaving.current
    val picked = StreamHub.transfer.collectAsState().value != null
    val still = remember(context) { PrismMotion.isPowerSaveOrReducedMotion(context) }
    val progress = remember { Animatable(if (still) 1f else 0f) }
    var at by remember { mutableStateOf(Offset.Unspecified) }
    LaunchedEffect(leaving) {
        if (still) return@LaunchedEffect
        if (leaving) {
            if (!picked) progress.animateTo(0f, tween(LIBRARY_EXIT_MS, easing = PrismMotion.Easing.Decelerate))
        }
        else {
            // The dialog waits two frames for its insets before showing
            withFrameNanos { }
            withFrameNanos { }
            progress.animateTo(1f, PrismMotion.ExpandFloatSpring)
        }
    }
    return this
        .onGloballyPositioned { if (progress.value == 0f || at == Offset.Unspecified) at = it.positionOnScreen() }
        .graphicsLayer {
            val p = progress.value.coerceIn(0f, 1f)
            val from = origin ?: Rect(Offset(at.x + size.width / 2 - 60.dp.toPx(), at.y + size.height / 2 - 21.dp.toPx()), Size(120.dp.toPx(), 42.dp.toPx()))
            val here = if (at == Offset.Unspecified) from.topLeft else at
            val width = from.width + (size.width - from.width) * p
            val height = from.height + (size.height - from.height) * p
            translationX = (from.center.x - (here.x + size.width / 2)) * (1f - p)
            translationY = (from.center.y - (here.y + size.height / 2)) * (1f - p)
            clip = p < 1f
            shape = if (p < 1f) CenteredRound(width, height, (from.height / 2) + (32.dp.toPx() - from.height / 2) * p) else RoundedCornerShape(32.dp)
            compositingStrategy = CompositingStrategy.ModulateAlpha
        }
        .clip(RoundedCornerShape(32.dp))
        .drawWithContent {
            drawContent()
            // The content surfaces out of the dark as the window takes shape
            val veil = 1f - ((progress.value - 0.25f) / 0.5f).coerceIn(0f, 1f)
            if (veil > 0f) drawRect(Color(0xFF2C2E38).copy(alpha = veil))
        }
}

private class CenteredRound(private val width: Float, private val height: Float, private val corner: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val x = (size.width - width) / 2
        val y = (size.height - height) / 2
        return Outline.Rounded(RoundRect(Rect(x, y, x + width, y + height), CornerRadius(corner)))
    }
}

/** "Jogar no PC": the paired PC's library. Picking a game opens it there and streams it here, without a code. */
@Composable
fun PcLibraryDialog(controllerActive: Boolean) {
    val library by StreamHub.library.collectAsState()
    val transfer by StreamHub.transfer.collectAsState()
    // A window of its own would cover the transfer
    DialogPresence(library.takeIf { transfer == null }, exitMs = LIBRARY_EXIT_MS) { PcLibraryPanel(it, controllerActive) }
}

@Composable
private fun PcLibraryPanel(l: PcLibrary, controllerActive: Boolean) {
    val close = remember { FocusRequester() }
    PrismDialog(onDismiss = StreamHub::closeLibrary, controllerActive = controllerActive, initialFocus = close) {
        Column(
            Modifier
                .padding(16.dp)
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .growFrom(libraryOrigin)
                // Frosted glass, no outline: the hub behind, blurred hard and slightly bent, shows through
                .onGloballyPositioned { glassAt = Rect(it.positionOnScreen(), it.size.toSize()) }
                .background(Color(0x400C0E12))
                .padding(horizontal = 22.dp, vertical = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Jogar no PC", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 22.sp)
                    Text(
                        l.error.ifEmpty { if (l.opening != null) "Abrindo no ${l.name}…" else "Biblioteca do ${l.name}" },
                        color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis
                    )
                }
                Box(
                    Modifier.size(34.dp).prismButton(onClick = StreamHub::closeLibrary, shape = PrismShapes.Pill, focusRequester = close),
                    contentAlignment = Alignment.Center
                ) { Icon(MIcons.Rounded.Close, "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp)) }
            }
            val games = l.games
            val entering = rememberStaggerEntranceActive()
            if (games.isNullOrEmpty()) {
                Box(Modifier.fillMaxWidth().height(160.dp), contentAlignment = Alignment.Center) {
                    Text(
                        when { l.error.isNotEmpty() -> l.error; games == null -> "Buscando os jogos…"; else -> "Nenhum jogo na biblioteca do PC." },
                        color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 13.sp
                    )
                }
            } else {
                LazyVerticalGrid(
                    GridCells.Adaptive(118.dp),
                    Modifier.heightIn(max = 520.dp),
                    contentPadding = PaddingValues(8.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp)
                ) {
                    itemsIndexed(games, key = { _, g -> g.id }) { index, g ->
                        val image by produceState(StreamHub.readyCover(g)?.asImageBitmap(), g.artHash, g.jpeg != null) {
                            value = withContext(Dispatchers.IO) { StreamHub.cover(g) }?.asImageBitmap()
                        }
                        val fade = lateArtFade(image != null)
                        val source = remember { MutableInteractionSource() }
                        val focused by source.collectIsFocusedAsState()
                        val pressed by source.collectIsPressedAsState()
                        val scale by animateFloatAsState(
                            if (pressed) 0.95f else if (focused) 1.06f else 1f, spring(dampingRatio = 0.6f, stiffness = 500f), label = "tile"
                        )
                        val round = RoundedCornerShape(18.dp)
                        // Where the cover and the name are, for the card to leave from them
                        val spots = remember { arrayOfNulls<Rect>(2) }
                        val corner = with(LocalDensity.current) { 18.dp.toPx() }
                        Column(
                            Modifier
                                .staggeredEnter(index, entering)
                                .graphicsLayer { scaleX = scale; scaleY = scale; alpha = if (l.opening == g.id) 0f else 1f }
                                .clickable(source, indication = null) {
                                    val cover = spots[0]
                                    StreamHub.playFromLibrary(g.id, cover?.let { Launchpad(it, it, spots[1], corner) })
                                },
                            verticalArrangement = Arrangement.spacedBy(7.dp)
                        ) {
                            Box(
                                Modifier
                                    .fillMaxWidth()
                                    .aspectRatio(2f / 3f)
                                    .onGloballyPositioned { spots[0] = Rect(it.positionOnScreen(), it.size.toSize()) }
                                    .clip(round)
                                    .background(Color(0x14FFFFFF))
                                    .then(if (focused || l.opening == g.id) Modifier.border(2.dp, Color.White, round) else Modifier),
                                contentAlignment = Alignment.Center
                            ) {
                                image?.let { Image(it, g.title, Modifier.fillMaxSize().then(fade), contentScale = ContentScale.Crop) }
                                    ?: Image(painterResource(R.drawable.ic_prism_cat_logo), null, Modifier.size(52.dp), colorFilter = ColorFilter.tint(Color(0x99FFFFFF)))
                                if (l.opening == g.id) Box(Modifier.fillMaxSize().background(Color(0x99000000)), contentAlignment = Alignment.Center) {
                                    CircularProgressIndicator(Modifier.size(26.dp), color = Color.White, strokeWidth = 2.dp)
                                }
                            }
                            Text(
                                g.title, color = if (focused) PrismColors.PureWhite else Color(0xCCFFFFFF), fontFamily = PrismFonts.Inter,
                                fontWeight = FontWeight.Medium, fontSize = 12.sp, lineHeight = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.padding(horizontal = 2.dp)
                                    .onGloballyPositioned { spots[1] = Rect(it.positionOnScreen(), it.size.toSize()) }
                            )
                        }
                    }
                }
            }
        }
    }
}

/** The code to type on the PC: six places, the time left around the cover, and what to do. */
@Composable
fun PairCodeDialog(controllerActive: Boolean) {
    val code by StreamHub.code.collectAsState()
    DialogPresence(code) { PairCodePanel(it, controllerActive) }
}

@Composable
private fun PairCodePanel(c: PairCode, controllerActive: Boolean) {
    val pcs by StreamHub.pcs.collectAsState()
    val cancel = remember { FocusRequester() }
    PrismDialog(onDismiss = StreamHub::hideCode, controllerActive = controllerActive, initialFocus = cancel) {
        val game = pcs.firstOrNull()
        Row(
            Modifier
                .padding(16.dp)
                .widthIn(max = 640.dp)
                .prismPopupPanel(RoundedCornerShape(30.dp))
                .padding(26.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(26.dp)
        ) {
            TimeRing(c, game?.art)
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text("Digite este código no PC", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 20.sp)
                    Text(
                        if (game == null) "No PC, abra o PrismHub e toque em Transmitir."
                        else "No ${game.name}, toque em Transmitir${if (game.title.isEmpty()) "." else " para jogar ${game.title} aqui."}",
                        color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp, maxLines = 2, overflow = TextOverflow.Ellipsis
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    c.text.forEachIndexed { i, ch ->
                        if (i == 3) Box(Modifier.width(7.dp))
                        Box(
                            Modifier.size(46.dp, 58.dp).clip(PrismShapes.Control).background(Color(0x1FFFFFFF)),
                            contentAlignment = Alignment.Center
                        ) {
                            Text("$ch", color = PrismColors.PureWhite, fontFamily = PrismFonts.JetBrainsMono, fontWeight = FontWeight.Bold, fontSize = 28.sp)
                        }
                    }
                }
                GlassPillButton(
                    "Cancelar", MIcons.Rounded.Close, StreamHub::hideCode,
                    hint = ControllerAction.BACK_OR_DISMISS, focusRequester = cancel
                )
            }
        }
    }
}

@Composable
private fun TimeRing(c: PairCode, art: android.graphics.Bitmap?) {
    var left by remember { mutableFloatStateOf(1f) }
    LaunchedEffect(c.text) {
        while (true) {
            left = 1f - (System.currentTimeMillis() - c.bornMs).toFloat() / PairCode.LIFE_MS
            delay(100)
        }
    }
    val image = remember(art) { art?.asImageBitmap() }
    Box(Modifier.size(132.dp), contentAlignment = Alignment.Center) {
        Box(Modifier.size(110.dp).clip(CircleShape).background(Color(0x14FFFFFF)), contentAlignment = Alignment.Center) {
            if (image != null) Image(image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            else Icon(MIcons.Rounded.SportsEsports, null, tint = PrismColors.PureWhite, modifier = Modifier.size(40.dp))
        }
        Canvas(Modifier.fillMaxSize().padding(3.dp)) {
            val w = Stroke(4.dp.toPx(), cap = StrokeCap.Round)
            drawArc(Color(0x26FFFFFF), 0f, 360f, false, style = w)
            drawArc(Color.White, -90f, 360f * left.coerceIn(0f, 1f), false, style = w)
        }
    }
}

private const val LIBRARY_EXIT_MS = 260

/** The hub behind the library menu: blurred hard and a little darker, following the menu in and out. */
@Composable
fun Modifier.libraryBackdrop(): Modifier {
    val library by StreamHub.library.collectAsState()
    val transfer by StreamHub.transfer.collectAsState()
    val open by animateFloatAsState(
        if (library != null && transfer == null) 1f else 0f, spring(stiffness = 220f, visibilityThreshold = 0.002f), label = "backdrop"
    )
    if (open <= 0f) return this
    val bend = remember { RuntimeShader(FROST) }
    var at by remember { mutableStateOf(Offset.Zero) }
    return onGloballyPositioned { at = it.positionOnScreen() }.graphicsLayer {
        val radius = 72.dp.toPx() * open
        val glass = glassAt
        renderEffect = if (radius < 0.5f) null else {
            val blur = RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.CLAMP)
            if (glass == null) blur.asComposeRenderEffect() else {
                bend.setFloatUniform("panel", glass.left - at.x, glass.top - at.y, glass.width, glass.height)
                bend.setFloatUniform("corner", 32.dp.toPx())
                bend.setFloatUniform("dp", density)
                bend.setFloatUniform("amount", open)
                RenderEffect.createChainEffect(RenderEffect.createRuntimeShaderEffect(bend, "content"), blur).asComposeRenderEffect()
            }
        }
    }.drawWithContent {
        drawContent()
        drawRect(Color.Black, alpha = 0.26f * open)
    }
}

/** What shows through the menu's glass: bent near its edge, like thick glass, and slowly uneven inside. */
private const val FROST = """
uniform shader content;
uniform float4 panel;
uniform float corner;
uniform float dp;
uniform float amount;

float hash(float2 p) {
    return fract(sin(dot(p, float2(12.9898, 78.233))) * 43758.5453);
}

float noise(float2 p) {
    float2 cell = floor(p);
    float2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(cell), hash(cell + float2(1.0, 0.0)), f.x), mix(hash(cell + float2(0.0, 1.0)), hash(cell + float2(1.0, 1.0)), f.x), f.y);
}

half4 main(float2 p) {
    float2 half_size = panel.zw * 0.5;
    float2 from = p - panel.xy - half_size;
    float2 q = abs(from) - half_size + corner;
    float edge = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - corner;
    if (edge >= 0.0) return content.eval(p);
    float2 normal = sign(from) * (max(q.x, q.y) > 0.0 ? normalize(max(q, 0.0)) : (q.x > q.y ? float2(1.0, 0.0) : float2(0.0, 1.0)));
    float depth = clamp(-edge / (30.0 * dp), 0.0, 1.0);
    float2 warp = float2(noise(p / (38.0 * dp)), noise(p / (38.0 * dp) + 19.3)) - 0.5;
    float2 seen = p + (-normal * (1.0 - depth) * (1.0 - depth) * 44.0 * dp + warp * 28.0 * dp) * amount;
    half4 c = content.eval(seen);
    half luma = dot(c.rgb, half3(0.299, 0.587, 0.114));
    c.rgb = clamp(mix(half3(luma), c.rgb, 1.35), 0.0, 1.0);
    return c;
}
"""
