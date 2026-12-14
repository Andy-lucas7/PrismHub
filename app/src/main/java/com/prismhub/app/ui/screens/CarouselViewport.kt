package com.prismhub.app.ui.screens

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Brush
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.components.PrismGameCard
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.pressScale
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlin.math.absoluteValue

/**
 * Prism carousel (same physics/vocabulary as the PrismLock Hub):
 * - Center card at scale 1, neighbours at [PrismMotion.Scale.CAROUSEL_SIDE] and 55% alpha.
 * - Swiping changes the selection (pager ⇄ selectedIndex stay in sync both ways).
 * - Vertical gesture on the center card: ↑ Arte (edit artwork) · ↓ Jogar (launch).
 * - Card shows ONLY Background + Logo/Name (never an app icon).
 */
@Composable
fun CarouselViewport(
    items: List<HubEntry>,
    selectedIndex: Int,
    isLandscape: Boolean,
    artworks: Map<String, EntryArtworkBundle>,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    onToggleFavorite: ((HubEntry) -> Unit)? = null,
    reducedMotion: Boolean = false
) {
    if (items.isEmpty()) return

    val safeSelected = selectedIndex.coerceIn(0, items.lastIndex)
    val selectedEntry = items[safeSelected]
    val pagerState = rememberPagerState(initialPage = safeSelected) { items.size }
    val currentSelected by rememberUpdatedState(safeSelected)
    val currentOnSelect by rememberUpdatedState(onSelectIndex)

    // External selection (controller / search reset) -> pager
    LaunchedEffect(safeSelected) {
        if (pagerState.currentPage != safeSelected) {
            if (reducedMotion) pagerState.scrollToPage(safeSelected)
            else pagerState.animateScrollToPage(safeSelected, animationSpec = PrismMotion.CarouselFloatSpring)
        }
    }
    // User swipe -> selection
    LaunchedEffect(pagerState) {
        snapshotFlow { pagerState.settledPage }
            .distinctUntilChanged()
            .collect { page -> if (page != currentSelected) currentOnSelect(page) }
    }

    val cardAspect = if (isLandscape) 16f / 9f else 4f / 5f

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(bottom = if (isLandscape) 10.dp else 18.dp),
        verticalArrangement = Arrangement.spacedBy(if (isLandscape) 10.dp else 16.dp)
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
        ) {
            val sidePeek = if (isLandscape) 64.dp else 40.dp
            val usableH = maxHeight - 8.dp
            val cardW = min(maxWidth - sidePeek * 2, usableH * cardAspect).coerceAtLeast(120.dp)
            val cardH = cardW / cardAspect
            val hPad = ((maxWidth - cardW) / 2).coerceAtLeast(0.dp)
            val dragThresholdPx = with(LocalDensity.current) { cardH.toPx() } * PrismMotion.Gesture.COMMIT_DISTANCE

            CarouselPager(
                items = items,
                pagerState = pagerState,
                hPad = hPad,
                cardW = cardW,
                cardH = cardH,
                dragThresholdPx = dragThresholdPx,
                reducedMotion = reducedMotion,
                artworks = artworks,
                cardBounds = cardBounds,
                onSelectIndex = onSelectIndex,
                onLaunch = onLaunch,
                onEditArtwork = onEditArtwork
            )
        }

        CarouselInfoBar(
            entry = selectedEntry,
            position = safeSelected,
            total = items.size,
            isLandscape = isLandscape,
            onLaunch = onLaunch,
            onEditArtwork = onEditArtwork,
            onToggleFavorite = onToggleFavorite
        )
    }
}

