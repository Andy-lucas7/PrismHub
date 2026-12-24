package com.prismhub.app.ui.screens

import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.foundation.Canvas
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.luminance
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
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
import androidx.compose.material.icons.rounded.MoreHoriz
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
import com.prismhub.app.data.rememberGridCover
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
    val hPad = if (isLandscape) 8.dp else 16.dp

    Column(modifier = Modifier.fillMaxSize().padding(bottom = 6.dp)) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
        ) {
            // The shelf takes all the height there is
            val shelfH = (maxHeight - 8.dp).coerceAtLeast(140.dp)
            val faceW = (shelfH * 0.72f).coerceAtMost(maxWidth * 0.62f)
            val spineW = (shelfH * 0.15f).coerceIn(30.dp, 64.dp)
            val focusedW = faceW + 16.dp
            val sidePad = ((maxWidth - focusedW) / 2).coerceAtLeast(0.dp)
            val rowState = rememberLazyListState(initialFirstVisibleItemIndex = safeIndex)
            val currentIndex by rememberUpdatedState(safeIndex)
            val currentOnSelect by rememberUpdatedState(onSelectIndex)
            LaunchedEffect(safeIndex) { rowState.animateScrollToItem(safeIndex) }
            // Finger drag: every spine-width the finger travels moves the selection one volume
            // (a quick flick moves several), so the volume in the middle is always the selected one.
            val density = androidx.compose.ui.platform.LocalDensity.current
            val stepPx = with(density) { (spineW + 6.dp).toPx() }
            val count = items.size
            val dragModifier = Modifier.pointerInput(count, stepPx) {
                var acc = 0f
                var target = 0
                val tracker = androidx.compose.ui.input.pointer.util.VelocityTracker()
                detectHorizontalDragGestures(
                    onDragStart = { acc = 0f; target = currentIndex; tracker.resetTracking() },
                    onDragEnd = {
                        val v = tracker.calculateVelocity().x
                        val extra = (-v / 2200f).toInt().coerceIn(-6, 6)
                        val next = (target + extra).coerceIn(0, count - 1)
                        if (next != target) { target = next; currentOnSelect(next) }
                    },
                    onDragCancel = { acc = 0f }
                ) { change, dx ->
                    change.consume()
                    tracker.addPosition(change.uptimeMillis, change.position)
                    acc -= dx
                    while (acc >= stepPx && target < count - 1) { acc -= stepPx; target++; currentOnSelect(target) }
                    while (acc <= -stepPx && target > 0) { acc += stepPx; target--; currentOnSelect(target) }
                    if (target == 0 || target == count - 1) acc = acc.coerceIn(-stepPx, stepPx)
                }
            }

            LazyRow(
                state = rowState,
                userScrollEnabled = false,
                contentPadding = PaddingValues(horizontal = sidePad),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.Bottom,
                modifier = Modifier.fillMaxSize().then(dragModifier)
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
        LayoutActionBar(
            entry = selected,
            artworks = artworks,
            onLaunch = onLaunch,
            onEditArtwork = onEditArtwork,
            onToggleFavorite = onToggleFavorite,
            position = "${safeIndex + 1}/${items.size}",
            showPlatform = false, // the box already shows it
            modifier = Modifier.padding(horizontal = hPad)
        )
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
    val sideW = 14.dp
    val focusedW = faceW + sideW + 2.dp
    val w by animateDpAsState(if (focused) focusedW else spineW, PrismMotion.TactileDpSpring, label = "CartW")
    val progress = ((w - spineW) / (focusedW - spineW)).coerceIn(0f, 1f)
    val primary = gamePrimaryColor(entry, art)
    // Volumes on a real shelf are never all the same height
    val seed = entry.id.hashCode()
    val heightFactor = 0.8f + ((seed ushr 3) and 0xF) / 15f * 0.1f

    Box(
        modifier = Modifier
            .width(w)
            .height(height * androidx.compose.ui.util.lerp(heightFactor, 1f, progress))
            .combinedClickable(
                interactionSource = remember(entry.id) { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
                onLongClick = onLongClick
            )
    ) {
        if (progress < 0.98f) {
            VolumeSpine(
                entry = entry,
                art = art,
                base = primary,
                spineW = spineW,
                modifier = Modifier
                    .fillMaxHeight()
                    .width(spineW)
                    .graphicsLayer { alpha = 1f - progress }
            )
        }
        if (progress > 0.02f) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = progress }
            ) {
                CartridgeFront(
                    entry = entry,
                    art = art,
                    grid = rememberGridCover(entry, enabled = focused).value,
                    shell = primary,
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
                // The volume's side in perspective: you see its thickness, like a book turned to you
                VolumeSide(
                    base = primary,
                    art = art,
                    modifier = Modifier
                        .align(Alignment.CenterEnd)
                        .width(sideW + 2.dp)
                        .fillMaxHeight()
                )
            }
        }
    }
}

