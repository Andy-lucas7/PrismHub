package com.prismhub.app.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.Star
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
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.prismFocusBorder
import com.prismhub.app.ui.theme.prismSpotlight

/**
 * Renders a Prism game/emulator/hub card strictly following CardDisplayPolicy:
 * - GRID: Background + Logo (or Title) + Frosted App Icon badge.
 * - CAROUSEL / PS5: ONLY Background + Logo (or Title) — no app icon on the card.
 */
@Composable
fun PrismGameCard(
    entry: HubEntry,
    artwork: EntryArtworkBundle?,
    layoutMode: HubLayoutMode,
    isFocused: Boolean,
    cornerDp: Dp = 22.dp,
    modifier: Modifier = Modifier,
    overlayContent: @Composable BoxScope.() -> Unit = {}
) {
    val shape = RoundedCornerShape(cornerDp)
    val showIcon = CardDisplayPolicy.shouldShowIconOnCard(layoutMode)
    val heroBmp: ImageBitmap? = artwork?.heroBitmap
    val logoBmp: ImageBitmap? = artwork?.logoBitmap
    val iconBmp: ImageBitmap? = artwork?.iconBitmap

    Box(
        modifier = modifier
            .shadow(if (isFocused) 20.dp else 10.dp, shape, ambientColor = Color.Black, spotColor = Color.Black)
            .clip(shape)
            .background(PrismColors.CarbonBlack)
            .prismSpotlight()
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
        } else {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.linearGradient(
                            listOf(
                                Color(entry.primaryColorArgb).copy(alpha = 0.48f),
                                PrismColors.CarbonBlack,
                                Color(entry.secondaryColorArgb).copy(alpha = 0.32f)
                            )
                        )
                    )
            )
        }

        // Optical readability vignette at bottom
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color(0x18000000),
                        0.45f to Color.Transparent,
                        0.76f to Color(0xA6000000),
                        1.0f to Color(0xEB000000)
                    )
                )
        )

        // 2. Top-left App Icon Badge — strictly ONLY in GRID mode
        if (showIcon) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(10.dp)
                    .size(38.dp)
                    .shadow(8.dp, RoundedCornerShape(11.dp), ambientColor = Color.Black, spotColor = Color.Black)
                    .clip(RoundedCornerShape(11.dp))
                    .background(Color(0xB8141418))
                    .border(1.dp, PrismColors.GlassBorderStrong, RoundedCornerShape(11.dp)),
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
                        modifier = Modifier.size(18.dp)
                    )
                }
            }
        }

        // Top-right Source / Console / Favorite pill
        Row(
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(10.dp),
            horizontalArrangement = Arrangement.spacedBy(5.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (entry.isFavorite) {
                Box(
                    modifier = Modifier
                        .size(22.dp)
                        .clip(CircleShape)
                        .background(Color(0x990D0D0F))
                        .border(1.dp, PrismColors.GlassBorder, CircleShape),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        imageVector = MIcons.Rounded.Star,
                        contentDescription = "Favorito",
                        tint = PrismColors.PureWhite,
                        modifier = Modifier.size(12.dp)
                    )
                }
            }
            val tagText = entry.consolePlatform?.shortCode ?: entry.sourceOrigin.badgeLabel
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(Color(0x9E0D0D0F))
                    .border(1.dp, PrismColors.GlassBorder, CircleShape)
                    .padding(horizontal = 8.dp, vertical = 3.dp)
            ) {
                Text(
                    text = tagText,
                    color = Color(0xE6FFFFFF),
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 9.sp,
                    fontWeight = FontWeight.Medium
                )
            }
        }

        // 3. Game Logo (Steam-style transparent PNG) OR Stylized Name Fallback
        Box(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 12.dp)
        ) {
            if (logoBmp != null) {
                Image(
                    bitmap = logoBmp,
                    contentDescription = entry.title,
                    contentScale = ContentScale.Fit,
                    alignment = Alignment.BottomStart,
                    modifier = Modifier
                        .fillMaxWidth(0.82f)
                        .heightIn(max = if (layoutMode == HubLayoutMode.GRID) 58.dp else 96.dp)
                        .graphicsLayer {
                            val s = entry.logoScale.coerceIn(0.6f, 1.5f)
                            scaleX = s
                            scaleY = s
                        }
                )
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = entry.title,
                        style = TextStyle(
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = if (layoutMode == HubLayoutMode.GRID) 15.sp else 22.sp,
                            letterSpacing = (-0.3).sp,
                            shadow = Shadow(color = Color.Black, offset = Offset(0f, 2f), blurRadius = 10f)
                        ),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                    if (!entry.isInstalled && entry.sourceOrigin == SourceOrigin.RECOMP_PORT_APK && !entry.apkPathOrUri.isNullOrBlank()) {
                        Text(
                            text = "APK pronto para instalar",
                            color = PrismColors.MutedZinc,
                            fontFamily = PrismFonts.JetBrainsMono,
                            fontSize = 9.sp,
                            maxLines = 1
                        )
                    }
                }
            }
        }

        overlayContent()
    }
}