@Composable
private fun CarouselPager(
    items: List<HubEntry>,
    pagerState: androidx.compose.foundation.pager.PagerState,
    hPad: androidx.compose.ui.unit.Dp,
    cardW: androidx.compose.ui.unit.Dp,
    cardH: androidx.compose.ui.unit.Dp,
    dragThresholdPx: Float,
    reducedMotion: Boolean,
    artworks: Map<String, EntryArtworkBundle>,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit
) {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val flingBehavior = PagerDefaults.flingBehavior(
        state = pagerState,
        snapAnimationSpec = if (reducedMotion) PrismMotion.fastTween() else PrismMotion.CarouselFloatSpring
    )
    val releaseSpec = if (reducedMotion) PrismMotion.fastTween<Float>() else PrismMotion.ExpandFloatSpring
    val rubberMaxExtent = dragThresholdPx * 3.5f

    HorizontalPager(
        state = pagerState,
        beyondViewportPageCount = 1,
        flingBehavior = flingBehavior,
        key = { index -> items.getOrNull(index)?.id ?: index },
        contentPadding = PaddingValues(horizontal = hPad),
        pageSpacing = 14.dp,
        modifier = Modifier.fillMaxSize()
    ) { page ->
        val item = items.getOrNull(page) ?: return@HorizontalPager
        val isCenter by remember(page) { derivedStateOf { pagerState.settledPage == page } }
        val dragY = remember(item.id) { Animatable(0f) }
        var armed by remember(item.id) { mutableStateOf(false) }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val offset = ((pagerState.currentPage - page) + pagerState.currentPageOffsetFraction)
                        .absoluteValue
                        .coerceIn(0f, 1f)
                    val s = lerp(1f, PrismMotion.Scale.CAROUSEL_SIDE, offset)
                    scaleX = s
                    scaleY = s
                    alpha = lerp(1f, 0.55f, offset)
                },
            contentAlignment = Alignment.Center
        ) {
            PrismGameCard(
                entry = item,
                artwork = artworks[item.id],
                layoutMode = HubLayoutMode.CAROUSEL,
                isFocused = false,
                cornerDp = PrismShapes.CardRadius,
                modifier = Modifier
                    .size(cardW, cardH)
                    .onGloballyPositioned { coords ->
                        val r = coords.boundsInRoot()
                        if (r.width > 12f && r.height > 12f) cardBounds[item.id] = r
                    }
                    .graphicsLayer {
                        translationY = PrismMotion.rubberBand(dragY.value, rubberMaxExtent)
                    }
                    .pointerInput(item.id, isCenter) {
                        if (!isCenter) return@pointerInput
                        val tracker = VelocityTracker()
                        detectVerticalDragGestures(
                            onDragStart = {
                                armed = false
                                tracker.resetTracking()
                            },
                            onVerticalDrag = { change, amount ->
                                change.consume()
                                tracker.addPosition(change.uptimeMillis, change.position)
                                scope.launch {
                                    val next = (dragY.value + amount)
                                        .coerceIn(-dragThresholdPx * 2.5f, dragThresholdPx * 2.5f)
                                    dragY.snapTo(next)
                                    if (!armed && next.absoluteValue >= dragThresholdPx) {
                                        armed = true
                                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                    } else if (armed && next.absoluteValue < dragThresholdPx * 0.7f) {
                                        armed = false
                                    }
                                }
                            },
                            onDragEnd = {
                                val cur = dragY.value
                                val velY = tracker.calculateVelocity().y
                                val commitUp = cur <= -dragThresholdPx ||
                                    (cur < -dragThresholdPx * 0.35f && velY <= -PrismMotion.Gesture.COMMIT_VELOCITY)
                                val commitDown = cur >= dragThresholdPx ||
                                    (cur > dragThresholdPx * 0.35f && velY >= PrismMotion.Gesture.COMMIT_VELOCITY)
                                scope.launch {
                                    dragY.animateTo(0f, releaseSpec)
                                }
                                when {
                                    commitUp -> onEditArtwork(item)
                                    commitDown -> onLaunch(item)
                                }
                                armed = false
                            },
                            onDragCancel = {
                                armed = false
                                scope.launch { dragY.animateTo(0f, releaseSpec) }
                            }
                        )
                    }
                    .clickable(
                        interactionSource = remember(item.id) { MutableInteractionSource() },
                        indication = null
                    ) {
                        if (isCenter) onLaunch(item) else onSelectIndex(page)
                    }
            ) {
                if (isCenter && dragY.value.absoluteValue > 6f) {
                    val cur = dragY.value
                    val label = when {
                        cur <= -dragThresholdPx * 0.6f -> "Solte para editar arte"
                        cur >= dragThresholdPx * 0.6f -> "Solte para jogar"
                        cur < 0f -> "↑ Arte"
                        else -> "↓ Jogar"
                    }
                    Row(
                        modifier = Modifier
                            .align(Alignment.Center)
                            .clip(PrismShapes.Pill)
                            .background(if (armed) Color(0xCC1E1E24) else Color(0x72000000))
                            .padding(horizontal = 12.dp, vertical = 5.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        if (cur <= -dragThresholdPx * 0.6f) {
                            Icon(MIcons.Rounded.KeyboardArrowUp, null, tint = PrismColors.PureWhite, modifier = Modifier.size(14.dp))
                        } else if (cur >= dragThresholdPx * 0.6f) {
                            Icon(MIcons.Rounded.KeyboardArrowDown, null, tint = PrismColors.PureWhite, modifier = Modifier.size(14.dp))
                        }
                        Text(
                            text = label,
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Inter,
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Medium
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CarouselInfoBar(
    entry: HubEntry,
    position: Int,
    total: Int,
    isLandscape: Boolean,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    onToggleFavorite: ((HubEntry) -> Unit)?
) {
    val needsInstall = !entry.isInstalled && !entry.apkPathOrUri.isNullOrBlank()
    val origin = entryOriginLabel(entry)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = if (isLandscape) 64.dp else 24.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = entry.title,
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Outfit,
                fontWeight = FontWeight.SemiBold,
                fontSize = 17.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = "$origin  ·  ${position + 1}/$total  ·  ↑ arte  ↓ jogar",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 10.sp,
                maxLines = 1
            )
        }

        if (onToggleFavorite != null) {
            GlassIconButton(
                icon = if (entry.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                contentDescription = if (entry.isFavorite) "Remover dos favoritos" else "Favoritar",
                onClick = { onToggleFavorite(entry) }
            )
        }
        GlassIconButton(
            icon = MIcons.Rounded.Brush,
            contentDescription = "Personalizar arte",
            onClick = { onEditArtwork(entry) }
        )
        PrimaryPillButton(
            label = if (needsInstall) "Instalar" else "Jogar",
            icon = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
            onClick = { onLaunch(entry) }
        )
    }
}

fun entryOriginLabel(entry: HubEntry): String = when {
    entry.consolePlatform != null && entry.section != com.prismhub.app.model.HubSection.GAMES ->
        entry.consolePlatform.shortCode
    entry.sourceOrigin == SourceOrigin.OFFICIAL_STORE -> "LOJA"
    entry.sourceOrigin == SourceOrigin.RECOMP_PORT_APK -> "PORT · APK"
    entry.sourceOrigin == SourceOrigin.CONSOLE_GAME -> entry.consolePlatform?.shortCode ?: "CONSOLE"
    else -> entry.section.label.uppercase()
}

@Composable
fun PrimaryPillButton(
    label: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val inter = remember { MutableInteractionSource() }
    Row(
        modifier = modifier
            .pressScale(inter)
            .clip(PrismShapes.Pill)
            .background(PrismColors.PureWhite)
            .clickable(interactionSource = inter, indication = null, onClick = onClick)
            .padding(start = 16.dp, end = 20.dp, top = 11.dp, bottom = 11.dp)
            .widthIn(min = 72.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally)
    ) {
        Icon(icon, contentDescription = null, tint = PrismColors.PureBlack, modifier = Modifier.size(18.dp))
        Text(
            text = label,
            color = PrismColors.PureBlack,
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.SemiBold,
            fontSize = 14.sp,
            maxLines = 1
        )
    }
}

@Composable
fun GlassIconButton(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: androidx.compose.ui.unit.Dp = 42.dp
) {
    val inter = remember { MutableInteractionSource() }
    Box(
        modifier = modifier
            .size(size)
            .pressScale(inter)
            .clip(PrismShapes.Pill)
            .background(PrismColors.GlassFill)
            .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill)
            .clickable(interactionSource = inter, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Icon(icon, contentDescription = contentDescription, tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
    }
}
