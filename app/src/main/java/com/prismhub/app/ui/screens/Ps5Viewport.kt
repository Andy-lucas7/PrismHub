package com.prismhub.app.ui.screens

import androidx.compose.animation.Crossfade
import androidx.compose.animation.ExperimentalAnimationApi
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import com.prismhub.app.ui.components.GlassIconButton
import com.prismhub.app.ui.components.AmbientArtBackdrop
import com.prismhub.app.ui.components.gamePrimaryColor
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.ui.draw.shadow
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.updateTransition
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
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
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.constrain
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.ArtworkTable
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.input.InputMode
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.components.KeyHint
import com.prismhub.app.ui.components.LocalInputMode
import com.prismhub.app.ui.components.PrimaryPillButton
import com.prismhub.app.ui.components.PreloadAround
import com.prismhub.app.ui.components.RequestArtwork
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes

/**
 * Full-bleed key art of the focused game, drawn behind the whole hub (rail and top bar
 * included) with optical vignettes so text and controls stay readable.
 */
@OptIn(ExperimentalAnimationApi::class)
@Composable
fun FeaturedBackdrop(
    entry: HubEntry?,
    artworks: ArtworkTable,
    modifier: Modifier = Modifier
) {
    Box(modifier = modifier.fillMaxSize().background(PrismColors.MatteCarbon)) {
        // By game: favoriting or playing it changes the entry, not the picture, and must not blink it
        updateTransition(entry, label = "FeaturedBackdrop").Crossfade(
            animationSpec = tween(durationMillis = PrismMotion.Duration.SLOW, easing = PrismMotion.Easing.Decelerate),
            contentKey = { it?.id }
        ) { item ->
            if (item != null) RequestArtwork(item, loaded = artworks[item.id] != null)
            val art = item?.let { artworks[it.id] }
            when {
                art?.hasRealHeroArt == true && art.heroBitmap != null -> Image(
                    bitmap = art.heroBitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )
                item?.consolePlatform != null -> ProceduralConsoleBackdrop(platform = item.consolePlatform)
                // No key art yet: the app's own colours + its icon as a big showcase piece
                item != null -> Box(Modifier.fillMaxSize()) {
                    AmbientArtBackdrop(entry = item, artworks = artworks)
                    art?.iconBitmap?.let { icon ->
                        Image(
                            bitmap = icon,
                            contentDescription = null,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier
                                .align(Alignment.CenterEnd)
                                .padding(end = 48.dp)
                                .fillMaxHeight(0.5f)
                                .aspectRatio(1f)
                                .graphicsLayer { rotationZ = -8f }
                                .shadow(40.dp, RoundedCornerShape(28.dp), spotColor = gamePrimaryColor(item, art))
                                .clip(RoundedCornerShape(28.dp))
                        )
                    }
                }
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
 * "Destaque" (reference: PS5 home): a quiet row of game icons on top (the focused one grows
 * and shows its name), the focused game's art full-bleed behind, and only the essentials
 * bottom-left: platform tag, logo, one line of context and the actions.
 */
@Composable
fun Ps5Viewport(
    items: List<HubEntry>,
    selectedIndex: Int,
    isLandscape: Boolean,
    artworks: ArtworkTable,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    onToggleFavorite: (HubEntry) -> Unit
) {
    if (items.isEmpty()) return
    val safeIndex = selectedIndex.coerceIn(0, items.lastIndex)
    val selected = items[safeIndex]

    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val compact = maxHeight < 330.dp
        val tile = if (compact) 48.dp else 56.dp
        val hPad = if (isLandscape) 8.dp else 20.dp

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = hPad, end = hPad, bottom = if (isLandscape) 14.dp else 16.dp)
        ) {
            IconRow(
                items = items,
                safeIndex = safeIndex,
                tile = tile,
                artworks = artworks,
                cardBounds = cardBounds,
                onSelectIndex = onSelectIndex,
                onLaunch = onLaunch,
                onEditArtwork = onEditArtwork
            )
            Spacer(Modifier.weight(1f))
            AnimatedContent(
                targetState = selected,
                contentKey = { it.id },
                transitionSpec = { fadeIn(PrismMotion.baseTween()) togetherWith fadeOut(PrismMotion.fastTween()) },
                label = "DestaqueHero",
                modifier = Modifier.fillMaxWidth(if (isLandscape) 0.55f else 1f)
            ) { e -> HeroBlock(e, artworks[e.id], compact, isLandscape) }
            Spacer(Modifier.height(if (compact) 10.dp else 14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                val needsInstall = !selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()
                PrimaryPillButton(
                    label = if (needsInstall) "Instalar" else "Jogar",
                    icon = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
                    onClick = { onLaunch(selected) },
                    hint = ControllerAction.PRIMARY_LAUNCH
                )
                GlassIconButton(
                    if (selected.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                    "Favoritar", onClick = { onToggleFavorite(selected) },
                    size = 42.dp, hint = ControllerAction.TOGGLE_FAVORITE, active = selected.isFavorite
                )
                GlassIconButton(MIcons.Rounded.MoreHoriz, "Detalhes", onClick = { onEditArtwork(selected) }, size = 42.dp, hint = ControllerAction.EDIT_STEAM_ARTWORK)
            }
        }
    }
}

@Composable
private fun HeroBlock(entry: HubEntry, art: EntryArtworkBundle?, compact: Boolean, isLandscape: Boolean) {
    Column(verticalArrangement = Arrangement.spacedBy(if (compact) 6.dp else 10.dp)) {
        // Platform tag (reference: "PS5 | Digital Deluxe Edition")
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            entryOriginTags(entry).forEach { HeroTag(it) }
            if (entry.isFavorite) HeroTag("Favorito")
        }
        val logo = art?.logoBitmap
        // Game logo (or name) with the platform logo to its right, down at its base
        Row(
            modifier = Modifier.fillMaxWidth(if (isLandscape) 0.85f else 0.75f),
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.spacedBy(14.dp)
        ) {
        if (logo != null) {
            Image(
                bitmap = logo,
                contentDescription = entry.title,
                contentScale = ContentScale.Fit,
                alignment = Alignment.BottomStart,
                modifier = Modifier
                    .weight(1f, fill = false)
                    .heightIn(max = if (compact) 64.dp else 104.dp)
                    .graphicsLayer {
                        val s = entry.logoScale.coerceIn(0.6f, 1.5f)
                        scaleX = s
                        scaleY = s
                        transformOrigin = TransformOrigin(0f, 1f)
                    }
            )
        } else {
            Text(
                text = entry.title,
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Outfit,
                fontWeight = FontWeight.Bold,
                fontSize = if (compact) 30.sp else 40.sp,
                letterSpacing = (-1).sp,
                lineHeight = if (compact) 32.sp else 42.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                style = TextStyle(shadow = Shadow(Color(0x99000000), Offset(0f, 2f), 12f)),
                modifier = Modifier.weight(1f, fill = false)
            )
        }
        entry.consolePlatform?.let {
            ConsolePlatformBadge(platform = it, size = 30.dp, modifier = Modifier.padding(bottom = 2.dp))
        }
        }
        Text(
            text = when (entry.launchCount) {
                0 -> "Ainda não jogado"
                1 -> "1 sessão, jogado ${relativeTime(entry.lastPlayedEpochMs).lowercase()}"
                else -> "${entry.launchCount} sessões, jogado ${relativeTime(entry.lastPlayedEpochMs).lowercase()}"
            },
            color = PrismColors.OffWhite,
            fontFamily = PrismFonts.Inter,
            fontSize = 13.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
private fun HeroTag(text: String) {
    com.prismhub.app.ui.theme.PrismTag(text, fontSize = 10.sp)
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun IconRow(
    items: List<HubEntry>,
    safeIndex: Int,
    tile: Dp,
    artworks: ArtworkTable,
    cardBounds: MutableMap<String, Rect>,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit
) {
    val rowState = rememberLazyListState()
    val mode = LocalInputMode.current
    LaunchedEffect(safeIndex) { rowState.animateScrollToItem((safeIndex - 1).coerceAtLeast(0)) }
    val big = tile * 1.4f
    PreloadAround(items) {
        val shown = rowState.layoutInfo.visibleItemsInfo
        if (shown.isEmpty()) IntRange.EMPTY else shown.first().index..shown.last().index
    }

    Row(verticalAlignment = Alignment.CenterVertically) {
        if (mode != InputMode.TOUCH) KeyHint(ControllerAction.MOVE_LEFT, Modifier.padding(end = 8.dp))
        LazyRow(
            state = rowState,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
            contentPadding = PaddingValues(end = 40.dp),
            modifier = Modifier.fillMaxWidth().height(big + 4.dp)
        ) {
            itemsIndexed(items, key = { _, it -> it.id }) { idx, item ->
                val focused = idx == safeIndex
                val size = animateDpAsState(if (focused) big else tile, PrismMotion.TactileDpSpring, label = "IconTile")
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    IconTile(
                        entry = item,
                        art = artworks[item.id],
                        focused = focused,
                        modifier = Modifier
                            .animatedSquare(size)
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
                    AnimatedVisibility(
                        visible = focused,
                        enter = fadeIn(PrismMotion.baseTween()) + expandHorizontally(),
                        exit = fadeOut(PrismMotion.fastTween()) + shrinkHorizontally()
                    ) {
                        Text(
                            item.title,
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Inter,
                            fontWeight = FontWeight.Medium,
                            fontSize = 13.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.widthIn(max = 200.dp).padding(end = 8.dp)
                        )
                    }
                }
            }
        }
    }
}

/** A square that grows and shrinks at layout time: the tile is not recomposed on every frame. */
private fun Modifier.animatedSquare(side: State<Dp>): Modifier = layout { measurable, constraints ->
    val px = side.value.roundToPx()
    val placeable = measurable.measure(constraints.constrain(Constraints.fixed(px, px)))
    layout(placeable.width, placeable.height) { placeable.place(0, 0) }
}

@Composable
private fun IconTile(entry: HubEntry, art: EntryArtworkBundle?, focused: Boolean, modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .clip(PrismShapes.Control)
            .background(PrismColors.SurfaceElevated)
            .border(
                if (focused) 2.dp else 1.dp,
                if (focused) PrismColors.PureWhite else Color(0x26FFFFFF),
                PrismShapes.Control
            )
    ) {
        RequestArtwork(entry, loaded = art != null)
        when {
            art?.iconBitmap != null -> Image(
                bitmap = art.iconBitmap,
                contentDescription = entry.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
            entry.consolePlatform != null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                ConsolePlatformBadge(platform = entry.consolePlatform, size = 30.dp)
            }
            art?.heroBitmap != null -> Image(
                bitmap = art.heroBitmap,
                contentDescription = entry.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }
        if (!focused) Box(Modifier.fillMaxSize().background(Color(0x33000000)))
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
