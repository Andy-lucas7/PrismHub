package com.prismhub.app.ui.screens

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Brush
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.ui.components.PrismGameCard
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.pressScale

@OptIn(ExperimentalFoundationApi::class)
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

    val safeSelected = selectedIndex.coerceIn(0, items.lastIndex)
    val selectedEntry = items[safeSelected]
    val rowState = rememberLazyListState()
    val snapFling = rememberSnapFlingBehavior(lazyListState = rowState)

    LaunchedEffect(safeSelected) {
        rowState.animateScrollToItem(safeSelected)
    }

    if (isLandscape) {
        // 21:9 Landscape: matches the Steam/PS5 editorial gallery screenshot!
        val recent = remember(items) { items.filter { it.lastPlayedEpochMs > 0L }.take(6) }
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(bottom = 8.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            if (recent.isNotEmpty()) {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 24.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(56.dp)
                ) {
                    itemsIndexed(recent, key = { _, it -> "rec:${it.id}" }) { _, rec ->
                        PrismGameCard(
                            entry = rec,
                            artwork = artworks[rec.id],
                            layoutMode = HubLayoutMode.CAROUSEL,
                            isFocused = false,
                            cornerDp = 6.dp,
                            compactTile = true,
                            modifier = Modifier
                                .fillMaxHeight()
                                .aspectRatio(3.1f)
                                .clickable { onLaunch(rec) }
                        )
                    }
                }
            }

            Text(
                text = if (recent.isNotEmpty()) "Recomendados para você" else "Sua Biblioteca",
                color = PrismColors.OffWhite,
                fontFamily = PrismFonts.Outfit,
                fontWeight = FontWeight.Medium,
                fontSize = 14.sp,
                modifier = Modifier.padding(horizontal = 24.dp)
            )

            LazyRow(
                state = rowState,
                flingBehavior = snapFling,
                contentPadding = PaddingValues(horizontal = 24.dp),
                horizontalArrangement = Arrangement.spacedBy(14.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
            ) {
                itemsIndexed(items, key = { _, it -> it.id }) { idx, item ->
                    val isFocused = idx == safeSelected
                    val interaction = remember(item.id) { MutableInteractionSource() }
                    PrismGameCard(
                        entry = item,
                        artwork = artworks[item.id],
                        layoutMode = HubLayoutMode.CAROUSEL,
                        isFocused = isFocused,
                        cornerDp = 6.dp,
                        modifier = Modifier
                            .fillMaxHeight(0.94f)
                            .aspectRatio(1f)
                            .pressScale(interaction)
                            .onGloballyPositioned { coords ->
                                val r = coords.boundsInRoot()
                                if (r.width > 12f && r.height > 12f) cardBounds[item.id] = r
                            }
                            .combinedClickable(
                                interactionSource = interaction,
                                indication = null,
                                onClick = {
                                    if (isFocused) onLaunch(item) else onSelectIndex(idx)
                                },
                                onLongClick = {
                                    onSelectIndex(idx)
                                    onEditArtwork(item)
                                }
                            )
                    ) {
                        if (isFocused) {
                            Box(
                                modifier = Modifier
                                    .align(Alignment.TopEnd)
                                    .padding(8.dp)
                                    .size(28.dp)
                                    .clip(RoundedCornerShape(6.dp))
                                    .background(Color(0x9E0B0C0E))
                                    .border(0.5.dp, PrismColors.GlassBorderStrong, RoundedCornerShape(6.dp))
                                    .clickable { onEditArtwork(item) },
                                contentAlignment = Alignment.Center
                            ) {
                                Icon(
                                    imageVector = MIcons.Rounded.Brush,
                                    contentDescription = "Editar Arte",
                                    tint = PrismColors.PureWhite,
                                    modifier = Modifier.size(14.dp)
                                )
                            }
                        }
                    }
                }
            }
        }
    } else {
        // 21:9 Portrait: 16:10 Featured Hero (never crops wide Store covers) + minimal action bar + tall balanced gallery strip
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(bottom = 14.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Crossfade(
                    targetState = selectedEntry.id,
                    animationSpec = tween(durationMillis = PrismMotion.Duration.BASE),
                    label = "PortraitHeroCrossfade"
                ) { targetId ->
                    val heroItem = items.firstOrNull { it.id == targetId } ?: selectedEntry
                    PrismGameCard(
                        entry = heroItem,
                        artwork = artworks[heroItem.id],
                        layoutMode = HubLayoutMode.CAROUSEL,
                        isFocused = true,
                        cornerDp = 6.dp,
                        modifier = Modifier
                            .fillMaxWidth()
                            .aspectRatio(16f / 10f)
                            .onGloballyPositioned { coords ->
                                val r = coords.boundsInRoot()
                                if (r.width > 12f && r.height > 12f) cardBounds[heroItem.id] = r
                            }
                            .combinedClickable(
                                onClick = { onLaunch(heroItem) },
                                onLongClick = { onEditArtwork(heroItem) }
                            )
                    )
                }

                // Minimalist Action Row directly beneath the 1:1 Hero Card
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    val playInter = remember { MutableInteractionSource() }
                    val needsInstall = !selectedEntry.isInstalled && !selectedEntry.apkPathOrUri.isNullOrBlank()
                    Row(
                        modifier = Modifier
                            .pressScale(playInter)
                            .clip(RoundedCornerShape(6.dp))
                            .background(PrismColors.PureWhite)
                            .clickable(interactionSource = playInter, indication = null) { onLaunch(selectedEntry) }
                            .padding(horizontal = 20.dp, vertical = 10.dp),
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
                            .clip(RoundedCornerShape(6.dp))
                            .background(Color(0xFF16171C))
                            .border(0.5.dp, PrismColors.GlassBorderStrong, RoundedCornerShape(6.dp))
                            .clickable(interactionSource = artInter, indication = null) { onEditArtwork(selectedEntry) }
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(MIcons.Rounded.Brush, null, tint = PrismColors.SubtleLight, modifier = Modifier.size(15.dp))
                        Text(
                            text = "Personalizar Arte",
                            color = PrismColors.OffWhite,
                            fontFamily = PrismFonts.Inter,
                            fontWeight = FontWeight.Medium,
                            fontSize = 12.sp
                        )
                    }
                }
            }

            // Bottom Horizontal Strip filling remaining 21:9 vertical space cleanly
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "Sua Biblioteca",
                        color = PrismColors.OffWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontWeight = FontWeight.Medium,
                        fontSize = 14.sp
                    )
                    Text(
                        text = "${safeSelected + 1} / ${items.size}",
                        color = PrismColors.MutedZinc,
                        fontFamily = PrismFonts.JetBrainsMono,
                        fontSize = 11.sp
                    )
                }

                LazyRow(
                    state = rowState,
                    flingBehavior = snapFling,
                    contentPadding = PaddingValues(horizontal = 20.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                ) {
                    itemsIndexed(items, key = { _, it -> "strip:${it.id}" }) { idx, item ->
                        val isFocused = idx == safeSelected
                        val inter = remember(item.id) { MutableInteractionSource() }
                        PrismGameCard(
                            entry = item,
                            artwork = artworks[item.id],
                            layoutMode = HubLayoutMode.CAROUSEL,
                            isFocused = isFocused,
                            cornerDp = 6.dp,
                            compactTile = true,
                            modifier = Modifier
                                .fillMaxHeight()
                                .aspectRatio(0.86f)
                                .pressScale(inter)
                                .combinedClickable(
                                    interactionSource = inter,
                                    indication = null,
                                    onClick = {
                                        if (isFocused) onLaunch(item) else onSelectIndex(idx)
                                    },
                                    onLongClick = {
                                        onSelectIndex(idx)
                                        onEditArtwork(item)
                                    }
                                )
                        )
                    }
                }
            }
        }
    }
}
