package com.prismhub.app.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.prismhub.app.data.ArtworkTable
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.components.GlassIconButton
import com.prismhub.app.ui.components.PrimaryPillButton
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.components.RequestArtwork
import com.prismhub.app.ui.components.gamePrimaryColor
import com.prismhub.app.ui.components.labelAccent
import com.prismhub.app.ui.components.lateArtFade
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

private const val STEP_RAD = 0.62f
private const val VISIBLE_RANGE = 6

/**
 * "Órbita": the library is a queue of paper cards on a turning spiral. Dragging (or the
 * arrows) turns the spiral; the card in front is the selected game.
 */
@Composable
fun OrbitViewport(
    items: List<HubEntry>,
    selectedIndex: Int,
    isLandscape: Boolean,
    artworks: ArtworkTable,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    onToggleFavorite: (HubEntry) -> Unit,
    reducedMotion: Boolean = false
) {
    if (items.isEmpty()) return
    val safeIndex = selectedIndex.coerceIn(0, items.lastIndex)
    val selected = items[safeIndex]
    val scope = rememberCoroutineScope()
    val pos = remember { Animatable(safeIndex.toFloat()) }
    var dragging by remember { mutableStateOf(false) }
    val currentOnSelect by rememberUpdatedState(onSelectIndex)
    val lastIndex by rememberUpdatedState(items.lastIndex)

    LaunchedEffect(safeIndex) {
        if (!dragging) {
            if (reducedMotion) pos.snapTo(safeIndex.toFloat())
            else pos.animateTo(safeIndex.toFloat(), spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessLow))
        }
    }

    // The cards only sway while the spiral turns: idle, nothing animates (no per-frame work)
    val swayAmount = if (reducedMotion) 0f else 1f
    // Draw order changes only every half step, so composition doesn't run every frame
    val halfStep by remember { derivedStateOf { (pos.value * 2f).roundToInt() } }

    Column(modifier = Modifier.fillMaxSize()) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .pointerInput(items.size) {
                    val stepPx = size.width * 0.16f
                    val settle = {
                        dragging = false
                        val target = pos.value.roundToInt().coerceIn(0, lastIndex)
                        scope.launch { pos.animateTo(target.toFloat(), spring(dampingRatio = 0.8f, stiffness = Spring.StiffnessLow)) }
                        currentOnSelect(target)
                    }
                    detectHorizontalDragGestures(
                        onDragStart = { dragging = true },
                        onDragEnd = settle,
                        // A cancelled drag also lands on a card, never between two
                        onDragCancel = settle,
                        onHorizontalDrag = { change, dx ->
                            change.consume()
                            scope.launch {
                                pos.snapTo((pos.value - dx / stepPx).coerceIn(-0.4f, lastIndex + 0.4f))
                            }
                        }
                    )
                }
        ) {
            val density = LocalDensity.current
            // Front card takes most of the height; the spiral fans out around it
            val cardH = (maxHeight * if (isLandscape) 0.74f else 0.42f).coerceAtLeast(110.dp)
            val cardW = (cardH * 1.32f).coerceAtMost(maxWidth * 0.8f)
            val radiusPx = with(density) { (maxWidth * if (isLandscape) 0.3f else 0.36f).toPx() }
            val risePx = with(density) { (cardH * 0.2f).toPx() }

            // Light flare at the centre of the spiral (reference)
            Box(
                modifier = Modifier
                    .align(Alignment.Center)
                    .size(cardH * 1.6f)
                    .background(Brush.radialGradient(listOf(Color(0x40FFFFFF), Color.Transparent)))
            )

            val center = halfStep / 2
            val first = (center - VISIBLE_RANGE).coerceAtLeast(0)
            val last = (center + VISIBLE_RANGE + 1).coerceAtMost(items.lastIndex)
            val camera = 14f * density.density
            for (i in first..last) {
                val item = items[i]
                key(item.id) {
                    OrbitCard(
                        entry = item,
                        art = artworks[item.id],
                        modifier = Modifier
                            .align(Alignment.Center)
                            .zIndex(100f - abs(i - halfStep / 2f))
                            .size(cardW, cardH)
                            .graphicsLayer {
                                // Read in the draw phase: the spiral turns without recomposing
                                val d = i - pos.value
                                val theta = d * STEP_RAD
                                val depth = cos(theta) // 1 = front, -1 = back
                                // Spiral: radius tightens and the queue rises as cards go round
                                val r = radiusPx * (1f - (abs(d) * 0.06f).coerceAtMost(0.5f))
                                val near = (depth + 1f) / 2f
                                val scale = (0.42f + 0.58f * near) * (1f - (abs(d) * 0.025f))
                                val sway = d * 1.4f + i * 0.9f
                                translationX = r * sin(theta)
                                translationY = risePx * 0.6f - d * risePx * 0.45f - (1f - depth) * risePx * 0.9f
                                scaleX = scale
                                scaleY = scale
                                rotationY = -Math.toDegrees(theta.toDouble()).toFloat() * 0.55f
                                rotationZ = sin(sway) * 2.2f * swayAmount * abs(d).coerceAtMost(1f)
                                rotationX = cos(sway * 0.8f) * 5f * swayAmount * abs(d).coerceAtMost(1f)
                                cameraDistance = camera
                                alpha = (0.25f + 0.75f * near).coerceIn(0f, 1f)
                            }
                            .then(
                                if (i == safeIndex) Modifier.onGloballyPositioned { c ->
                                    val b = c.boundsInRoot()
                                    if (b.width > 12f && b.height > 12f) cardBounds[item.id] = b
                                } else Modifier
                            ),
                        onClick = { if (i == safeIndex) onLaunch(item) else onSelectIndex(i) },
                        onLongClick = {
                            onSelectIndex(i)
                            onEditArtwork(item)
                        }
                    )
                }
            }
        }

        LayoutActionBar(
            entry = selected,
            artworks = artworks,
            onLaunch = onLaunch,
            onEditArtwork = onEditArtwork,
            onToggleFavorite = onToggleFavorite,
            position = "${safeIndex + 1}/${items.size}",
            modifier = Modifier.padding(horizontal = if (isLandscape) 8.dp else 16.dp).padding(bottom = 6.dp)
        )
    }
}

