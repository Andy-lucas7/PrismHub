package com.prismhub.app.ui.screens

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Brush
import androidx.compose.material.icons.rounded.ChevronLeft
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.ui.components.PrismGameCard
import com.prismhub.app.ui.theme.BlurRevealText
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.pressScale
import kotlinx.coroutines.launch
import kotlin.math.absoluteValue

@Composable
fun CarouselViewport(
    items: List<HubEntry>,
    selectedIndex: Int,
    isLandscape: Boolean,
    artworks: Map<String, EntryArtworkBundle>,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit
) {
    if (items.isEmpty()) return

    val ctx = LocalContext.current
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val reducedMotion = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }

    val safeSelected = selectedIndex.coerceIn(0, items.lastIndex)
    val pagerState = rememberPagerState(
        initialPage = safeSelected,
        pageCount = { items.size.coerceAtLeast(1) }
    )

    LaunchedEffect(safeSelected) {
        if (pagerState.currentPage != safeSelected && !pagerState.isScrollInProgress) {
            if (reducedMotion) pagerState.scrollToPage(safeSelected)
            else pagerState.animateScrollToPage(safeSelected)
        }
    }

    LaunchedEffect(pagerState.settledPage, items.size) {
        val settled = pagerState.settledPage.coerceIn(0, items.lastIndex)
        if (settled != safeSelected) {
            onSelectIndex(settled)
        }
    }

    val dragThresholdPx = with(density) { 80.dp.toPx() }
    val rubberMaxExtent = dragThresholdPx * 3.2f
    val flingBehavior = PagerDefaults.flingBehavior(
        state = pagerState,
        snapAnimationSpec = if (reducedMotion) PrismMotion.fastTween() else PrismMotion.CarouselFloatSpring
    )
    val releaseSpec = if (reducedMotion) PrismMotion.fastTween<Float>() else PrismMotion.ExpandFloatSpring

    val currentEntry = items.getOrNull(pagerState.settledPage.coerceIn(0, items.lastIndex)) ?: items[safeSelected]

    Column(
        modifier = Modifier.fillMaxSize(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.SpaceBetween
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
            contentAlignment = Alignment.Center
        ) {
            HorizontalPager(
                state = pagerState,
                beyondViewportPageCount = 1,
                flingBehavior = flingBehavior,
                key = { idx -> items.getOrNull(idx)?.id ?: idx },
                contentPadding = PaddingValues(horizontal = if (isLandscape) 140.dp else 44.dp),
                pageSpacing = 14.dp,
                modifier = Modifier.fillMaxSize()
            ) { page ->
                val item = items.getOrNull(page) ?: return@HorizontalPager
                val isCenter = pagerState.settledPage == page
                val dragY = remember(item.id) { Animatable(0f) }
                var triggeredHaptic by remember(item.id) { mutableStateOf(false) }

                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            val pageOffset = ((pagerState.currentPage - page) + pagerState.currentPageOffsetFraction)
                                .coerceIn(-1.2f, 1.2f)
                            val absOffset = pageOffset.absoluteValue.coerceIn(0f, 1f)
                            val scale = lerp(1.0f, PrismMotion.Scale.CAROUSEL_SIDE, absOffset)
                            scaleX = scale
                            scaleY = scale
                            alpha = lerp(1.0f, 0.54f, absOffset)
                            if (!reducedMotion) {
                                rotationY = -pageOffset * 9f
                                cameraDistance = 14f * density.density
                            }
                        },
                    contentAlignment = Alignment.Center
                ) {
                    val cardModifier = if (isLandscape) {
                        Modifier
                            .fillMaxHeight(0.86f)
                            .aspectRatio(16f / 9f)
                    } else {
                        Modifier
                            .fillMaxWidth()
                            .aspectRatio(10f / 13f)
                    }

                    PrismGameCard(
                        entry = item,
                        artwork = artworks[item.id],
                        layoutMode = HubLayoutMode.CAROUSEL,
                        isFocused = isCenter,
                        cornerDp = if (isLandscape) 22.dp else 28.dp,
                        modifier = cardModifier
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
                                        triggeredHaptic = false
                                        tracker.resetTracking()
                                    },
                                    onVerticalDrag = { change, dragAmount ->
                                        change.consume()
                                        tracker.addPosition(change.uptimeMillis, change.position)
                                        scope.launch {
                                            val next = (dragY.value + dragAmount).coerceIn(-dragThresholdPx * 2.2f, dragThresholdPx * 2.2f)
                                            dragY.snapTo(next)
                                            if (!triggeredHaptic && next.absoluteValue >= dragThresholdPx) {
                                                triggeredHaptic = true
                                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                            }
                                        }
                                    },
                                    onDragEnd = {
                                        val cur = dragY.value
                                        val velY = tracker.calculateVelocity().y
                                        val commitUp = cur <= -dragThresholdPx || (cur < -dragThresholdPx * 0.35f && velY <= -PrismMotion.Gesture.COMMIT_VELOCITY)
                                        val commitDown = cur >= dragThresholdPx || (cur > dragThresholdPx * 0.35f && velY >= PrismMotion.Gesture.COMMIT_VELOCITY)
                                        scope.launch {
                                            dragY.animateTo(0f, releaseSpec)
                                            when {
                                                commitUp -> onEditArtwork(item)
                                                commitDown -> onLaunch(item)
                                            }
                                        }
                                    },
                                    onDragCancel = {
                                        scope.launch { dragY.animateTo(0f, releaseSpec) }
                                    }
                                )
                            }
                            .clickable {
                                if (isCenter) onLaunch(item)
                                else scope.launch { pagerState.animateScrollToPage(page) }
                            }
                    ) {
                        val curDrag = dragY.value
                        if (isCenter) {
                            val label = when {
                                curDrag <= -dragThresholdPx * 0.55f -> "Solte ↑ para Arte Steam"
                                curDrag >= dragThresholdPx * 0.55f -> "Solte ↓ para Jogar"
                                else -> null
                            }
                            if (label != null) {
                                Row(
                                    modifier = Modifier
                                        .align(Alignment.TopCenter)
                                        .padding(top = 14.dp)
                                        .clip(CircleShape)
                                        .background(Color(0xD4141418))
                                        .border(1.dp, PrismColors.PureWhite, CircleShape)
                                        .padding(horizontal = 12.dp, vertical = 5.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                                ) {
                                    Icon(
                                        imageVector = if (curDrag < 0) MIcons.Rounded.KeyboardArrowUp else MIcons.Rounded.KeyboardArrowDown,
                                        contentDescription = null,
                                        tint = PrismColors.PureWhite,
                                        modifier = Modifier.size(14.dp)
                                    )
                                    Text(
                                        text = label,
                                        color = PrismColors.PureWhite,
                                        fontFamily = PrismFonts.Inter,
                                        fontSize = 11.sp,
                                        fontWeight = FontWeight.Medium
                                    )
                                }
                            }
                        }
                    }
                }
            }

            if (items.size > 1) {
                if (safeSelected > 0) {
                    val prevInter = remember { MutableInteractionSource() }
                    Box(
                        modifier = Modifier
                            .align(Alignment.CenterStart)
                            .padding(start = 10.dp)
                            .size(36.dp)
                            .pressScale(prevInter)
                            .clip(CircleShape)
                            .background(Color(0x66141418))
                            .border(1.dp, PrismColors.GlassBorder, CircleShape)
                            .clickable(interactionSource = prevInter, indication = null) {
                                scope.launch { pagerState.animateScrollToPage((safeSelected - 1).coerceAtLeast(0)) }
                            },
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(MIcons.Rounded.ChevronLeft, "Anterior", tint = PrismColors.PureWhite, modifier = Modifier.size(20.dp))
                    }
                }
                if (safeSelected < items.lastIndex) {
                    val nextInter = remember { MutableInteractionSource() }
                    Box(
                        modifier = Modifier
                            .align(Alignment.CenterEnd)
                            .padding(end = 10.dp)
                            .size(36.dp)
                            .pressScale(nextInter)
                            .clip(CircleShape)
                            .background(Color(0x66141418))
                            .border(1.dp, PrismColors.GlassBorder, CircleShape)
                            .clickable(interactionSource = nextInter, indication = null) {
                                scope.launch { pagerState.animateScrollToPage((safeSelected + 1).coerceAtMost(items.lastIndex)) }
                            },
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(MIcons.Rounded.ChevronRight, "Próximo", tint = PrismColors.PureWhite, modifier = Modifier.size(20.dp))
                    }
                }
            }
        }

        // Focused Footer Title + Primary Action Pill
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                BlurRevealText(
                    text = currentEntry.title,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = PrismColors.PureWhite
                )
                Spacer(Modifier.height(6.dp))
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    val playInter = remember { MutableInteractionSource() }
                    val needsInstall = !currentEntry.isInstalled && !currentEntry.apkPathOrUri.isNullOrBlank()
                    Row(
                        modifier = Modifier
                            .pressScale(playInter)
                            .shadow(12.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black)
                            .clip(CircleShape)
                            .background(PrismColors.PureWhite)
                            .clickable(interactionSource = playInter, indication = null) { onLaunch(currentEntry) }
                            .padding(horizontal = 20.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(
                            imageVector = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
                            contentDescription = null,
                            tint = PrismColors.PureBlack,
                            modifier = Modifier.size(18.dp)
                        )
                        Text(
                            text = if (needsInstall) "Instalar APK" else "Jogar",
                            color = PrismColors.PureBlack,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = 13.sp
                        )
                    }

                    val artInter = remember { MutableInteractionSource() }
                    Row(
                        modifier = Modifier
                            .pressScale(artInter)
                            .clip(CircleShape)
                            .background(Color(0x661C1C24))
                            .border(1.dp, PrismColors.GlassBorder, CircleShape)
                            .clickable(interactionSource = artInter, indication = null) { onEditArtwork(currentEntry) }
                            .padding(horizontal = 14.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(MIcons.Rounded.Brush, null, tint = PrismColors.PureWhite, modifier = Modifier.size(15.dp))
                        Text(
                            text = "Arte Steam",
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Inter,
                            fontWeight = FontWeight.Medium,
                            fontSize = 12.sp
                        )
                    }
                }
            }
        }
    }
}
