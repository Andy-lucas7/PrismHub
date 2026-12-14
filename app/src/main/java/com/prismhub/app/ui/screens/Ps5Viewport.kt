package com.prismhub.app.ui.screens

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Brush
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.theme.BlurRevealText
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.pressScale
import com.prismhub.app.ui.theme.prismFocusBorder

/**
 * PS5-style Dashboard:
 * - Top squircle strip of games/apps with elastic selection frame.
 * - Full-bleed Hero stage displaying ONLY Background + Logo/Name (never app icon on the hero).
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
    val rowState = rememberLazyListState()

    LaunchedEffect(safeIndex) {
        rowState.animateScrollToItem(safeIndex)
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .onGloballyPositioned { coords ->
                val r = coords.boundsInRoot()
                if (r.width > 12f && r.height > 12f) cardBounds[selected.id] = r
            }
    ) {
        // 1. Full-Bleed Hero Background Stage
        Crossfade(
            targetState = selected.id,
            animationSpec = tween(durationMillis = PrismMotion.Duration.SLOW, easing = PrismMotion.Easing.Decelerate),
            label = "Ps5HeroBackground"
        ) { targetId ->
            val item = items.firstOrNull { it.id == targetId } ?: selected
            val art = artworks[targetId]
            Box(modifier = Modifier.fillMaxSize()) {
                if (art?.heroBitmap != null) {
                    Image(
                        bitmap = art.heroBitmap,
                        contentDescription = item.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                } else if (item.consolePlatform != null) {
                    ProceduralConsoleBackdrop(platform = item.consolePlatform)
                } else {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(
                                Brush.radialGradient(
                                    colors = listOf(
                                        Color(item.primaryColorArgb).copy(alpha = 0.42f),
                                        PrismColors.PureBlack
                                    )
                                )
                            )
                    )
                }
            }
        }

        // Optical Scrims for cinematic contrast
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color(0x9E000000),
                        0.28f to Color(0x28000000),
                        0.66f to Color(0x9A000000),
                        1.0f to Color(0xEE000000)
                    )
                )
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        0.0f to Color(0xCC000000),
                        0.55f to Color(0x40000000),
                        1.0f to Color.Transparent
                    )
                )
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = if (isLandscape) 26.dp else 18.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.SpaceBetween
        ) {
            // 2. Top Media Strip (PS5 Selector Row)
            LazyRow(
                state = rowState,
                contentPadding = PaddingValues(vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth()
            ) {
                itemsIndexed(items, key = { _, it -> it.id }) { idx, item ->
                    val focused = idx == safeIndex
                    val art = artworks[item.id]
                    val tileSize by animateDpAsState(
                        targetValue = if (focused) (if (isLandscape) 72.dp else 68.dp) else (if (isLandscape) 52.dp else 48.dp),
                        animationSpec = PrismMotion.TactileDpSpring,
                        label = "Ps5TileSize"
                    )
                    val tileCorner = if (focused) 18.dp else 14.dp
                    val tileShape = RoundedCornerShape(tileCorner)

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(tileSize)
                                .shadow(if (focused) 16.dp else 6.dp, tileShape, ambientColor = Color.Black, spotColor = Color.Black)
                                .clip(tileShape)
                                .background(PrismColors.CarbonBlack)
                                .prismFocusBorder(focused = focused, shape = tileShape)
                                .clickable {
                                    if (focused) onLaunch(item) else onSelectIndex(idx)
                                },
                            contentAlignment = Alignment.Center
                        ) {
                            val thumb = art?.heroBitmap ?: art?.iconBitmap
                            if (thumb != null) {
                                Image(
                                    bitmap = thumb,
                                    contentDescription = item.title,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.fillMaxSize()
                                )
                            } else {
                                Icon(
                                    MIcons.Rounded.SportsEsports,
                                    contentDescription = null,
                                    tint = PrismColors.PureWhite,
                                    modifier = Modifier.size(22.dp)
                                )
                            }
                        }
                        if (focused && isLandscape) {
                            Text(
                                text = item.title,
                                color = PrismColors.PureWhite,
                                fontFamily = PrismFonts.Outfit,
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 14.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.width(150.dp)
                            )
                        }
                    }
                }
            }

            // 3. Lower-Left Showcase: ONLY Game Logo (or Name) + Background + Actions
            Column(
                modifier = Modifier
                    .fillMaxWidth(if (isLandscape) 0.62f else 0.96f)
                    .padding(bottom = if (isLandscape) 18.dp else 14.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                // Badges row
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    val originText = when {
                        selected.consolePlatform != null -> selected.consolePlatform.displayName.uppercase()
                        selected.sourceOrigin == SourceOrigin.OFFICIAL_STORE -> "LOJA OFICIAL"
                        selected.sourceOrigin == SourceOrigin.RECOMP_PORT_APK -> "PORT · RECOMP APK"
                        else -> selected.section.label.uppercase()
                    }
                    Box(
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(Color(0x88141418))
                            .border(1.dp, PrismColors.GlassBorderStrong, CircleShape)
                            .padding(horizontal = 10.dp, vertical = 4.dp)
                    ) {
                        Text(
                            text = originText,
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.JetBrainsMono,
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Medium
                        )
                    }

                    if (!selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()) {
                        Box(
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(Color(0x44FFFFFF))
                                .padding(horizontal = 10.dp, vertical = 4.dp)
                        ) {
                            Text(
                                text = "APK EXTERNO",
                                color = PrismColors.PureWhite,
                                fontFamily = PrismFonts.JetBrainsMono,
                                fontSize = 10.sp
                            )
                        }
                    }
                }

                // Transparent Game Logo (Steam-style) OR Large Clean Outfit Display Title
                if (selectedArt?.logoBitmap != null) {
                    Image(
                        bitmap = selectedArt.logoBitmap,
                        contentDescription = selected.title,
                        contentScale = ContentScale.Fit,
                        alignment = Alignment.BottomStart,
                        modifier = Modifier
                            .fillMaxWidth(if (isLandscape) 0.72f else 0.88f)
                            .heightIn(max = if (isLandscape) 128.dp else 110.dp)
                            .graphicsLayer {
                                val s = selected.logoScale.coerceIn(0.6f, 1.5f)
                                scaleX = s
                                scaleY = s
                            }
                    )
                } else {
                    BlurRevealText(
                        text = selected.title,
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontSize = if (isLandscape) 40.sp else 32.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.8).sp,
                        maxLines = 2
                    )
                }

                // Subtitle / APK path or launch stats
                val metaLine = when {
                    selected.launchCount > 0 -> "Iniciado ${selected.launchCount}x no PrismHub"
                    !selected.apkPathOrUri.isNullOrBlank() -> selected.apkPathOrUri.substringAfterLast('/')
                    !selected.packageName.isNullOrBlank() -> selected.packageName
                    else -> "Pronto para jogar"
                }
                Text(
                    text = metaLine,
                    color = PrismColors.MutedZinc,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = TextStyle(shadow = Shadow(Color.Black, Offset(0f, 1f), 6f))
                )

                // Action Row
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    val playInter = remember { MutableInteractionSource() }
                    val needsInstall = !selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()
                    Row(
                        modifier = Modifier
                            .pressScale(playInter)
                            .shadow(16.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black)
                            .clip(CircleShape)
                            .background(PrismColors.PureWhite)
                            .clickable(interactionSource = playInter, indication = null) { onLaunch(selected) }
                            .padding(horizontal = 24.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Icon(
                            imageVector = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
                            contentDescription = null,
                            tint = PrismColors.PureBlack,
                            modifier = Modifier.size(20.dp)
                        )
                        Text(
                            text = if (needsInstall) "Instalar APK" else "Jogar",
                            color = PrismColors.PureBlack,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp
                        )
                    }

                    val artInter = remember { MutableInteractionSource() }
                    Row(
                        modifier = Modifier
                            .pressScale(artInter)
                            .clip(CircleShape)
                            .background(Color(0x88181820))
                            .border(1.dp, PrismColors.GlassBorderStrong, CircleShape)
                            .clickable(interactionSource = artInter, indication = null) { onEditArtwork(selected) }
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(MIcons.Rounded.Brush, null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
                        Text(
                            text = "Arte Steam",
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Inter,
                            fontWeight = FontWeight.Medium,
                            fontSize = 13.sp
                        )
                    }

                    val favInter = remember { MutableInteractionSource() }
                    Box(
                        modifier = Modifier
                            .size(44.dp)
                            .pressScale(favInter)
                            .clip(CircleShape)
                            .background(Color(0x88181820))
                            .border(1.dp, PrismColors.GlassBorder, CircleShape)
                            .clickable(interactionSource = favInter, indication = null) { onToggleFavorite(selected) },
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(
                            imageVector = if (selected.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                            contentDescription = "Favorito",
                            tint = PrismColors.PureWhite,
                            modifier = Modifier.size(19.dp)
                        )
                    }
                }
            }
        }
    }
}
