package com.prismhub.app.ui.screens

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.input.InputMode
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.components.GlassPillButton
import com.prismhub.app.ui.components.KeyHint
import com.prismhub.app.ui.components.LocalInputMode
import com.prismhub.app.ui.components.PrimaryPillButton
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.theme.BlurRevealText
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes

/**
 * Full-bleed key art of the focused game, drawn behind the whole hub (rail and top bar
 * included) with optical vignettes so text and controls stay readable.
 */
@Composable
fun FeaturedBackdrop(
    entry: HubEntry?,
    artworks: Map<String, EntryArtworkBundle>,
    modifier: Modifier = Modifier
) {
    Box(modifier = modifier.fillMaxSize().background(PrismColors.MatteCarbon)) {
        Crossfade(
            targetState = entry,
            animationSpec = tween(durationMillis = PrismMotion.Duration.SLOW, easing = PrismMotion.Easing.Decelerate),
            label = "FeaturedBackdrop"
        ) { item ->
            val art = item?.let { artworks[it.id] }
            when {
                art?.hasRealHeroArt == true && art.heroBitmap != null -> Image(
                    bitmap = art.heroBitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )
                item?.consolePlatform != null -> ProceduralConsoleBackdrop(platform = item.consolePlatform)
                art?.heroBitmap != null -> Image(
                    bitmap = art.heroBitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )
                else -> Box(Modifier.fillMaxSize())
            }
        }
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        0.0f to Color(0xE6060607),
                        0.45f to Color(0x80060607),
                        1.0f to Color(0x14060607)
                    )
                )
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color(0x99060607),
                        0.22f to Color(0x00060607),
                        0.55f to Color(0x33060607),
                        1.0f to Color(0xF5060607)
                    )
                )
        )
    }
}

/**
 * "Destaque" layout: hero info (label, logo, actions with key hints, stats) over the
 * full-bleed art + a shelf of game tiles where the focused tile grows.
 */
