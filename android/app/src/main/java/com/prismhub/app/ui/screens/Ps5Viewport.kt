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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.focus.FocusRequester
import com.prismhub.app.ui.components.RequestArtwork
import com.prismhub.app.ui.theme.LocalPrismBackdrop
import com.prismhub.app.ui.theme.prismBackdropSource
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.rememberPrismBackdrop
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
 * PS5 Media Bar style for 21:9 screens:
 * - Compact top selector row (`6.dp` architectural corners, `1.5.dp` white focus border).
 * - Full-bleed Hero stage showing ONLY Background + Logo/Name (zero app icon clutter).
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
    onToggleFavorite: (HubEntry) -> Unit,
    actionsFocusRequester: FocusRequester? = null,
    actionsZoneModifier: Modifier = Modifier
) {
    if (items.isEmpty()) return
    val heroBackdrop = rememberPrismBackdrop()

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
        // Hero art + vignettes are the backdrop that the glass action buttons blur.
        Box(modifier = Modifier.fillMaxSize().prismBackdropSource(heroBackdrop)) {
        Crossfade(
            targetState = selected.id,
            animationSpec = tween(durationMillis = PrismMotion.Duration.SLOW, easing = PrismMotion.Easing.Decelerate),
            label = "Ps5HeroBackground"
        ) { targetId ->
            val item = items.firstOrNull { it.id == targetId } ?: selected
            val art = artworks[targetId]
            Box(modifier = Modifier.fillMaxSize()) {
                if (art?.hasRealHeroArt == true && art.heroBitmap != null) {
                    Image(
                        bitmap = art.heroBitmap,
                        contentDescription = item.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                } else if (item.consolePlatform != null) {
                    ProceduralConsoleBackdrop(platform = item.consolePlatform)
                } else if (art?.heroBitmap != null) {
                    Image(
                        bitmap = art.heroBitmap,
                        contentDescription = item.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                } else {
                    Box(modifier = Modifier.fillMaxSize().background(PrismColors.MatteCarbon))
                }
            }
        }

        // Smooth Matte Vignettes
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color(0x9E0B0C0E),
                        0.28f to Color(0x1E0B0C0E),
                        0.64f to Color(0x9E0B0C0E),
                        1.0f to Color(0xF50B0C0E)
                    )
                )
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        0.0f to Color(0xC80B0C0E),
                        0.55f to Color(0x380B0C0E),
                        1.0f to Color.Transparent
                    )
                )
        )
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = if (isLandscape) 24.dp else 20.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.SpaceBetween
        ) {
            LazyRow(
                state = rowState,
                contentPadding = PaddingValues(vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth()
            ) {
                itemsIndexed(items, key = { _, it -> it.id }) { idx, item ->
                    val focused = idx == safeIndex
                    val art = artworks[item.id]
                    RequestArtwork(item, loaded = art != null)
                    val tileSize by animateDpAsState(
                        targetValue = if (focused) (if (isLandscape) 56.dp else 54.dp) else 44.dp,
                        animationSpec = PrismMotion.TactileDpSpring,
                        label = "Ps5TileSize"
                    )
                    val tileShape = RoundedCornerShape(6.dp)

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(tileSize)
                                .shadow(if (focused) 14.dp else 4.dp, tileShape, ambientColor = Color.Black, spotColor = Color.Black)
                                .clip(tileShape)
                                .background(PrismColors.CarbonBlack)
                                .prismFocusBorder(focused = focused, shape = tileShape)
                                .clickable {
                                    if (focused) onLaunch(item) else onSelectIndex(idx)
                                },
                            contentAlignment = Alignment.Center
                        ) {
                            val thumb = if (art?.hasRealHeroArt == true) art.heroBitmap else (art?.iconBitmap ?: art?.heroBitmap)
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
                                    modifier = Modifier.size(20.dp)
                                )
                            }
                        }
                        if (focused && isLandscape) {
                            Text(
                                text = item.title,
                                color = PrismColors.OffWhite,
                                fontFamily = PrismFonts.Outfit,
                                fontWeight = FontWeight.Medium,
                                fontSize = 13.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.width(140.dp)
                            )
                        }
                    }
                }
            }

            // Lower-Left Showcase: ONLY Game Logo (or Name) + Background + Clean Actions
            Column(
                modifier = Modifier
                    .fillMaxWidth(if (isLandscape) 0.58f else 0.96f)
                    .padding(bottom = if (isLandscape) 14.dp else 20.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                val originText = when {
                    selected.consolePlatform != null -> selected.consolePlatform.displayName.uppercase()
                    selected.sourceOrigin == SourceOrigin.OFFICIAL_STORE -> "LOJA OFICIAL"
                    selected.sourceOrigin == SourceOrigin.RECOMP_PORT_APK -> "PORT · RECOMP APK"
                    else -> selected.section.label.uppercase()
                }
                Text(
                    text = originText,
                    color = PrismColors.MutedZinc,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 10.sp
                )

                if (selectedArt?.logoBitmap != null) {
                    Image(
                        bitmap = selectedArt.logoBitmap,
                        contentDescription = selected.title,
                        contentScale = ContentScale.Fit,
                        alignment = Alignment.BottomStart,
                        modifier = Modifier
                            .fillMaxWidth(if (isLandscape) 0.72f else 0.86f)
                            .heightIn(max = if (isLandscape) 108.dp else 98.dp)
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
                        fontSize = if (isLandscape) 34.sp else 30.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.6).sp,
                        maxLines = 2
                    )
                }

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
                    fontSize = 10.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = TextStyle(shadow = Shadow(Color.Black, Offset(0f, 1f), 6f))
                )

                CompositionLocalProvider(LocalPrismBackdrop provides heroBackdrop) {
                Row(
                    modifier = actionsZoneModifier,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    val needsInstall = !selected.isInstalled && !selected.apkPathOrUri.isNullOrBlank()
                    Row(
                        modifier = Modifier
                            .prismButton(
                                onClick = { onLaunch(selected) },
                                shape = RoundedCornerShape(10.dp),
                                selected = true,
                                focusRequester = actionsFocusRequester
                            )
                            .padding(horizontal = 22.dp, vertical = 10.dp),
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

                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .prismButton(onClick = { onEditArtwork(selected) }, shape = RoundedCornerShape(10.dp)),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(MIcons.Rounded.Brush, "Personalizar Arte", tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
                    }

                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .prismButton(onClick = { onToggleFavorite(selected) }, shape = RoundedCornerShape(10.dp)),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(
                            imageVector = if (selected.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                            contentDescription = "Favorito",
                            tint = PrismColors.PureWhite,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                }
                }
            }
        }
    }
}
