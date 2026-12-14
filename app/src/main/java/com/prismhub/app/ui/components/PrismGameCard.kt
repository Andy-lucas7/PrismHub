package com.prismhub.app.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.CardDisplayPolicy
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.prismFocusBorder
import com.prismhub.app.ui.theme.prismSpotlight

/**
 * Editorial Steam/PS5-inspired Prism game card:
 * - Sharp 6dp architectural corners + crisp 1.5dp PureWhite border when focused.
 * - Zero top-corner pill clutter.
 * - GRID: Background + Logo/Name + crisp 24dp App Icon.
 * - CAROUSEL / PS5: Background + Logo (or stylized Name) ONLY.
 */
@Composable
fun PrismGameCard(
    entry: HubEntry,
    artwork: EntryArtworkBundle?,
    layoutMode: HubLayoutMode,
    isFocused: Boolean,
    cornerDp: Dp = 6.dp,
    compactTile: Boolean = false,
    modifier: Modifier = Modifier,
    overlayContent: @Composable BoxScope.() -> Unit = {}
) {
    val shape = RoundedCornerShape(cornerDp)
    val showIcon = CardDisplayPolicy.shouldShowIconOnCard(layoutMode)
    val heroBmp: ImageBitmap? = artwork?.heroBitmap
    val logoBmp: ImageBitmap? = artwork?.logoBitmap
    val iconBmp: ImageBitmap? = artwork?.iconBitmap
    val hasRealHero = artwork?.hasRealHeroArt == true

    Box(
        modifier = modifier
            .shadow(if (isFocused) 18.dp else 6.dp, shape, ambientColor = Color.Black, spotColor = Color.Black)
            .clip(shape)
            .background(PrismColors.CarbonBlack)
            .prismSpotlight(color = Color(0x0EFFFFFF))
            .prismFocusBorder(focused = isFocused, shape = shape)
    ) {
        // 1. Background Layer
        if (heroBmp != null) {
            Image(
                bitmap = heroBmp,
                contentDescription = entry.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        } else if (entry.consolePlatform != null) {
            ProceduralConsoleBackdrop(platform = entry.consolePlatform)
        }

        // If no real cover art was resolved yet, show crisp centered app icon cleanly over the dark matte gradient
        if (!hasRealHero && !showIcon && iconBmp != null) {
            Image(
                bitmap = iconBmp,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .align(Alignment.Center)
                    .padding(bottom = if (compactTile) 16.dp else 28.dp)
                    .size(if (compactTile) 44.dp else 64.dp)
                    .clip(RoundedCornerShape(14.dp))
            )
        }

        // 2. Optical Bottom Vignette (only lower 48%, preserving vibrant upper key art)
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.Transparent,
                        0.50f to Color.Transparent,
                        0.78f to Color(0xA6000000),
                        1.0f to Color(0xEB000000)
                    )
                )
        )

        // 3. Logo / Title / Grid Icon
        if (showIcon) {
            // GRID mode: Background + centered-lower Logo (if present) + crisp App Icon + Name at bottom-left
            if (logoBmp != null) {
                Image(
                    bitmap = logoBmp,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Fit,
                    alignment = Alignment.BottomCenter,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth(0.74f)
                        .padding(bottom = 38.dp)
                        .heightIn(max = 52.dp)
                        .graphicsLayer {
                            val s = entry.logoScale.coerceIn(0.6f, 1.4f)
                            scaleX = s
                            scaleY = s
                        }
                )
            } else if (!hasRealHero && iconBmp != null) {
                Image(
                    bitmap = iconBmp,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(bottom = 20.dp)
                        .size(48.dp)
                        .clip(RoundedCornerShape(12.dp))
                )
            }

            Row(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .fillMaxWidth()
                    .padding(horizontal = 10.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(24.dp)
                        .clip(RoundedCornerShape(5.dp))
                        .background(Color(0x9916171C))
                        .border(0.5.dp, PrismColors.GlassBorderStrong, RoundedCornerShape(5.dp)),
                    contentAlignment = Alignment.Center
                ) {
                    if (iconBmp != null) {
                        Image(
                            bitmap = iconBmp,
                            contentDescription = null,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize()
                        )
                    } else {
                        Icon(
                            imageVector = MIcons.Rounded.SportsEsports,
                            contentDescription = null,
                            tint = PrismColors.PureWhite,
                            modifier = Modifier.size(14.dp)
                        )
                    }
                }
                Text(
                    text = entry.title,
                    style = TextStyle(
                        color = PrismColors.OffWhite,
                        fontFamily = PrismFonts.Inter,
                        fontWeight = FontWeight.Medium,
                        fontSize = 12.sp,
                        shadow = Shadow(color = Color.Black, offset = Offset(0f, 1f), blurRadius = 6f)
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
            }
        } else {
            // CAROUSEL / PS5 mode: ONLY Background + Logo (or clean editorial Name) — zero app icon!
            if (logoBmp != null) {
                val showCaption = isFocused && !compactTile
                Image(
                    bitmap = logoBmp,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Fit,
                    alignment = Alignment.BottomCenter,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth(0.76f)
                        .padding(bottom = if (showCaption) 28.dp else 14.dp)
                        .heightIn(max = if (compactTile) 46.dp else 78.dp)
                        .graphicsLayer {
                            val s = entry.logoScale.coerceIn(0.6f, 1.45f)
                            scaleX = s
                            scaleY = s
                        }
                )
                if (showCaption) {
                    Text(
                        text = entry.title,
                        style = TextStyle(
                            color = PrismColors.SubtleLight,
                            fontFamily = PrismFonts.Inter,
                            fontWeight = FontWeight.Medium,
                            fontSize = 11.sp,
                            shadow = Shadow(color = Color.Black, offset = Offset(0f, 1f), blurRadius = 6f)
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .padding(horizontal = 12.dp, vertical = 9.dp)
                    )
                }
            } else {
                Text(
                    text = entry.title,
                    style = TextStyle(
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = if (compactTile) 13.sp else 17.sp,
                        letterSpacing = (-0.2).sp,
                        shadow = Shadow(color = Color.Black, offset = Offset(0f, 2f), blurRadius = 8f)
                    ),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .padding(horizontal = if (compactTile) 10.dp else 14.dp, vertical = if (compactTile) 9.dp else 12.dp)
                )
            }
        }

        overlayContent()
    }
}