private val CardShape = RoundedCornerShape(14.dp)
private val InnerShape = RoundedCornerShape(12.5.dp)
private val FrameWidth = 1.75.dp

/**
 * An Órbita card: the art inside a thin frosted rim whose material is the card's own art,
 * blurred (no screen capture), and a progressive blur at the bottom, strongest at the
 * bottom-left, carrying the game's logo.
 *
 * The whole card is one offscreen layer: while the spiral turns only its transform changes,
 * so the blurs are rendered once and reused instead of every frame.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun OrbitCard(
    entry: HubEntry,
    art: EntryArtworkBundle?,
    modifier: Modifier,
    onClick: () -> Unit,
    onLongClick: () -> Unit
) {
    RequestArtwork(entry, loaded = art != null)
    val accent = gamePrimaryColor(entry, art)
    val density = LocalDensity.current
    val fadeBlur = remember(density) {
        val px = with(density) { 10.dp.toPx() }
        BlurEffect(px, px, TileMode.Clamp)
    }
    val hero = art?.heroBitmap?.takeIf { art.hasRealHeroArt }
    val artFade = lateArtFade(hero != null)
    Box(
        modifier = modifier
            .shadow(14.dp, CardShape, spotColor = accent)
            .graphicsLayer {
                compositingStrategy = CompositingStrategy.Offscreen
                shape = CardShape
                clip = true
            }
            .background(accent)
            .combinedClickable(
                interactionSource = remember(entry.id) { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
                onLongClick = onLongClick
            )
    ) {
        // Rim material: the art, pre-blurred at low resolution, under a whitish frost
        art?.ambientBitmap?.let { amb ->
            Image(amb, null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
        Box(Modifier.fillMaxSize().background(Color.White.copy(alpha = 0.22f)))

        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(FrameWidth)
                .clip(InnerShape)
                .background(accent)
        ) {
            when {
                hero != null -> Image(
                    bitmap = hero,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize().then(artFade)
                )
                entry.consolePlatform != null -> ProceduralConsoleBackdrop(platform = entry.consolePlatform)
                art?.iconBitmap != null -> Image(
                    bitmap = art.iconBitmap,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )
            }

            // Progressive blur, step 1: a real blur of the art fading in from mid-height
            if (hero != null) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                        .drawWithCache {
                            val mask = Brush.verticalGradient(
                                0.42f to Color.Transparent, 0.78f to Color.Black
                            )
                            onDrawWithContent {
                                drawContent()
                                drawRect(mask, blendMode = BlendMode.DstIn)
                            }
                        }
                ) {
                    Image(
                        bitmap = hero,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize().graphicsLayer { renderEffect = fadeBlur }
                    )
                }
            }
            // Step 2: the heavily blurred art at the very bottom, strongest on the left
            art?.ambientBitmap?.let { amb ->
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                        .drawWithCache {
                            val v = Brush.verticalGradient(0.62f to Color.Transparent, 1f to Color.Black)
                            val h = Brush.horizontalGradient(0f to Color.Black, 1f to Color.Black.copy(alpha = 0.35f))
                            onDrawWithContent {
                                drawContent()
                                drawRect(v, blendMode = BlendMode.DstIn)
                                drawRect(h, blendMode = BlendMode.DstIn)
                            }
                        }
                ) {
                    Image(amb, null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                }
            }
            // A soft shade under the logo, bottom-left, so it always reads
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .drawWithCache {
                        val shade = Brush.radialGradient(
                            listOf(Color.Black.copy(alpha = 0.38f), Color.Transparent),
                            center = Offset(0f, size.height),
                            radius = size.maxDimension * 0.7f
                        )
                        onDrawBehind { drawRect(shade) }
                    }
            )

            val logo = art?.logoBitmap
            if (logo != null) {
                Image(
                    bitmap = logo,
                    contentDescription = null,
                    contentScale = ContentScale.Fit,
                    alignment = Alignment.BottomStart,
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .padding(start = 10.dp, bottom = 9.dp)
                        .fillMaxWidth(0.52f)
                        .height(36.dp)
                )
            } else {
                Text(
                    entry.title,
                    color = Color.White,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .fillMaxWidth(0.7f)
                        .padding(start = 10.dp, bottom = 9.dp)
                )
            }
        }
    }
}
