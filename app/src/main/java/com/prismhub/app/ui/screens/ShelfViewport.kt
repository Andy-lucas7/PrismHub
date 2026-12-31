package com.prismhub.app.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.zIndex
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.constrain
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.GameInfoStore
import com.prismhub.app.data.GridCoverCache
import com.prismhub.app.data.ArtworkTable
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.data.rememberGridCover
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.components.PreloadAround
import com.prismhub.app.ui.components.RequestArtwork
import com.prismhub.app.ui.components.around
import com.prismhub.app.ui.components.gamePrimaryColor
import com.prismhub.app.ui.components.lateArtFade
import com.prismhub.app.ui.components.verticalSpine
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import kotlin.math.sin

private val CartShape = RoundedCornerShape(5.dp)

/**
 * "Estante": every game is a 3D case on a shelf. Unfocused games show their spine; the focused one
 * turns to show its cover, and swiping it up or down turns it to the back cover with the game info.
 */
@Composable
fun ShelfViewport(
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
    val hPad = if (isLandscape) 8.dp else 16.dp
    // Changing games (or leaving the shelf) puts the case back on its front
    LaunchedEffect(selected.id) { if (ShelfFlip.flippedId != selected.id) ShelfFlip.flippedId = null }
    DisposableEffect(Unit) { onDispose { ShelfFlip.flippedId = null } }
    BackHandler(enabled = ShelfFlip.flippedId == selected.id) { ShelfFlip.flippedId = null }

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
            val focusedW = faceW + spineW * CASE_DEPTH_X
            val sidePad = ((maxWidth - focusedW) / 2).coerceAtLeast(0.dp)
            val rowState = rememberLazyListState(initialFirstVisibleItemIndex = safeIndex)
            val currentIndex by rememberUpdatedState(safeIndex)
            val currentOnSelect by rememberUpdatedState(onSelectIndex)
            LaunchedEffect(safeIndex) { rowState.animateScrollToItem(safeIndex) }
            PreloadAround(items) {
                val shown = rowState.layoutInfo.visibleItemsInfo
                if (shown.isEmpty()) IntRange.EMPTY else shown.first().index..shown.last().index
            }
            // The neighbours' covers are ready before their cases turn to the front
            val appContext = LocalContext.current.applicationContext
            LaunchedEffect(safeIndex, items) {
                around(safeIndex..safeIndex, items.size, ahead = 2).forEach { GridCoverCache.preload(appContext, items[it]) }
            }
            // Finger drag: every spine-width the finger travels moves the selection one volume
            // (a quick flick moves several), so the volume in the middle is always the selected one.
            val density = LocalDensity.current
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
                    // Distance from the middle of the screen, read while drawing: the vanishing point
                    val fromCenter = remember(idx, rowState) {
                        {
                            val info = rowState.layoutInfo
                            info.visibleItemsInfo.firstOrNull { it.index == idx }?.let {
                                it.offset + it.size / 2f - (info.viewportStartOffset + info.viewportEndOffset) / 2f
                            } ?: 0f
                        }
                    }
                    Cartridge(
                        entry = item,
                        art = artworks[item.id],
                        focused = idx == safeIndex,
                        height = shelfH,
                        spineW = spineW,
                        faceW = faceW,
                        fromCenter = fromCenter,
                        cardBounds = cardBounds,
                        // The closer to the focused one, the more in front
                        modifier = Modifier.zIndex(-kotlin.math.abs(idx - safeIndex).toFloat()),
                        onClick = {
                            when {
                                idx != safeIndex -> onSelectIndex(idx)
                                // Reading the back cover: a tap only turns it around, never launches
                                ShelfFlip.flippedId == item.id -> ShelfFlip.flippedId = null
                                else -> onLaunch(item)
                            }
                        },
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
    fromCenter: () -> Float,
    cardBounds: MutableMap<String, Rect>,
    modifier: Modifier,
    onClick: () -> Unit,
    onLongClick: () -> Unit
) {
    val depthX = spineW * CASE_DEPTH_X
    val depthY = spineW * CASE_DEPTH_Y
    val focusedW = faceW + depthX
    // Read only in the layout and draw phases: opening a case does not recompose it on every frame
    val w = animateDpAsState(if (focused) focusedW else spineW, PrismMotion.TactileDpSpring, label = "CartW")
    val openWidth by rememberUpdatedState(focusedW)
    val closedWidth by rememberUpdatedState(spineW)
    val open = remember { { ((w.value - closedWidth) / (openWidth - closedWidth)).coerceIn(0f, 1f) } }
    val showsFront by remember { derivedStateOf { open() > 0.02f } }
    RequestArtwork(entry, loaded = art != null)
    val primary = gamePrimaryColor(entry, art)
    // Volumes on a real shelf are never all the same height
    val seed = entry.id.hashCode()
    val heightFactor = 0.8f + ((seed ushr 3) and 0xF) / 15f * 0.1f

    val flipped = focused && ShelfFlip.flippedId == entry.id
    val flip = remember(entry.id) { Animatable(if (flipped) 1f else 0f) }
    val reducedMotion = LocalContext.current.let { ctx -> remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) } }
    LaunchedEffect(flipped) {
        val to = if (flipped) 1f else 0f
        if (reducedMotion) flip.snapTo(to) else flip.animateTo(to, PrismMotion.ExpandFloatSpring)
    }
    val turning by remember(flip) { derivedStateOf { flip.value > 0.01f } }

    // Swiping the focused case up or down turns it along with the finger
    val scope = rememberCoroutineScope()
    var dragged by remember { mutableFloatStateOf(0f) }
    var dragFrom by remember { mutableStateOf(false) }
    val travel = with(LocalDensity.current) { (height * 0.45f).toPx() }
    val swipe = rememberDraggableState { delta ->
        dragged += delta
        val t = (kotlin.math.abs(dragged) / travel).coerceIn(0f, 1f)
        scope.launch { flip.snapTo(if (dragFrom) 1f - t else t) }
    }

    val density = LocalDensity.current
    val context = LocalContext.current
    LaunchedEffect(focused, entry.id, entry.title) {
        if (!focused) return@LaunchedEffect
        delay(250L) // only for the case the user stopped at, not every one passed on the way
        GameInfoStore.request(context, entry)
    }

    val geometry = remember { CaseGeometry() }
    // All faces read the same projection, computed once per frame while drawing
    fun quads(size: androidx.compose.ui.geometry.Size): CaseFaces = with(density) {
        val p = open()
        val h = size.height - depthY.toPx() * p
        geometry.faces(
            faceW.toPx(), h, spineW.toPx(), p, flip.value.coerceIn(0f, 1f),
            centerX = size.width / 2f + depthX.toPx() * p / 2f,
            centerY = h / 2f,
            vanishX = size.width / 2f - fromCenter(),
            vanishY = size.height - height.toPx() / 2f,
            camera = height.toPx() * 11f,
            radius = 5.dp.toPx()
        )
    }
    var itemSize by remember { mutableStateOf(androidx.compose.ui.geometry.Size.Zero) }
    fun quad(side: CaseSide): () -> FaceQuad? = { quads(itemSize).flat[side.ordinal] }
    val shadow = remember { android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG) }

    Box(
        modifier = modifier
            .layout { measurable, constraints ->
                val itemH = height * androidx.compose.ui.util.lerp(heightFactor, 1f, open())
                val placeable = measurable.measure(
                    constraints.constrain(Constraints.fixed(w.value.roundToPx().coerceAtLeast(0), itemH.roundToPx()))
                )
                layout(placeable.width, placeable.height) { placeable.place(0, 0) }
            }
            .onSizeChanged { itemSize = it.toSize() }
            .then(
                if (focused) Modifier.onGloballyPositioned { c ->
                    // The front cover, where the launch animation starts from
                    val r = c.boundsInRoot()
                    val front = with(density) { Rect(r.left + depthX.toPx(), r.top, r.right, r.bottom - depthY.toPx()) }
                    if (front.width > 12f && front.height > 12f) cardBounds[entry.id] = front
                } else Modifier
            )
            .combinedClickable(
                interactionSource = remember(entry.id) { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
                onLongClick = onLongClick
            )
            .draggable(
                state = swipe,
                orientation = Orientation.Vertical,
                enabled = focused,
                onDragStarted = { dragged = 0f; dragFrom = ShelfFlip.flippedId == entry.id },
                onDragStopped = {
                    // A quarter of the way completes the turn; less than that goes back
                    val done = kotlin.math.abs(dragged) / travel > 0.25f
                    val on = if (done) !dragFrom else dragFrom
                    ShelfFlip.flippedId = if (on) entry.id else null
                    flip.animateTo(if (on) 1f else 0f, PrismMotion.ExpandFloatSpring)
                }
            )
            .drawBehind {
                // Three layers, as on the PC: wide ambient, projected, and a thin contact line
                val p = open()
                val u = height.toPx() / 540f
                val lift = sin(Math.PI * flip.value.coerceIn(0f, 1f)).toFloat()
                drawIntoCanvas {
                    fun layer(slot: Int, left: Float, top: Float, right: Float, bottom: Float, round: Float, blur: Float, alpha: Float) {
                        shadow.color = android.graphics.Color.argb((255 * alpha).toInt(), 0, 0, 0)
                        shadow.maskFilter = geometry.blur(slot, blur * 0.8f)
                        it.nativeCanvas.drawRoundRect(left, top, right, bottom, round, round, shadow)
                    }
                    var dy = (18f + 22f * p + 10f * lift) * u
                    layer(0, 4f * u, 8f * u + dy, size.width - 4f * u, size.height - 2f * u + dy, 12f * u, (34f + 38f * p) * u, 0.34f + 0.12f * p)
                    dy = (8f + 6f * p) * u
                    layer(1, 4f * u, 8f * u + dy, size.width - 4f * u, size.height - 2f * u + dy, 10f * u, (12f + 8f * p) * u, 0.38f)
                    layer(2, -2f * u, size.height - 5f * u, size.width + 2f * u, size.height + 5f * u, 5f * u, 9f * u, 0.6f * (1f - 0.45f * lift))
                }
            }
    ) {
        // Each face keeps its natural size; the projection puts it in place
        fun natural(width: Dp, h: Dp) = Modifier
            .wrapContentSize(Alignment.TopStart, unbounded = true)
            .size(width, h)
        val frontH = height - depthY
        CaseBlur(art, primary, natural(faceW, spineW).caseFace(quad(CaseSide.TOP), 0.3f).keptFace())
        CaseBlur(art, primary, natural(faceW, spineW).caseFace(quad(CaseSide.BOTTOM), 0.3f).keptFace())
        CaseBlur(art, primary, natural(spineW, frontH).caseSide(CaseSide.RIGHT, { quads(itemSize) }, 0.3f).keptFace())
        // Seen edge-on from the shelf the back is just the blur; the info only when it turns
        if (turning) {
            CaseBack(entry, art, primary, frontH, natural(faceW, frontH).caseFace(quad(CaseSide.BACK)).keptFace())
        } else {
            CaseBlur(art, primary, natural(faceW, frontH).caseFace(quad(CaseSide.BACK), 0.3f).keptFace().clip(FaceShape))
        }
        VolumeSpine(
            entry = entry,
            art = art,
            base = primary,
            spineW = spineW,
            modifier = natural(spineW, height * heightFactor).caseSide(CaseSide.SPINE, { quads(itemSize) }).keptFace()
        )
        if (showsFront) {
            CartridgeFront(
                entry = entry,
                art = art,
                grid = rememberGridCover(entry, enabled = focused).value,
                shell = primary,
                modifier = natural(faceW, frontH).caseFace(quad(CaseSide.FRONT)).keptFace()
            )
        } else {
            CaseBlur(art, primary, natural(faceW, frontH).caseFace(quad(CaseSide.FRONT)).keptFace().clip(FaceShape))
        }
    }
}

