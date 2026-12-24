package com.prismhub.app.stream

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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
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
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.prismPopupPanel
import kotlin.math.PI
import kotlin.math.cos
import kotlinx.coroutines.delay
import androidx.compose.material.icons.Icons as MIcons

/**
 * The game running on a PC of this network, small, in the header beside the left-hand items. The card is the PC's
 * "Voltar ao jogo": frosted glass, pulsing bloom and entrance from the right.
 */
@Composable
fun StreamCards(modifier: Modifier = Modifier) {
    val pcs by StreamHub.pcs.collectAsState()
    val session by StreamHub.session.collectAsState()
    val code by StreamHub.code.collectAsState()
    val hidden = remember { mutableStateListOf<String>() }
    val ctx = LocalContext.current
    // The code's window already shows the same game
    if (code != null) return
    Column(modifier) {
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
                onClose = { s.end() }
            )
        } else {
            pcs.filter { "${it.pc}/${it.title}" !in hidden }.take(1).forEach { g ->
                key(g.pc, g.title) {
                    GameCard(
                        title = g.title.ifEmpty { "Jogo no PC" },
                        subtitle = if (g.playing) "Jogando no ${g.name}" else "${g.name} quer transmitir",
                        art = g.art,
                        onPlay = StreamHub::showCode,
                        onClose = { hidden.add("${g.pc}/${g.title}") }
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
    } else if (StreamHub.pcs.value.isNotEmpty()) {
        StreamHub.showCode()
    }
}

@Composable
private fun GameCard(title: String, subtitle: String, art: android.graphics.Bitmap?, onPlay: () -> Unit, onClose: () -> Unit) {
    val ctx = LocalContext.current
    val still = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }
    val enter = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(Unit) { enter.animateTo(1f, tween(280, easing = CubicBezierEasing(0.33f, 1f, 0.68f, 1f))) }
    val turn = if (still) null else rememberInfiniteTransition(label = "StreamCard")
        .animateFloat(0f, 1f, infiniteRepeatable(tween(1800, easing = LinearEasing), RepeatMode.Restart), label = "pulse")
    val image = remember(art) { art?.asImageBitmap() }
    val shape = RoundedCornerShape(16.dp)
    val backdrop = LocalPrismBackdrop.current

    Box(
        Modifier
            .graphicsLayer {
                alpha = enter.value
                // The bloom draws outside the card: an offscreen layer would cut it in a square
                compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.ModulateAlpha
                translationX = (1f - enter.value) * 42.dp.toPx()
            }
            // Soft bloom breathing around the card, no outline
            .drawBehind {
                val pulse = turn?.let { 0.5f - 0.5f * cos(it.value * 2 * PI.toFloat()) } ?: 0.5f
                val glow = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
                    color = Color.White.copy(alpha = 0.10f + 0.22f * pulse).toArgb()
                    maskFilter = android.graphics.BlurMaskFilter(10.dp.toPx(), android.graphics.BlurMaskFilter.Blur.OUTER)
                }
                val r = 16.dp.toPx()
                drawContext.canvas.nativeCanvas.drawRoundRect(0f, 0f, size.width, size.height, r, r, glow)
            }
            .clip(shape)
    ) {
        // Frosted glass: real blur of the hub behind, nearly clear white veil, a light from above
        Box(
            Modifier
                .matchParentSize()
                .prismBackdropBlur(backdrop, 22.dp)
                .background(if (backdrop == null) Color(0xE63A3C44) else Color(0x14FFFFFF))
                .background(Brush.linearGradient(listOf(Color(0x1AFFFFFF), Color.Transparent)))
        )
        Row(
            Modifier
                .clickable(remember { MutableInteractionSource() }, indication = null, onClick = onPlay)
                .size(284.dp, 52.dp)
                .padding(start = 8.dp, end = 10.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(Modifier.size(36.dp).clip(RoundedCornerShape(10.dp)).background(Color(0x1AFFFFFF)), contentAlignment = Alignment.Center) {
                if (image != null) {
                    Image(image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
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
                    subtitle, color = Color(0xBFFFFFFF), fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium,
                    fontSize = 10.sp, lineHeight = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis
                )
            }
            // Each button with its controller key centred under it
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(1.dp)) {
                CardButton(MIcons.Rounded.PlayArrow, "Jogar aqui", solid = true, onClick = onPlay)
                KeyHint(ControllerAction.OPEN_STREAM)
            }
            Box(Modifier.width(8.dp))
            // Same column shape as play, so the two circles stay level
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(1.dp)) {
                CardButton(MIcons.Rounded.Close, "Fechar", solid = false, onClick = onClose)
                KeyHint(ControllerAction.OPEN_STREAM, Modifier.alpha(0f))
            }
        }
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
            .background(if (white) Color.White else Color(0x33FFFFFF))
            .clickable(source, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Icon(icon, label, tint = if (white) PrismColors.PureBlack else PrismColors.PureWhite, modifier = Modifier.size(if (solid) 18.dp else 15.dp))
    }
}

/** The code to type on the PC: six places, the time left around the cover, and what to do. */
@Composable
fun PairCodeDialog(controllerActive: Boolean) {
    val code by StreamHub.code.collectAsState()
    val pcs by StreamHub.pcs.collectAsState()
    val c = code ?: return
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
