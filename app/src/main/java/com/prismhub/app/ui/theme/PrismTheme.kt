package com.prismhub.app.ui.theme

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.R

object PrismColors {
    val PureBlack = Color(0xFF000000)
    val MatteCarbon = Color(0xFF060607)
    val CarbonBlack = Color(0xFF0D0D0F)
    val SurfaceElevated = Color(0xFF141418)
    val GlassCarbon = Color(0xCC0D0D0F)
    val GlassCarbonDense = Color(0xE80D0D0F)
    val GlassHighlight = Color(0x16FFFFFF)
    val GlassBorder = Color(0x1FFFFFFF) // White 12% (same as PrismLock)
    val GlassFill = Color(0x14FFFFFF)
    val GlassBorderStrong = Color(0x38FFFFFF)
    val PureWhite = Color(0xFFFFFFFF)
    val OffWhite = Color(0xFFF4F4F6)
    val MutedZinc = Color(0xFFA1A1AA)
    val SubtleLight = Color(0xFFD4D4D8)
    val TrackZinc = Color(0xFF27272A)
    val DangerRed = Color(0xFFFF6B6B)
}

/**
 * Prism shape scale shared with PrismLock/PrismView: soft optical-glass corners,
 * pill controls. Never use ad-hoc radii in screens; pick one of these.
 */
object PrismShapes {
    val Card = RoundedCornerShape(22.dp)
    val Tile = RoundedCornerShape(16.dp)
    val Control = RoundedCornerShape(12.dp)
    val Pill = RoundedCornerShape(percent = 50)
    val CardRadius = 22.dp
    val TileRadius = 16.dp
}

/**
 * The bundled fonts are variable fonts (wght axis). Without explicit variation settings
 * Android renders every weight with the file's default instance, so titles came out thin.
 */
@OptIn(ExperimentalTextApi::class)
private fun weighted(res: Int, weight: FontWeight) =
    Font(res, weight, variationSettings = FontVariation.Settings(FontVariation.weight(weight.weight)))

object PrismFonts {
    val Outfit = FontFamily(
        listOf(FontWeight.ExtraLight, FontWeight.Light, FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold, FontWeight.ExtraBold)
            .map { weighted(R.font.outfit, it) }
    )
    val Inter = FontFamily(
        listOf(FontWeight.ExtraLight, FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold)
            .map { weighted(R.font.inter, it) }
    )
    val JetBrainsMono = FontFamily(
        listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold)
            .map { weighted(R.font.jetbrains_mono, it) }
    )
    val SpaceGrotesk = FontFamily(
        listOf(FontWeight.Medium, FontWeight.Bold).map { weighted(R.font.space_grotesk, it) }
    )
}

val PrismTypography = Typography(
    displayLarge = TextStyle(
        fontFamily = PrismFonts.Outfit,
        fontWeight = FontWeight.Bold,
        fontSize = 36.sp,
        letterSpacing = (-0.6).sp
    ),
    headlineMedium = TextStyle(
        fontFamily = PrismFonts.Outfit,
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        letterSpacing = (-0.3).sp
    ),
    titleMedium = TextStyle(
        fontFamily = PrismFonts.Outfit,
        fontWeight = FontWeight.Medium,
        fontSize = 15.sp
    ),
    bodyMedium = TextStyle(
        fontFamily = PrismFonts.Inter,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp
    ),
    labelSmall = TextStyle(
        fontFamily = PrismFonts.JetBrainsMono,
        fontWeight = FontWeight.Medium,
        fontSize = 10.sp,
        letterSpacing = 0.4.sp
    )
)

val PrismMonochromeColorScheme = darkColorScheme(
    primary = PrismColors.PureWhite,
    onPrimary = PrismColors.PureBlack,
    primaryContainer = PrismColors.TrackZinc,
    onPrimaryContainer = PrismColors.PureWhite,
    secondary = PrismColors.MutedZinc,
    onSecondary = PrismColors.PureBlack,
    secondaryContainer = PrismColors.CarbonBlack,
    onSecondaryContainer = PrismColors.PureWhite,
    surface = PrismColors.CarbonBlack,
    onSurface = PrismColors.PureWhite,
    surfaceVariant = PrismColors.TrackZinc,
    onSurfaceVariant = PrismColors.MutedZinc,
    background = PrismColors.MatteCarbon,
    onBackground = PrismColors.PureWhite,
    outline = PrismColors.GlassBorder
)

@Composable
fun PrismHubTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = PrismMonochromeColorScheme,
        typography = PrismTypography,
        content = content
    )
}

fun Modifier.frostedChrome(
    shape: Shape = RoundedCornerShape(22.dp),
    dense: Boolean = false,
    elevation: Dp = 14.dp,
    borderColor: Color = PrismColors.GlassBorder
): Modifier = this
    .shadow(elevation = elevation, shape = shape, ambientColor = Color.Black, spotColor = Color.Black)
    .clip(shape)
    .background(
        Brush.verticalGradient(
            listOf(
                if (dense) Color(0xF015161B) else Color(0xDC14151A),
                if (dense) Color(0xEC0B0C0E) else Color(0xCE0B0C0E)
            )
        )
    )
    .border(1.dp, borderColor, shape)

fun Modifier.prismFocusBorder(
    focused: Boolean,
    shape: Shape = PrismShapes.Control,
    idleColor: Color = PrismColors.GlassBorder
): Modifier = this.border(
    width = if (focused) 2.dp else 1.dp,
    color = if (focused) PrismColors.PureWhite else idleColor,
    shape = shape
)
