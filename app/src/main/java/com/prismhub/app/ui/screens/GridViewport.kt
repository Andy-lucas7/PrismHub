package com.prismhub.app.ui.screens

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.dp
import com.prismhub.app.data.ArtworkTable
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.ui.components.PreloadAround
import com.prismhub.app.ui.components.PrismGameCard
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.pressAndFocusScale
import com.prismhub.app.ui.theme.rememberStaggerEntranceActive
import com.prismhub.app.ui.theme.staggeredEnter

/**
 * Columns of every hub grid (games + consoles). Controller navigation uses the same function, so the D-pad
 * always moves by a real row. Portrait still happens in split-screen / large screens where orientation is not forced.
 */
fun hubGridColumns(isLandscape: Boolean): Int = if (isLandscape) 4 else 2

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun GridViewport(
    items: List<HubEntry>,
    selectedIndex: Int,
    isLandscape: Boolean,
    controllerActive: Boolean,
    artworks: ArtworkTable,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    /** Room under the top bar: the grid scrolls beneath it instead of being cut at its edge. */
    topInset: androidx.compose.ui.unit.Dp = 0.dp
) {
    val gridState = rememberLazyGridState()
    val safeIndex = selectedIndex.coerceIn(0, (items.size - 1).coerceAtLeast(0))

    LaunchedEffect(safeIndex, items.size) {
        if (items.isNotEmpty()) {
            gridState.animateScrollToItem(safeIndex)
        }
    }
    val staggerEntrance = rememberStaggerEntranceActive()
    // Two rows past each edge
    PreloadAround(items, ahead = hubGridColumns(isLandscape) * 2) {
        val shown = gridState.layoutInfo.visibleItemsInfo
        if (shown.isEmpty()) IntRange.EMPTY else shown.first().index..shown.last().index
    }

    LazyVerticalGrid(
        state = gridState,
        columns = GridCells.Fixed(hubGridColumns(isLandscape)),
        contentPadding = PaddingValues(
            start = if (isLandscape) 24.dp else 20.dp,
            end = if (isLandscape) 24.dp else 20.dp,
            top = topInset + 6.dp,
            bottom = 28.dp
        ),
        horizontalArrangement = Arrangement.spacedBy(if (isLandscape) 12.dp else 10.dp),
        verticalArrangement = Arrangement.spacedBy(if (isLandscape) 12.dp else 10.dp),
        modifier = Modifier.fillMaxSize()
    ) {
        itemsIndexed(items, key = { _, item -> item.id }) { idx, item ->
            val focused = controllerActive && idx == safeIndex
            val interaction = remember(item.id) { MutableInteractionSource() }

            PrismGameCard(
                entry = item,
                artwork = artworks[item.id],
                layoutMode = HubLayoutMode.GRID,
                isFocused = focused,
                cornerDp = PrismShapes.TileRadius,
                modifier = Modifier
                    .animateItem()
                    .staggeredEnter(idx, staggerEntrance)
                    .pressAndFocusScale(interactionSource = interaction, focused = focused)
                    .fillMaxWidth()
                    .aspectRatio(1f)
                    .onGloballyPositioned { coords ->
                        val r = coords.boundsInRoot()
                        if (r.width > 12f && r.height > 12f) cardBounds[item.id] = r
                    }
                    .combinedClickable(
                        interactionSource = interaction,
                        indication = null,
                        onClick = {
                            onSelectIndex(idx)
                            onLaunch(item)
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