/**
 * The content of a face, rendered once into a texture of its own and reused: while the shelf slides only
 * the projection changes, and a side that turns the corners draws it once per strip.
 */
private fun Modifier.keptFace(): Modifier = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }

/** The projection of one case, cached so the six faces share one computation per frame. */
private class CaseGeometry {
    private var key = FloatArray(0)
    private var faces = CaseFaces(emptyArray(), emptyList(), emptyList())
    private val radii = FloatArray(3)
    private val filters = arrayOfNulls<android.graphics.BlurMaskFilter>(3)

    fun faces(
        width: Float, height: Float, depth: Float, open: Float, flip: Float,
        centerX: Float, centerY: Float, vanishX: Float, vanishY: Float, camera: Float, radius: Float
    ): CaseFaces {
        // flip and vanishX are always read by the caller, so drawing stays subscribed to them
        val next = floatArrayOf(width, height, depth, open, flip, centerX, centerY, vanishX, vanishY, camera, radius)
        if (!next.contentEquals(key)) {
            key = next
            faces = projectCase(CasePose(width, height, depth, open, flip, centerX, centerY, vanishX, vanishY, camera, radius))
        }
        return faces
    }

    /** One cached filter per shadow layer: the radius only changes while the case opens. */
    fun blur(slot: Int, r: Float): android.graphics.BlurMaskFilter {
        filters[slot]?.let { if (radii[slot] == r) return it }
        radii[slot] = r
        return android.graphics.BlurMaskFilter(r, android.graphics.BlurMaskFilter.Blur.NORMAL).also { filters[slot] = it }
    }
}

/** The case art for spines and sides: the hero banner, or the blurred cover, or nothing (matte). */
private fun caseArt(art: EntryArtworkBundle?): androidx.compose.ui.graphics.ImageBitmap? =
    art?.heroBitmap?.takeIf { art.hasRealHeroArt } ?: art?.ambientBitmap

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
    val artFade = lateArtFade(img != null)
    Box(
        modifier = modifier
            .background(lerp(base, Color.Black, 0.6f))
    ) {
        if (img != null) {
            // The banner lies along the spine (turned 90°), its long side running the full height
            Spacer(Modifier.fillMaxSize().then(artFade).drawBehind { drawRotatedCover(img) })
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
