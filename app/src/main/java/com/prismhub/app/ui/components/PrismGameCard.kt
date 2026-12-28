package com.prismhub.app.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import com.prismhub.app.ui.theme.PrismSparkles
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismShimmer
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
import androidx.compose.material.icons.rounded.ImageNotSupported
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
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
import com.prismhub.app.model.HubSection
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
    /** Platform logo on the card; off in Carrossel, where it sits next to the name instead. */
    showPlatformBadge: Boolean = true,
    overlayContent: @Composable BoxScope.() -> Unit = {}
) {
    val shape = RoundedCornerShape(cornerDp)
    val showIcon = CardDisplayPolicy.shouldShowIconOnCard(layoutMode)
    val heroBmp: ImageBitmap? = artwork?.heroBitmap
    val logoBmp: ImageBitmap? = artwork?.logoBitmap
    val iconBmp: ImageBitmap? = artwork?.iconBitmap
    val hasRealHero = artwork?.hasRealHeroArt == true
    val hooks = LocalArtworkHooks.current
    val fetching by remember(hooks, entry.id) { derivedStateOf { hooks != null && entry.id in hooks.fetching.value } }
    val failed by remember(hooks, entry.id) { derivedStateOf { hooks != null && entry.id in hooks.failed.value } }
    // Downloading wins even when a composed (blurred) picture is showing: that picture is not the real cover
    val coverState = when {
        fetching -> CoverState.LOADING
        failed && entry.customBackgroundPath.isNullOrBlank() -> CoverState.FAILED
        entry.section == HubSection.GAMES && !entry.isDemoSeed && entry.customBackgroundPath.isNullOrBlank() && artwork != null -> CoverState.MISSING
        else -> CoverState.OK
    }

    // Decode on demand: when the entry (paths) changes, and again if the bounded cache evicted it.
    RequestArtwork(entry, loaded = artwork != null)

    Box(
        modifier = modifier
            .shadow(if (isFocused) 18.dp else 6.dp, shape, ambientColor = Color.Black, spotColor = Color.Black)
            .clip(shape)
            .background(PrismColors.CarbonBlack)
            .prismSpotlight(color = Color(0x0EFFFFFF))
            .prismFocusBorder(focused = isFocused, shape = shape)
    ) {
        // 1. Background Layer
        val late = lateArtFade(present = heroBmp != null)
        if (heroBmp != null) {
            Image(
                bitmap = heroBmp,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize().then(late)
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

        // Cover state (downloading / failed + retry / no cover): never a silently blurry card
        val tags = if (compactTile || showIcon || entry.consolePlatform != null) emptyList() else com.prismhub.app.ui.screens.entryOriginTags(entry)
        ArtworkStateLayer(coverState, compact = compactTile || showIcon, belowTags = tags.isNotEmpty(), onRetry = { hooks?.retry?.invoke(entry) })

        // 3. Grade cards show only the logo (or the name): no app icon badge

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
            if (tags.isNotEmpty()) {
                com.prismhub.app.ui.theme.PrismTagRow(tags, modifier = Modifier.align(Alignment.TopStart).padding(12.dp))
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
                if (showPlatformBadge) entry.consolePlatform?.let { ConsolePlatformBadge(platform = it, size = 26.dp) }
            }
        }

        overlayContent()
    }
}

private enum class CoverState { OK, LOADING, FAILED, MISSING }

/**
 * What the card says about its cover, so a card is never just "blurry and unexplained":
 * - downloading: the art dims and a glass reflection sweeps over it, with live sparkles and "Buscando capa";
 * - failed: a red chip with a real "Tentar de novo" button;
 * - no cover: a quiet "Sem capa" chip (the picture shown is only composed from the icon).
 */
@Composable
private fun BoxScope.ArtworkStateLayer(state: CoverState, compact: Boolean, belowTags: Boolean, onRetry: () -> Unit) {
    if (state == CoverState.OK) return
    if (state == CoverState.LOADING) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color(0x59000000))
                .prismShimmer(highlight = Color(0x3DFFFFFF))
        )
    }
    // On a narrow card the chip and the PORT/APK tags would land on top of each other
    val pad = if (belowTags) 46.dp else if (compact) 8.dp else 12.dp
    when (state) {
        CoverState.LOADING -> StateChip(Modifier.align(Alignment.TopCenter).padding(top = pad), tint = PrismColors.PureWhite) {
            PrismSparkles(active = true, size = if (compact) 12.dp else 14.dp)
            if (!compact) ChipText("Buscando capa", PrismColors.PureWhite)
        }
        CoverState.FAILED -> StateChip(
            Modifier.align(Alignment.TopCenter).padding(top = pad),
            tint = PrismColors.DangerRed,
            onClick = onRetry
        ) {
            Icon(MIcons.Rounded.Refresh, null, tint = PrismColors.DangerRed, modifier = Modifier.size(if (compact) 12.dp else 14.dp))
            ChipText(if (compact) "Repetir" else "Falhou · tentar de novo", PrismColors.DangerRed)
        }
        CoverState.MISSING -> if (!compact) {
            StateChip(Modifier.align(Alignment.TopCenter).padding(top = pad), tint = PrismColors.MutedZinc) {
                Icon(MIcons.Rounded.ImageNotSupported, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(13.dp))
                ChipText("Sem capa", PrismColors.SubtleLight)
            }
        }
        CoverState.OK -> Unit
    }
}

@Composable
private fun ChipText(text: String, color: Color) {
    Text(text, color = color, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 10.sp, maxLines = 1)
}

@Composable
private fun StateChip(
    modifier: Modifier,
    tint: Color,
    onClick: (() -> Unit)? = null,
    content: @Composable () -> Unit
) {
    val shape = PrismShapes.Pill
    Row(
        modifier = modifier
            .clip(shape)
            .background(Color(0xB3000000))
            .border(1.dp, tint.copy(alpha = 0.35f), shape)
            .then(if (onClick != null) Modifier.prismButton(onClick = onClick, shape = shape, focusedScale = 1.06f, idleTint = Color.Transparent) else Modifier)
            .padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) { content() }
}
