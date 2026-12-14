package com.prismhub.app.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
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
import androidx.compose.material.icons.rounded.Brush
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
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
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.components.GlassIconButton
import com.prismhub.app.ui.components.PrimaryPillButton
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.components.gamePrimaryColor
import com.prismhub.app.ui.components.labelAccent
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

private val PaperShape = RoundedCornerShape(10.dp)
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
    artworks: Map<String, EntryArtworkBundle>,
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

    val flutter = if (reducedMotion) null else rememberInfiniteTransition(label = "OrbitFlutter")
    val time by (flutter?.animateFloat(
        initialValue = 0f,
        targetValue = (2 * Math.PI).toFloat(),
        animationSpec = infiniteRepeatable(tween(9000, easing = LinearEasing)),
        label = "OrbitTime"
    ) ?: remember { mutableStateOf(0f) })

    Column(modifier = Modifier.fillMaxSize()) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .pointerInput(items.size) {
                    val stepPx = size.width * 0.16f
                    detectHorizontalDragGestures(
                        onDragStart = { dragging = true },
                        onDragEnd = {
                            dragging = false
                            val target = pos.value.roundToInt().coerceIn(0, lastIndex)
                            scope.launch { pos.animateTo(target.toFloat(), spring(dampingRatio = 0.8f, stiffness = Spring.StiffnessLow)) }
                            currentOnSelect(target)
                        },
                        onDragCancel = { dragging = false },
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
            val cardH = (maxHeight * if (isLandscape) 0.5f else 0.3f).coerceAtLeast(90.dp)
            val cardW = cardH * 1.32f
            val radiusPx = with(density) { (maxWidth * if (isLandscape) 0.26f else 0.34f).toPx() }
            val risePx = with(density) { (cardH * 0.2f).toPx() }

            // Light flare at the centre of the spiral (reference)
            Box(
                modifier = Modifier
                    .align(Alignment.Center)
                    .size(cardH * 1.6f)
                    .background(Brush.radialGradient(listOf(Color(0x40FFFFFF), Color.Transparent)))
            )

            val p = pos.value
            val first = (p.roundToInt() - VISIBLE_RANGE).coerceAtLeast(0)
            val last = (p.roundToInt() + VISIBLE_RANGE).coerceAtMost(items.lastIndex)
            for (i in first..last) {
                val item = items[i]
                val d = i - p
                val theta = d * STEP_RAD
                val depth = cos(theta) // 1 = front, -1 = back
                // Spiral: radius tightens and the queue rises as cards go round
                val r = radiusPx * (1f - (abs(d) * 0.06f).coerceAtMost(0.5f))
                val x = r * sin(theta)
                val y = -d * risePx * 0.55f - (1f - depth) * risePx * 0.6f
                val near = ((depth + 1f) / 2f)
                val scale = (0.42f + 0.58f * near) * (1f - (abs(d) * 0.025f))
                val isFront = i == safeIndex && abs(d) < 0.5f
                val phase = time + i * 0.9f

                PaperCard(
                    entry = item,
                    art = artworks[item.id],
                    modifier = Modifier
                        .align(Alignment.Center)
                        .zIndex(depth * 100f - abs(d))
                        .size(cardW, cardH)
                        .graphicsLayer {
                            translationX = x
                            translationY = y
                            scaleX = scale
                            scaleY = scale
                            rotationY = -Math.toDegrees(theta.toDouble()).toFloat() * 0.55f
                            rotationZ = sin(phase) * 2.2f
                            rotationX = cos(phase * 0.8f) * 5f
                            cameraDistance = 14f * density.density
                            alpha = (0.25f + 0.75f * near).coerceIn(0f, 1f)
                        }
                        .then(
                            if (isFront) Modifier.onGloballyPositioned { c ->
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

        // Caption + actions (reference: big title bottom-left, counter, controls)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = if (isLandscape) 8.dp else 20.dp, end = if (isLandscape) 8.dp else 16.dp, bottom = 10.dp),
            verticalAlignment = Alignment.Bottom
        ) {
            AnimatedContent(
                targetState = selected,
                contentKey = { it.id },
                transitionSpec = { fadeIn(PrismMotion.baseTween()) togetherWith fadeOut(PrismMotion.fastTween()) },
                label = "OrbitCaption",
                modifier = Modifier.weight(1f)
            ) { e ->
                Column {
                    Text(
                        text = "%02d / %02d".format(items.indexOf(e) + 1, items.size),
                        color = PrismColors.MutedZinc,
                        fontFamily = PrismFonts.JetBrainsMono,
                        fontSize = 10.sp
                    )
                    Text(
                        e.title,
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontWeight = FontWeight.Bold,
                        fontSize = if (isLandscape) 30.sp else 26.sp,
                        letterSpacing = (-0.6).sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        entryOriginLabel(e),
                        color = labelAccent(gamePrimaryColor(e, artworks[e.id])),
                        fontFamily = PrismFonts.Inter,
                        fontWeight = FontWeight.Medium,
                        fontSize = 12.sp
                    )
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                GlassIconButton(
                    if (selected.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                    "Favoritar", onClick = { onToggleFavorite(selected) },
                    size = 40.dp, hint = ControllerAction.TOGGLE_FAVORITE, active = selected.isFavorite
                )
                GlassIconButton(MIcons.Rounded.Brush, "Arte", onClick = { onEditArtwork(selected) }, size = 40.dp, hint = ControllerAction.EDIT_STEAM_ARTWORK)
                val needsInstall = !selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()
                PrimaryPillButton(
                    label = if (needsInstall) "Instalar" else "Jogar",
                    icon = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
                    onClick = { onLaunch(selected) },
                    hint = ControllerAction.PRIMARY_LAUNCH
                )
            }
        }
    }
}

/** A printed card: the game's art on paper with a caption strip, like a photo print. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun PaperCard(
    entry: HubEntry,
    art: EntryArtworkBundle?,
    modifier: Modifier,
    onClick: () -> Unit,
    onLongClick: () -> Unit
) {
    val accent = gamePrimaryColor(entry, art)
    Column(
        modifier = modifier
            .shadow(14.dp, PaperShape, spotColor = accent)
            .clip(PaperShape)
            .background(Color(0xFFF3F1EC))
            .combinedClickable(
                interactionSource = remember(entry.id) { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
                onLongClick = onLongClick
            )
            .padding(5.dp)
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .clip(RoundedCornerShape(6.dp))
                .background(accent)
        ) {
            when {
                art?.hasRealHeroArt == true && art.heroBitmap != null -> Image(
                    bitmap = art.heroBitmap,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )
                entry.consolePlatform != null -> ProceduralConsoleBackdrop(platform = entry.consolePlatform)
                art?.iconBitmap != null -> Image(
                    bitmap = art.iconBitmap,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )
            }
            art?.logoBitmap?.let { logo ->
                Image(
                    bitmap = logo,
                    contentDescription = null,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .padding(8.dp)
                        .fillMaxWidth(0.55f)
                        .height(34.dp)
                )
            }
        }
        Text(
            entry.title,
            color = Color(0xFF16161A),
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.SemiBold,
            fontSize = 11.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 3.dp, top = 4.dp, bottom = 1.dp)
        )
    }
}
