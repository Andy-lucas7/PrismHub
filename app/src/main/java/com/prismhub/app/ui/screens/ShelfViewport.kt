package com.prismhub.app.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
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
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Brush
import androidx.compose.material.icons.rounded.ChevronLeft
import androidx.compose.material.icons.rounded.ChevronRight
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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.components.GlassIconButton
import com.prismhub.app.ui.components.PrimaryPillButton
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.components.gamePrimaryColor
import com.prismhub.app.ui.components.gameSecondaryColor
import com.prismhub.app.ui.components.labelAccent
import com.prismhub.app.ui.components.readableOn
import com.prismhub.app.ui.components.verticalSpine
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion

private val SpineShape = RoundedCornerShape(5.dp)
private val CartShape = RoundedCornerShape(10.dp)

/**
 * "Estante": every game is a cartridge on a shelf. Unfocused games show their spine (logo or
 * name in the game's own colours); the focused one turns to show its front label.
 */
@Composable
fun ShelfViewport(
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

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(bottom = if (isLandscape) 10.dp else 16.dp)
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
        ) {
            val shelfH = (maxHeight - 12.dp).coerceIn(140.dp, 340.dp)
            val spineW = (shelfH * 0.17f).coerceIn(30.dp, 52.dp)
            val faceW = shelfH * 0.68f
            val sidePad = ((maxWidth - faceW) / 2).coerceAtLeast(0.dp)
            val rowState = rememberLazyListState(initialFirstVisibleItemIndex = safeIndex)
            LaunchedEffect(safeIndex) { rowState.animateScrollToItem(safeIndex) }

            LazyRow(
                state = rowState,
                contentPadding = PaddingValues(horizontal = sidePad),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxSize()
            ) {
                itemsIndexed(items, key = { _, it -> it.id }) { idx, item ->
                    Cartridge(
                        entry = item,
                        art = artworks[item.id],
                        focused = idx == safeIndex,
                        height = shelfH,
                        spineW = spineW,
                        faceW = faceW,
                        cardBounds = cardBounds,
                        onClick = { if (idx == safeIndex) onLaunch(item) else onSelectIndex(idx) },
                        onLongClick = {
                            onSelectIndex(idx)
                            onEditArtwork(item)
                        }
                    )
                }
            }
        }

        // Caption (reference: title, coloured original title, year)
        val art = artworks[selected.id]
        val accent = labelAccent(gamePrimaryColor(selected, art))
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = if (isLandscape) 8.dp else 16.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            GlassIconButton(
                MIcons.Rounded.ChevronLeft, "Anterior",
                onClick = { if (safeIndex > 0) onSelectIndex(safeIndex - 1) },
                size = 38.dp, hint = ControllerAction.MOVE_LEFT
            )
            AnimatedContent(
                targetState = selected,
                transitionSpec = { fadeIn(PrismMotion.baseTween()) togetherWith fadeOut(PrismMotion.fastTween()) },
                contentKey = { it.id },
                label = "ShelfCaption",
                modifier = Modifier.weight(1f)
            ) { e ->
                Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth()) {
                    Text(
                        e.title,
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontWeight = FontWeight.Medium,
                        fontSize = 22.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        textAlign = TextAlign.Center
                    )
                    Text(
                        entryOriginLabel(e).uppercase(),
                        color = accent,
                        fontFamily = PrismFonts.JetBrainsMono,
                        fontWeight = FontWeight.Medium,
                        fontSize = 10.sp,
                        letterSpacing = 1.sp
                    )
                    Text(
                        when (e.launchCount) {
                            0 -> "Nunca jogado"
                            1 -> "1 sessão · ${relativeTime(e.lastPlayedEpochMs)}"
                            else -> "${e.launchCount} sessões · ${relativeTime(e.lastPlayedEpochMs)}"
                        },
                        color = PrismColors.MutedZinc,
                        fontFamily = PrismFonts.Inter,
                        fontSize = 11.sp
                    )
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                if (isLandscape) {
                    GlassIconButton(
                        if (selected.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                        "Favoritar", onClick = { onToggleFavorite(selected) },
                        size = 38.dp, hint = ControllerAction.TOGGLE_FAVORITE, active = selected.isFavorite
                    )
                    GlassIconButton(MIcons.Rounded.Brush, "Arte", onClick = { onEditArtwork(selected) }, size = 38.dp, hint = ControllerAction.EDIT_STEAM_ARTWORK)
                    val needsInstall = !selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()
                    PrimaryPillButton(
                        label = if (needsInstall) "Instalar" else "Jogar",
                        icon = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
                        onClick = { onLaunch(selected) },
                        hint = ControllerAction.PRIMARY_LAUNCH
                    )
                }
                GlassIconButton(
                    MIcons.Rounded.ChevronRight, "Próximo",
                    onClick = { if (safeIndex < items.lastIndex) onSelectIndex(safeIndex + 1) },
                    size = 38.dp, hint = ControllerAction.MOVE_RIGHT
                )
            }
        }
        if (!isLandscape) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                verticalAlignment = Alignment.CenterVertically
            ) {
                GlassIconButton(
                    if (selected.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                    "Favoritar", onClick = { onToggleFavorite(selected) },
                    size = 42.dp, hint = ControllerAction.TOGGLE_FAVORITE, active = selected.isFavorite
                )
                val needsInstall = !selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()
                PrimaryPillButton(
                    label = if (needsInstall) "Instalar" else "Jogar",
                    icon = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
                    onClick = { onLaunch(selected) },
                    hint = ControllerAction.PRIMARY_LAUNCH
                )
                GlassIconButton(MIcons.Rounded.Brush, "Arte", onClick = { onEditArtwork(selected) }, size = 42.dp, hint = ControllerAction.EDIT_STEAM_ARTWORK)
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Cartridge(
    entry: HubEntry,
    art: EntryArtworkBundle?,
    focused: Boolean,
    height: Dp,
    spineW: Dp,
    faceW: Dp,
    cardBounds: MutableMap<String, Rect>,
    onClick: () -> Unit,
    onLongClick: () -> Unit
) {
    val w by animateDpAsState(if (focused) faceW + 14.dp else spineW, PrismMotion.TactileDpSpring, label = "CartW")
    val progress = ((w - spineW) / (faceW + 14.dp - spineW)).coerceIn(0f, 1f)
    val primary = gamePrimaryColor(entry, art)
    val secondary = gameSecondaryColor(entry, art)
    val shell = lerp(primary, Color.Black, 0.35f)

    Box(
        modifier = Modifier
            .width(w)
            .height(if (focused) height else height * 0.9f)
            .combinedClickable(
                interactionSource = remember(entry.id) { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
                onLongClick = onLongClick
            )
    ) {
        // Spine
        if (progress < 0.98f) {
            Box(
                modifier = Modifier
                    .fillMaxHeight()
                    .width(spineW)
                    .graphicsLayer { alpha = 1f - progress }
                    .shadow(6.dp, SpineShape)
                    .clip(SpineShape)
                    .background(Brush.horizontalGradient(listOf(lerp(shell, Color.White, 0.12f), shell, lerp(shell, Color.Black, 0.35f))))
            ) {
                SpineContent(entry, art, primary = shell, secondary = secondary, spineW = spineW)
            }
        }
        // Front (cartridge case with a stack of cases behind, like the reference)
        if (progress > 0.02f) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = progress }
            ) {
                listOf(12.dp to 0.55f, 6.dp to 0.35f).forEach { (dx, dark) ->
                    Box(
                        modifier = Modifier
                            .offset(x = dx)
                            .width(faceW)
                            .fillMaxHeight()
                            .padding(vertical = 4.dp)
                            .clip(CartShape)
                            .background(lerp(shell, Color.Black, dark))
                    )
                }
                CartridgeFront(
                    entry = entry,
                    art = art,
                    shell = shell,
                    modifier = Modifier
                        .width(faceW)
                        .fillMaxHeight()
                        .then(
                            if (focused) Modifier.onGloballyPositioned { c ->
                                val r = c.boundsInRoot()
                                if (r.width > 12f && r.height > 12f) cardBounds[entry.id] = r
                            } else Modifier
                        )
                )
            }
        }
    }
}

