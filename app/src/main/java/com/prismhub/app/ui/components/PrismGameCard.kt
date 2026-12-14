package com.prismhub.app.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material.icons.rounded.Star
import com.prismhub.app.ui.screens.entryOriginLabel
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.prismFocusBorder
import com.prismhub.app.ui.theme.prismSpotlight

/**
 * Prism game card (optical-glass identity shared with PrismLock/PrismView):
 * - Soft Prism corners ([PrismShapes]) + crisp PureWhite border when focused.
 * - GRID: Background + Logo (as name) or Title + clear 42dp App Icon badge at top-left.
 * - CAROUSEL / PS5: Background + Logo (as name) or Title ONLY — zero app icon.
 */
@Composable
fun PrismGameCard(
    entry: HubEntry,
    artwork: EntryArtworkBundle?,
    layoutMode: HubLayoutMode,
    isFocused: Boolean,
    cornerDp: Dp = PrismShapes.CardRadius,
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

        // In Carousel/PS5, if there's no hero art yet, show a subtle centered icon on the matte card until art arrives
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

        // 3. Clear 42dp App Icon Badge — strictly ONLY in GRID mode
        if (showIcon) {
            val iconShape = RoundedCornerShape(10.dp)
            Box(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(10.dp)
                    .size(42.dp)
                    .shadow(10.dp, iconShape, ambientColor = Color.Black, spotColor = Color.Black)
                    .clip(iconShape)
                    .background(Color(0xE0111216))
                    .border(1.dp, Color(0x45FFFFFF), iconShape),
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
                        modifier = Modifier.size(22.dp)
                    )
                }
            }
        }

        // 4. Logo (acting as game name) OR Crisp Editorial Name Fallback
        if (logoBmp != null) {
            val maxLogoH = when {
                showIcon -> 56.dp
                compactTile -> 50.dp
                else -> 86.dp
            }
            val bottomPad = when {
                showIcon -> 10.dp
                compactTile -> 12.dp
                else -> 18.dp
            }
            Image(
                bitmap = logoBmp,
                contentDescription = entry.title,
                contentScale = ContentScale.Fit,
                alignment = Alignment.BottomCenter,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth(if (showIcon) 0.82f else 0.78f)
                    .padding(horizontal = 10.dp, vertical = bottomPad)
                    .heightIn(max = maxLogoH)
                    .graphicsLayer {
                        val s = entry.logoScale.coerceIn(0.6f, 1.45f)
                        scaleX = s
                        scaleY = s
                    }
            )
        } else {
            Text(
                text = entry.title,
                style = TextStyle(
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = when {
                        showIcon -> 14.sp
                        compactTile -> 13.sp
                        else -> 17.sp
                    },
                    letterSpacing = (-0.2).sp,
                    shadow = Shadow(color = Color.Black, offset = Offset(0f, 2f), blurRadius = 8f)
                ),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(
                        horizontal = if (compactTile) 10.dp else 12.dp,
                        vertical = if (compactTile) 9.dp else 10.dp
                    )
            )
        }

        // 5. Status row: source pill (top-start, non-grid) + favorite + platform badge (top-end)
        if (!compactTile) {
            if (!showIcon && entry.consolePlatform == null) {
                Text(
                    text = entryOriginLabel(entry),
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontWeight = FontWeight.Medium,
                    fontSize = 9.sp,
                    letterSpacing = 0.6.sp,
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(12.dp)
                        .clip(PrismShapes.Pill)
                        .background(Color(0x8C000000))
                        .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill)
                        .padding(horizontal = 9.dp, vertical = 4.dp)
                )
            }
            Row(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(10.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                if (entry.isFavorite) {
                    Box(
                        modifier = Modifier
                            .size(26.dp)
                            .clip(PrismShapes.Pill)
                            .background(Color(0x8C000000))
                            .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(MIcons.Rounded.Star, contentDescription = "Favorito", tint = PrismColors.PureWhite, modifier = Modifier.size(14.dp))
                    }
                }
                entry.consolePlatform?.let { ConsolePlatformBadge(platform = it, size = 26.dp) }
            }
        }

        overlayContent()
    }
}
