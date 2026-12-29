package com.prismhub.app.stream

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
import kotlinx.coroutines.launch
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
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
import com.prismhub.app.ui.theme.prismBackdropBlur
import com.prismhub.app.ui.theme.LocalPrismBackdrop
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.nativeCanvas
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
import androidx.compose.ui.draw.drawBehind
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
import kotlin.math.PI
import kotlin.math.cos
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import androidx.compose.material.icons.Icons as MIcons

/**
 * The game running on a PC of this network, small, in the header beside the left-hand items. The card is the PC's
 * "Voltar ao jogo": frosted glass, pulsing bloom and entrance from the right.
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
    // The code's window already shows the same game
    if (code != null) return
    // Side by side where there is room, as in the landscape header; wrapped where there is not
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val s = session
        if (s != null) {
            GameCard(
                title = "Voltar à transmissão",
                subtitle = listOf(s.title, s.pcName).filter { it.isNotEmpty() }.joinToString(" · "),
                art = pcs.find { it.pc == s.pcId }?.art,
                onPlay = {
                    ctx.startActivity(
                        android.content.Intent(ctx, StreamActivity::class.java).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
                    )
                },
                onClose = { if (s.canCloseGame) ending = s else s.end() }
            )
        } else {
            pcs.filter { "${it.pc}/${it.title}" !in hidden }.take(1).forEach { g ->
                key(g.pc, g.title) {
                    GameCard(
                        title = g.title.ifEmpty { "Jogo no PC" },
                        subtitle = if (g.playing) "Jogando no ${g.name}" else "${g.name} quer transmitir",
                        art = g.art,
                        onPlay = { StreamHub.play(g) },
                        onClose = { hidden.add("${g.pc}/${g.title}") }
                    )
                }
            }
            // No way to dismiss it: it is there whenever a paired PC has PrismHub open.
            hosts.firstOrNull()?.let { h ->
                key(h.pc) {
                    GameCard(
                        title = "Jogar no PC",
                        subtitle = "Biblioteca do ${h.name}",
                        art = null,
                        cat = true,
                        onPlay = { StreamHub.openLibrary(h) },
                        onClose = null,
                        keyHint = pcs.isEmpty()
                    )
                }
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
        StreamHub.pcs.value.firstOrNull()?.let(StreamHub::play)
            ?: StreamHub.hosts.value.firstOrNull()?.let(StreamHub::openLibrary)
    }
}

@Composable
private fun GameCard(
    title: String, subtitle: String, art: android.graphics.Bitmap?, onPlay: () -> Unit, onClose: (() -> Unit)?,
    /** Only the card the controller button opens shows its key. */
    keyHint: Boolean = true,
    /** No game behind the card: PrismHub's cat instead of a cover. */
    cat: Boolean = false
) {
    val ctx = LocalContext.current
    val still = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }
    // Like the island of a phone: a dot appears, stretches into the player with a little overshoot,
    // the content surfaces and a light runs across it.
    val drop = remember { Animatable(if (still) 1f else 0f) }
    val open = remember { Animatable(if (still) 1f else 0f) }
    val sweep = remember { Animatable(1f) }
    LaunchedEffect(Unit) {
        if (still) return@LaunchedEffect
        drop.animateTo(1f, spring(dampingRatio = 0.6f, stiffness = 420f))
        launch {
            delay(260)
            sweep.snapTo(0f)
            sweep.animateTo(1f, tween(900, easing = CubicBezierEasing(0.4f, 0f, 0.2f, 1f)))
        }
        open.animateTo(1f, spring(dampingRatio = 0.68f, stiffness = 260f))
    }
    val turn = if (still) null else rememberInfiniteTransition(label = "StreamCard")
        .animateFloat(0f, 1f, infiniteRepeatable(tween(1800, easing = LinearEasing), RepeatMode.Restart), label = "pulse")
    val image = remember(art) { art?.asImageBitmap() }
    val glow = remember { android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG) }
    val glowRadius = remember { FloatArray(1) }
    val shape = RoundedCornerShape(16.dp)
    val backdrop = LocalPrismBackdrop.current

    Box(
        Modifier
            .size(284.dp, 52.dp)
            // Soft bloom around the shape, brighter while it opens. A layer of its own: the pulse
            // redraws only the card, not the hub around it
            .graphicsLayer()
            .drawBehind {
                val pulse = turn?.let { 0.5f - 0.5f * cos(it.value * 2 * PI.toFloat()) } ?: 0.5f
                val burst = 0.45f * (1f - sweep.value)
                glow.color = Color.White.copy(alpha = ((0.10f + 0.22f * pulse + burst) * drop.value).coerceIn(0f, 1f)).toArgb()
                val radius = (10.dp + 8.dp * (1f - sweep.value)).toPx()
                if (radius != glowRadius[0]) {
                    glowRadius[0] = radius
                    glow.maskFilter = android.graphics.BlurMaskFilter(radius, android.graphics.BlurMaskFilter.Blur.OUTER)
                }
                val box = island(size, drop.value, open.value)
                drawContext.canvas.nativeCanvas.drawRoundRect(box.left, box.top, box.right, box.bottom, box.height / 2, box.height / 2, glow)
            }
            .graphicsLayer {
                compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.ModulateAlpha
                clip = open.value < 1f
                this.shape = IslandShape(drop.value, open.value)
            }
            .clip(shape)
            .drawWithContent {
                drawContent()
                val t = sweep.value
                if (t < 1f) {
                    val x = -size.width * 0.4f + size.width * 1.8f * t
                    drawRect(
                        Brush.linearGradient(
                            listOf(Color.Transparent, Color.White.copy(alpha = 0.45f * (1f - t * t)), Color.Transparent),
                            start = Offset(x - 60.dp.toPx(), 0f), end = Offset(x + 60.dp.toPx(), size.height)
                        )
                    )
                }
                // Born dark, turning into glass as it opens
                val dark = (1f - open.value).coerceIn(0f, 1f)
                if (dark > 0f) drawRect(Color.Black.copy(alpha = dark))
            }
    ) {
        // Frosted glass: real blur of the hub behind, nearly clear white veil, a light from above
        Box(
            Modifier
                .matchParentSize()
                .prismBackdropBlur(backdrop, 22.dp)
                .background(if (backdrop == null) Color(0xE63A3C44) else Color(0x4DFFFFFF))
                .background(Brush.linearGradient(listOf(Color(0x2EFFFFFF), Color(0x0AFFFFFF))))
        )
        Row(
            Modifier
                .clickable(remember { MutableInteractionSource() }, indication = null, onClick = onPlay)
                .size(284.dp, 52.dp)
                .graphicsLayer { alpha = ((open.value - 0.45f) / 0.55f).coerceIn(0f, 1f) }
                .padding(start = 8.dp, end = 10.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(Modifier.size(36.dp).clip(RoundedCornerShape(10.dp)).background(Color(0x1AFFFFFF)), contentAlignment = Alignment.Center) {
                if (image != null) {
                    Image(image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                } else if (cat) {
                    Image(painterResource(R.drawable.ic_prism_cat_logo), null, Modifier.size(30.dp), colorFilter = ColorFilter.tint(Color.White))
                } else {
                    Icon(MIcons.Rounded.SportsEsports, null, tint = PrismColors.PureWhite, modifier = Modifier.size(19.dp))
                }
            }
            Column(Modifier.weight(1f).padding(start = 8.dp, end = 6.dp)) {
                Text(
                    title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold,
                    fontSize = 12.sp, lineHeight = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis
                )
                Text(
                    subtitle, color = Color(0xEBFFFFFF), fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium,
                    fontSize = 10.sp, lineHeight = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis
                )
            }
            // Each button with its controller key centred under it
            // Buttons sit on the card's centre line, level with the art; the key hint is a corner badge
            Box {
                CardButton(MIcons.Rounded.PlayArrow, "Jogar aqui", solid = true, onClick = onPlay)
                if (keyHint) KeyHint(ControllerAction.OPEN_STREAM, Modifier.align(Alignment.BottomEnd).offset(7.dp, 7.dp))
            }
            if (onClose != null) {
                Box(Modifier.width(10.dp))
                CardButton(MIcons.Rounded.Close, "Fechar", solid = false, onClick = onClose)
            }
        }
    }
}

/** The island on its way: a dot in the middle ([drop]) that stretches to the whole card ([open]). */
private fun androidx.compose.ui.unit.Density.island(size: Size, drop: Float, open: Float): Rect {
    val dot = 26.dp.toPx()
    val w = dot * drop + (size.width - dot) * open
    val h = dot * drop + (size.height - dot) * open
    val x = (size.width - w) / 2
    val y = (size.height - h) / 2
    return Rect(x, y, x + w, y + h)
}

private class IslandShape(private val drop: Float, private val open: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val r = with(density) { island(size, drop, open) }
        val round = with(density) { 16.dp.toPx() }
        // A capsule while small, the card's corners once open
        val corner = (r.height / 2) + (round - r.height / 2) * open.coerceIn(0f, 1f)
        return Outline.Rounded(RoundRect(r, CornerRadius(corner.coerceAtLeast(0f))))
    }
}