@Composable
private fun SpineContent(entry: HubEntry, art: EntryArtworkBundle?, primary: Color, secondary: Color, spineW: Dp) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        // Platform / origin mark at the top
        if (entry.consolePlatform != null) {
            ConsolePlatformBadge(platform = entry.consolePlatform, size = (spineW - 12.dp).coerceAtMost(26.dp))
        } else {
            Box(
                Modifier
                    .width(spineW - 14.dp)
                    .height(3.dp)
                    .clip(RoundedCornerShape(2.dp))
                    .background(readableOn(primary, secondary).copy(alpha = 0.7f))
            )
        }
        Spacer(Modifier.height(8.dp))
        // Logo or name, read bottom → top
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentAlignment = Alignment.Center
        ) {
            val logo = art?.logoBitmap
            if (logo != null) {
                Image(
                    bitmap = logo,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .verticalSpine()
                        .padding(horizontal = 6.dp)
                        .height(spineW - 12.dp)
                )
            } else {
                Text(
                    text = entry.title,
                    color = readableOn(primary, secondary),
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.Bold,
                    fontSize = with(LocalDensity.current) { (spineW * 0.42f).toSp() },
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.verticalSpine()
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        // App icon at the bottom (publisher-logo spot)
        val icon = art?.iconBitmap
        if (icon != null) {
            Image(
                bitmap = icon,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .size((spineW - 12.dp).coerceAtMost(28.dp))
                    .clip(RoundedCornerShape(6.dp))
            )
        }
    }
}

@Composable
private fun CartridgeFront(entry: HubEntry, art: EntryArtworkBundle?, shell: Color, modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .shadow(18.dp, CartShape, spotColor = shell)
            .clip(CartShape)
            .background(Brush.verticalGradient(listOf(lerp(shell, Color.White, 0.1f), shell)))
            .border(1.dp, Color(0x33FFFFFF), CartShape)
    ) {
        Column(modifier = Modifier.fillMaxSize().padding(8.dp)) {
            // Grip ridges
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 18.dp, vertical = 2.dp),
                verticalArrangement = Arrangement.spacedBy(3.dp)
            ) {
                repeat(3) {
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .height(2.dp)
                            .clip(RoundedCornerShape(1.dp))
                            .background(Color(0x33000000))
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
            // Label: the game's art + logo
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .clip(RoundedCornerShape(7.dp))
                    .background(PrismColors.SurfaceElevated)
            ) {
                when {
                    art?.hasRealHeroArt == true && art.heroBitmap != null -> Image(
                        bitmap = art.heroBitmap,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                    entry.consolePlatform != null -> ProceduralConsoleBackdrop(platform = entry.consolePlatform)
                    art?.iconBitmap != null -> Image(
                        bitmap = art.iconBitmap,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize().graphicsLayer { alpha = 0.9f }
                    )
                    art?.heroBitmap != null -> Image(
                        bitmap = art.heroBitmap,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                }
                Box(
                    Modifier
                        .fillMaxSize()
                        .background(Brush.verticalGradient(0.5f to Color.Transparent, 1f to Color(0xD9000000)))
                )
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(10.dp),
                    contentAlignment = Alignment.Center
                ) {
                    val logo = art?.logoBitmap
                    if (logo != null) {
                        Image(
                            bitmap = logo,
                            contentDescription = entry.title,
                            contentScale = ContentScale.Fit,
                            modifier = Modifier
                                .fillMaxWidth(0.86f)
                                .height(56.dp)
                        )
                    } else {
                        Text(
                            entry.title,
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = 18.sp,
                            maxLines = 2,
                            textAlign = TextAlign.Center,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
                entry.consolePlatform?.let {
                    ConsolePlatformBadge(platform = it, size = 22.dp, modifier = Modifier.align(Alignment.TopStart).padding(8.dp))
                }
            }
        }
    }
}