@Composable
fun Ps5Viewport(
    items: List<HubEntry>,
    selectedIndex: Int,
    isLandscape: Boolean,
    artworks: Map<String, EntryArtworkBundle>,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    onToggleFavorite: (HubEntry) -> Unit
) {
    if (items.isEmpty()) return
    val safeIndex = selectedIndex.coerceIn(0, items.lastIndex)
    val selected = items[safeIndex]
    val selectedArt = artworks[selected.id]
    val mostPlayedId = remember(items) { items.filter { it.launchCount > 0 }.maxByOrNull { it.launchCount }?.id }
    val recentId = remember(items) { items.filter { it.lastPlayedEpochMs > 0 }.maxByOrNull { it.lastPlayedEpochMs }?.id }
    val topPlayed = remember(items) { items.filter { it.launchCount > 0 }.sortedByDescending { it.launchCount }.take(3) }

    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val compact = maxHeight < 380.dp
        val tile = when {
            isLandscape && compact -> 70.dp
            isLandscape -> 84.dp
            else -> 92.dp
        }
        val hPad = if (isLandscape) 8.dp else 20.dp

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = hPad, end = hPad, bottom = if (isLandscape) 10.dp else 12.dp)
        ) {
            Spacer(Modifier.weight(1f))

            // Hero info
            Column(
                modifier = Modifier.fillMaxWidth(if (isLandscape) 0.62f else 1f),
                verticalArrangement = Arrangement.spacedBy(if (compact) 6.dp else 10.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    selected.consolePlatform?.let { ConsolePlatformBadge(platform = it, size = 20.dp) }
                    Text(
                        text = when (selected.id) {
                            mostPlayedId -> "MAIS JOGADO"
                            recentId -> "JOGADO RECENTEMENTE"
                            else -> entryOriginLabel(selected)
                        },
                        color = PrismColors.SubtleLight,
                        fontFamily = PrismFonts.JetBrainsMono,
                        fontWeight = FontWeight.Medium,
                        fontSize = 10.sp,
                        letterSpacing = 1.2.sp
                    )
                }

                if (selectedArt?.logoBitmap != null) {
                    Image(
                        bitmap = selectedArt.logoBitmap,
                        contentDescription = selected.title,
                        contentScale = ContentScale.Fit,
                        alignment = Alignment.BottomStart,
                        modifier = Modifier
                            .fillMaxWidth(if (isLandscape) 0.78f else 0.8f)
                            .heightIn(max = if (compact) 60.dp else 96.dp)
                            .graphicsLayer {
                                val s = selected.logoScale.coerceIn(0.6f, 1.5f)
                                scaleX = s
                                scaleY = s
                                transformOrigin = TransformOrigin(0f, 1f)
                            }
                    )
                } else {
                    BlurRevealText(
                        text = selected.title,
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontSize = if (compact) 28.sp else 38.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.8).sp,
                        maxLines = 2
                    )
                }

                Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    val needsInstall = !selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()
                    PrimaryPillButton(
                        label = if (needsInstall) "Instalar" else "Jogar",
                        icon = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
                        onClick = { onLaunch(selected) },
                        hint = ControllerAction.PRIMARY_LAUNCH
                    )
                    GlassPillButton(
                        label = "Arte",
                        icon = MIcons.Rounded.Brush,
                        onClick = { onEditArtwork(selected) },
                        hint = ControllerAction.EDIT_STEAM_ARTWORK
                    )
                    GlassPillButton(
                        label = if (selected.isFavorite) "Favorito" else "Favoritar",
                        icon = if (selected.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                        onClick = { onToggleFavorite(selected) },
                        hint = ControllerAction.TOGGLE_FAVORITE,
                        active = selected.isFavorite
                    )
                }
            }

            // Stats
            if (!compact) {
                Spacer(Modifier.height(14.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(if (isLandscape) 0.62f else 1f),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    StatCard(
                        label = "SESSÕES",
                        value = if (selected.launchCount > 0) "${selected.launchCount}" else "—",
                        modifier = Modifier.weight(1f)
                    )
                    StatCard(
                        label = "ÚLTIMA VEZ",
                        value = relativeTime(selected.lastPlayedEpochMs),
                        modifier = Modifier.weight(1f)
                    )
                    TopPlayedCard(
                        top = topPlayed,
                        artworks = artworks,
                        onPick = { e -> items.indexOfFirst { it.id == e.id }.takeIf { it >= 0 }?.let(onSelectIndex) },
                        modifier = Modifier.weight(1.2f)
                    )
                }
            }

            Spacer(Modifier.height(if (compact) 10.dp else 16.dp))

            GameShelf(
                items = items,
                safeIndex = safeIndex,
                tile = tile,
                artworks = artworks,
                cardBounds = cardBounds,
                onSelectIndex = onSelectIndex,
                onLaunch = onLaunch,
                onEditArtwork = onEditArtwork
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun GameShelf(
    items: List<HubEntry>,
    safeIndex: Int,
    tile: Dp,
    artworks: Map<String, EntryArtworkBundle>,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit
) {
    val rowState = rememberLazyListState()
    val mode = LocalInputMode.current
    LaunchedEffect(safeIndex) {
        rowState.animateScrollToItem((safeIndex - 1).coerceAtLeast(0))
    }
    val focusedW = tile * 1.7f
    val focusedH = tile * 1.22f

    Row(verticalAlignment = Alignment.CenterVertically) {
        if (mode != InputMode.TOUCH) {
            KeyHint(ControllerAction.MOVE_LEFT, Modifier.padding(end = 8.dp))
        }
        LazyRow(
            state = rowState,
            contentPadding = PaddingValues(end = 24.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.Bottom,
            modifier = Modifier
                .fillMaxWidth()
                .height(focusedH)
        ) {
            itemsIndexed(items, key = { _, it -> it.id }) { idx, item ->
                val focused = idx == safeIndex
                val w by animateDpAsState(if (focused) focusedW else tile, PrismMotion.TactileDpSpring, label = "ShelfW")
                val h by animateDpAsState(if (focused) focusedH else tile, PrismMotion.TactileDpSpring, label = "ShelfH")
                ShelfTile(
                    entry = item,
                    artwork = artworks[item.id],
                    focused = focused,
                    modifier = Modifier
                        .width(w)
                        .height(h)
                        .then(
                            if (focused) Modifier.onGloballyPositioned { c ->
                                val r = c.boundsInRoot()
                                if (r.width > 12f && r.height > 12f) cardBounds[item.id] = r
                            } else Modifier
                        )
                        .combinedClickable(
                            interactionSource = remember(item.id) { MutableInteractionSource() },
                            indication = null,
                            onClick = { if (focused) onLaunch(item) else onSelectIndex(idx) },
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

@Composable
private fun ShelfTile(
    entry: HubEntry,
    artwork: EntryArtworkBundle?,
    focused: Boolean,
    modifier: Modifier = Modifier
) {
    Box(
        modifier = modifier
            .clip(PrismShapes.Tile)
            .background(PrismColors.SurfaceElevated)
            .border(
                if (focused) 2.dp else 1.dp,
                if (focused) PrismColors.PureWhite else PrismColors.GlassBorder,
                PrismShapes.Tile
            )
    ) {
        when {
            artwork?.hasRealHeroArt == true && artwork.heroBitmap != null -> Image(
                bitmap = artwork.heroBitmap,
                contentDescription = entry.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
            entry.consolePlatform != null -> ProceduralConsoleBackdrop(platform = entry.consolePlatform)
            artwork?.heroBitmap != null -> Image(
                bitmap = artwork.heroBitmap,
                contentDescription = entry.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }
        // No real art yet: the app icon keeps every tile recognisable
        if (artwork?.hasRealHeroArt != true && artwork?.iconBitmap != null) {
            Image(
                bitmap = artwork.iconBitmap,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .align(if (focused) Alignment.TopStart else Alignment.Center)
                    .padding(if (focused) 10.dp else 0.dp)
                    .size(if (focused) 34.dp else 40.dp)
                    .clip(PrismShapes.Control)
            )
        }
        if (focused) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Brush.verticalGradient(0.45f to Color.Transparent, 1f to Color(0xE6000000)))
            )
            Column(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(10.dp)
            ) {
                Text(
                    text = entry.title,
                    style = TextStyle(shadow = Shadow(Color.Black, Offset(0f, 1f), 6f)),
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = when (entry.launchCount) { 0 -> entryOriginLabel(entry); 1 -> "1 sessão"; else -> "${entry.launchCount} sessões" },
                    color = PrismColors.SubtleLight,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 9.sp,
                    maxLines = 1
                )
            }
        }
    }
}

@Composable
private fun StatCard(label: String, value: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .clip(PrismShapes.Tile)
            .background(Color(0xB3101013))
            .border(1.dp, PrismColors.GlassBorder, PrismShapes.Tile)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp)
    ) {
        Text(value, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 17.sp, maxLines = 1)
        Text(label, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp, letterSpacing = 0.8.sp, maxLines = 1)
    }
}

@Composable
private fun TopPlayedCard(
    top: List<HubEntry>,
    artworks: Map<String, EntryArtworkBundle>,
    onPick: (HubEntry) -> Unit,
    modifier: Modifier = Modifier
) {
    Column(
        modifier = modifier
            .clip(PrismShapes.Tile)
            .background(Color(0xB3101013))
            .border(1.dp, PrismColors.GlassBorder, PrismShapes.Tile)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        if (top.isEmpty()) {
            Text("—", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                top.forEach { e ->
                    val art = artworks[e.id]
                    val bmp = art?.iconBitmap ?: art?.heroBitmap
                    Box(
                        modifier = Modifier
                            .size(24.dp)
                            .clip(PrismShapes.Pill)
                            .background(PrismColors.SurfaceElevated)
                            .border(1.dp, PrismColors.GlassBorderStrong, PrismShapes.Pill)
                            .clickable { onPick(e) }
                    ) {
                        if (bmp != null) {
                            Image(bitmap = bmp, contentDescription = e.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                        }
                    }
                }
            }
        }
        Text("MAIS JOGADOS", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp, letterSpacing = 0.8.sp, maxLines = 1)
    }
}

/** "Agora", "Há 12 min", "Há 3 h", "Ontem", "Há 5 dias", "dd/MM". */
fun relativeTime(epochMs: Long, now: Long = System.currentTimeMillis()): String {
    if (epochMs <= 0L) return "Nunca"
    val diff = (now - epochMs).coerceAtLeast(0L)
    val min = diff / 60_000L
    val hours = min / 60
    val days = hours / 24
    return when {
        min < 1 -> "Agora"
        min < 60 -> "Há $min min"
        hours < 24 -> "Há $hours h"
        days == 1L -> "Ontem"
        days < 30 -> "Há $days dias"
        else -> java.text.SimpleDateFormat("dd/MM", java.util.Locale.getDefault()).format(java.util.Date(epochMs))
    }
}