/** The case art for spines and sides: the hero banner, or the blurred cover, or nothing (matte). */
private fun caseArt(art: EntryArtworkBundle?): androidx.compose.ui.graphics.ImageBitmap? =
    art?.heroBitmap?.takeIf { art.hasRealHeroArt } ?: art?.ambientBitmap

/**
 * Perspective side of the focused case: a trapezoid receding to the right, printed with the
 * game's hero art like the spine (cropped to a vertical strip), shaded as it turns away.
 */
@Composable
private fun VolumeSide(base: Color, art: EntryArtworkBundle?, modifier: Modifier) {
    val img = caseArt(art)
    Spacer(
        modifier = modifier.drawWithCache {
            val w = size.width
            val h = size.height
            val inset = h * 0.025f
            val path = Path().apply {
                moveTo(0f, 6f)
                lineTo(w, inset + 6f)
                lineTo(w, h - inset - 6f)
                lineTo(0f, h - 6f)
                close()
            }
            val shade = Brush.horizontalGradient(listOf(Color.Black.copy(alpha = 0.35f), Color.Black.copy(alpha = 0.7f)))
            val matte = lerp(base, Color.Black, 0.55f)
            onDrawBehind {
                clipPath(path) {
                    if (img != null) {
                        drawRotatedCover(img)
                    } else {
                        drawRect(matte)
                    }
                    drawRect(shade)
                }
                drawLine(Color(0x40FFFFFF), Offset(0.5f, 6f), Offset(0.5f, h - 6f), strokeWidth = 1f)
            }
        }
    )
}

/**
 * The spine of a game case: the game's hero art (character art on a dark background) cropped
 * to fill it, with the icon at the top and the logo running along its length, readable sideways.
 * Without hero art it uses the blurred cover, or a dark matte. Only already-decoded bitmaps.
 */
@Composable
private fun VolumeSpine(
    entry: HubEntry,
    art: EntryArtworkBundle?,
    base: Color,
    spineW: Dp,
    modifier: Modifier
) {
    val img = caseArt(art)
    Box(
        modifier = modifier
            .shadow(8.dp, SpineShape, spotColor = Color.Black)
            .clip(SpineShape)
            .background(lerp(base, Color.Black, 0.6f))
    ) {
        if (img != null) {
            // The banner lies along the spine (turned 90°), its long side running the full height
            Spacer(Modifier.fillMaxSize().drawBehind { drawRotatedCover(img) })
        }
        // Plastic case: rounded-edge shading, and darker ends so the icon and logo read
        Box(
            Modifier
                .fillMaxSize()
                .background(SpineEdgeShade)
        )
        Box(
            Modifier
                .fillMaxSize()
                .background(SpineEndShade)
        )
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(top = 10.dp, bottom = 12.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            val iconSize = (spineW - 14.dp).coerceIn(16.dp, 30.dp)
            val icon = art?.iconBitmap
            when {
                icon != null -> Image(
                    bitmap = icon,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .size(iconSize)
                        .clip(RoundedCornerShape(iconSize * 0.24f))
                )
                entry.consolePlatform != null -> ConsolePlatformBadge(platform = entry.consolePlatform, size = iconSize.coerceAtMost(24.dp))
            }
            Spacer(Modifier.height(8.dp))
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
                            .padding(horizontal = 4.dp)
                            .height(spineW - 14.dp)
                    )
                } else {
                    Text(
                        text = entry.title,
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontWeight = FontWeight.Bold,
                        fontSize = with(LocalDensity.current) { (spineW * 0.4f).toSp() },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.verticalSpine()
                    )
                }
            }
        }
    }
}

