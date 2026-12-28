package com.prismhub.app.ui.components

import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.prismhub.app.data.ArtworkTable
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismMotion

/** Main colour of a game: extracted from its icon, or its platform colour. */
fun gamePrimaryColor(entry: HubEntry, art: EntryArtworkBundle?): Color = when {
    art != null -> Color(art.extractedPrimary)
    entry.consolePlatform != null -> entry.consolePlatform.accent
    else -> Color(0xFF3A3A44)
}

fun gameSecondaryColor(entry: HubEntry, art: EntryArtworkBundle?): Color = when {
    art != null -> Color(art.extractedSecondary)
    entry.consolePlatform != null -> entry.consolePlatform.accentAlt
    else -> Color(0xFF23232E)
}

/** Text colour that stays readable on [background]: the accent when it contrasts, else white/black. */
fun readableOn(background: Color, accent: Color): Color {
    val bg = background.luminance()
    return when {
        kotlin.math.abs(accent.luminance() - bg) > 0.38f -> accent
        bg > 0.55f -> Color(0xFF0B0B0D)
        else -> Color.White
    }
}

/** Accent brightened so it reads as a label on the dark UI (e.g. "KUMONOSU-JŌ" red). */
fun labelAccent(color: Color): Color =
    if (color.luminance() < 0.28f) lerp(color, Color.White, 0.45f) else color

/**
 * Background of the hub (reference: frosted glass over the content's own colours).
 * The focused game's blurred art + colour fields from its icon palette, under a light
 * scrim: never the flat default black.
 */
@Composable
fun AmbientArtBackdrop(
    entry: HubEntry?,
    artworks: ArtworkTable,
    modifier: Modifier = Modifier
) {
    val art = entry?.let { artworks[it.id] }
    if (entry != null) RequestArtwork(entry, loaded = art != null)
    val primary by animateColorAsState(
        entry?.let { gamePrimaryColor(it, art) } ?: Color(0xFF2A2A33),
        tween(PrismMotion.Duration.SLOW),
        label = "AmbientPrimary"
    )
    val secondary by animateColorAsState(
        entry?.let { gameSecondaryColor(it, art) } ?: Color(0xFF1B1B22),
        tween(PrismMotion.Duration.SLOW),
        label = "AmbientSecondary"
    )
    Box(modifier = modifier.fillMaxSize().background(PrismColors.MatteCarbon)) {
        Canvas(Modifier.fillMaxSize()) {
            val maxDim = size.maxDimension
            drawRect(
                Brush.radialGradient(
                    listOf(primary.copy(alpha = 0.62f), Color.Transparent),
                    center = Offset(size.width * 0.18f, size.height * 0.05f),
                    radius = maxDim * 0.85f
                )
            )
            drawRect(
                Brush.radialGradient(
                    listOf(secondary.copy(alpha = 0.5f), Color.Transparent),
                    center = Offset(size.width * 0.92f, size.height * 0.95f),
                    radius = maxDim * 0.7f
                )
            )
        }
        Crossfade(
            targetState = art?.takeIf { it.hasRealHeroArt }?.ambientBitmap,
            animationSpec = tween(PrismMotion.Duration.SLOW),
            label = "AmbientArt"
        ) { img ->
            if (img != null) {
                Image(
                    bitmap = img,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    alpha = 0.8f,
                    modifier = Modifier.fillMaxSize().quarterSize().blur(7.dp)
                )
            }
        }
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color(0x8C060607),
                        0.5f to Color(0x73060607),
                        1.0f to Color(0xD9060607)
                    )
                )
        )
    }
}

/**
 * Lays the content out at a quarter of the size and scales it back up. For what is only ever seen
 * blurred: a blur of a quarter of the radius over 1/16 of the pixels gives the same picture.
 */
private fun Modifier.quarterSize(): Modifier = layout { measurable, constraints ->
    val width = constraints.maxWidth
    val height = constraints.maxHeight
    val placeable = measurable.measure(Constraints.fixed((width + 3) / 4, (height + 3) / 4))
    layout(width, height) {
        placeable.placeWithLayer(0, 0) {
            transformOrigin = TransformOrigin(0f, 0f)
            scaleX = 4f
            scaleY = 4f
        }
    }
}

/** Lays the content out rotated 90° counter-clockwise (reads bottom → top, like a spine). */
fun Modifier.verticalSpine(): Modifier = this
    .rotate(-90f)
    .layout { measurable, constraints ->
        val placeable = measurable.measure(
            Constraints(
                minWidth = constraints.minHeight,
                maxWidth = constraints.maxHeight,
                minHeight = constraints.minWidth,
                maxHeight = constraints.maxWidth
            )
        )
        layout(placeable.height, placeable.width) {
            placeable.place(
                x = -(placeable.width / 2 - placeable.height / 2),
                y = -(placeable.height / 2 - placeable.width / 2)
            )
        }
    }