/** Filled round button without outline: solid white for the main action, white when focused. */
@Composable
private fun CardButton(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, solid: Boolean, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val pressed by source.collectIsPressedAsState()
    val white = solid || focused || pressed
    val scale by animateFloatAsState(if (pressed) 0.94f else if (focused) 1.14f else 1f, label = "CardButton")
    Box(
        Modifier
            .size(28.dp)
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .clip(CircleShape)
            .background(if (white) Color.White else Color(0x47FFFFFF))
            .clickable(source, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Icon(icon, label, tint = if (white) PrismColors.PureBlack else PrismColors.PureWhite, modifier = Modifier.size(if (solid) 18.dp else 15.dp))
    }
}

/** "Jogar no PC": the paired PC's library. Picking a game opens it there and streams it here, without a code. */
@Composable
fun PcLibraryDialog(controllerActive: Boolean) {
    val library by StreamHub.library.collectAsState()
    DialogPresence(library) { PcLibraryPanel(it, controllerActive) }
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
                .clip(RoundedCornerShape(32.dp))
                .background(Brush.verticalGradient(listOf(Color(0xFC181820), Color(0xFE060608))))
                .border(1.dp, Color(0x1FFFFFFF), RoundedCornerShape(32.dp))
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
                    items(games, key = { it.id }) { g ->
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
                        Column(
                            Modifier
                                .graphicsLayer { scaleX = scale; scaleY = scale }
                                .clickable(source, indication = null) { StreamHub.playFromLibrary(g.id) },
                            verticalArrangement = Arrangement.spacedBy(7.dp)
                        ) {
                            Box(
                                Modifier
                                    .fillMaxWidth()
                                    .aspectRatio(2f / 3f)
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