/**
 * Draws [img] turned 90° counter-clockwise so its long side runs along the height (a case
 * spine), the same way as the logo/title on the spine, scaled to cover the whole area and centred.
 */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawRotatedCover(img: androidx.compose.ui.graphics.ImageBitmap) {
    val iw = img.width.toFloat().coerceAtLeast(1f)
    val ih = img.height.toFloat().coerceAtLeast(1f)
    // Turned, the image is ih wide and iw tall
    val scale = maxOf(size.width / ih, size.height / iw)
    val dw = iw * scale
    val dh = ih * scale
    val c = center
    rotate(-90f, pivot = c) {
        drawImage(
            img,
            dstOffset = androidx.compose.ui.unit.IntOffset((c.x - dw / 2f).toInt(), (c.y - dh / 2f).toInt()),
            dstSize = androidx.compose.ui.unit.IntSize(dw.toInt() + 1, dh.toInt() + 1)
        )
    }
}

private val SpineEdgeShade = Brush.horizontalGradient(
    0.0f to Color(0x99000000),
    0.16f to Color(0x26000000),
    0.38f to Color(0x14FFFFFF),
    0.72f to Color(0x33000000),
    1.0f to Color(0xA6000000)
)
private val SpineEndShade = Brush.verticalGradient(
    0.0f to Color(0x8C000000),
    0.22f to Color(0x1A000000),
    0.7f to Color(0x1A000000),
    1.0f to Color(0x99000000)
)

@Composable
private fun CartridgeFront(
    entry: HubEntry,
    art: EntryArtworkBundle?,
    grid: com.prismhub.app.data.GridCover?,
    shell: Color,
    modifier: Modifier = Modifier
) {
    Box(
        modifier = modifier
            .shadow(22.dp, CartShape, spotColor = Color.Black)
            .clip(CartShape)
            .background(PrismColors.SurfaceElevated)
    ) {
        // Logo on top: always on a composed cover; on a grid cover only when the cover is clean
        // (no logo printed on it), unless the user chose otherwise in the editor
        val showLogo = grid == null || (entry.gridLogoOverlay ?: !grid.hasLogo)
        // Front of the case: the game's vertical grid cover (its logo is printed on it);
        // until it loads, or when the game has none, the key art with the logo on top. No icon.
        when {
            grid != null -> Image(
                bitmap = grid.bitmap,
                contentDescription = entry.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
            // No grid cover for this game: a 2:3 cover composed from its blurred art with the
            // logo in the middle (never the wide hero stretched into a portrait box)
            entry.consolePlatform != null -> ProceduralConsoleBackdrop(platform = entry.consolePlatform)
            art != null -> Image(
                bitmap = art.ambientBitmap,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
            else -> Box(
                Modifier
                    .fillMaxSize()
                    .background(Brush.verticalGradient(listOf(lerp(shell, Color.White, 0.15f), lerp(shell, Color.Black, 0.5f))))
            )
        }
        // Soft vignette behind the centred logo of a composed cover
        if (grid == null) {
            Box(
                Modifier
                    .fillMaxSize()
                    .background(Brush.radialGradient(listOf(Color(0x66000000), Color(0x22000000))))
            )
        } else if (showLogo) {
            Box(
                Modifier
                    .fillMaxSize()
                    .background(Brush.verticalGradient(0.6f to Color.Transparent, 1f to Color(0xCC000000)))
            )
        }
        Box(
            Modifier
                .fillMaxSize()
                .background(Brush.linearGradient(listOf(Color(0x2EFFFFFF), Color.Transparent), end = androidx.compose.ui.geometry.Offset(400f, 400f)))
        )
        // Case hinge on the left edge
        Box(
            Modifier
                .fillMaxHeight()
                .width(7.dp)
                .background(Brush.horizontalGradient(listOf(Color(0x66000000), Color(0x22FFFFFF), Color.Transparent)))
        )
        if (showLogo) Box(
            modifier = Modifier
                .align(if (grid == null) Alignment.Center else Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(horizontal = 18.dp, vertical = 14.dp),
            contentAlignment = Alignment.Center
        ) {
            val logo = art?.logoBitmap
            if (logo != null) {
                Image(
                    bitmap = logo,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .fillMaxWidth(0.9f)
                        .height(72.dp)
                )
            } else {
                Text(
                    entry.title,
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.Bold,
                    fontSize = 22.sp,
                    maxLines = 2,
                    textAlign = TextAlign.Center,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        entry.consolePlatform?.let {
            ConsolePlatformBadge(platform = it, size = 24.dp, modifier = Modifier.align(Alignment.TopStart).padding(12.dp))
        }
        Box(Modifier.fillMaxSize().border(1.dp, Color(0x33FFFFFF), CartShape))
    }
}
