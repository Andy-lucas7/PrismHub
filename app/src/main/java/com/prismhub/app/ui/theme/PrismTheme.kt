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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.R

object PrismColors {
    val PureBlack = Color(0xFF000000)
    val CarbonBlack = Color(0xFF0D0D0F)
    val SurfaceElevated = Color(0xFF141418)
    val GlassCarbon = Color(0xCC0D0D0F)
    val GlassCarbonDense = Color(0xE80D0D0F)
    val GlassHighlight = Color(0x16FFFFFF)
    val GlassBorder = Color(0x1FFFFFFF)       // White 12%
    val GlassBorderStrong = Color(0x38FFFFFF) // White 22%
    val PureWhite = Color(0xFFFFFFFF)
    val MutedZinc = Color(0xFFA1A1AA)
    val TrackZinc = Color(0xFF27272A)
    val DangerRed = Color(0xFFFF6B6B)
}

object PrismFonts {
    val Outfit = FontFamily(
        Font(R.font.outfit, FontWeight.Light),
        Font(R.font.outfit, FontWeight.Normal),
        Font(R.font.outfit, FontWeight.Medium),
        Font(R.font.outfit, FontWeight.SemiBold),
        Font(R.font.outfit, FontWeight.Bold),
        Font(R.font.outfit, FontWeight.ExtraBold)
    )
    val Inter = FontFamily(
        Font(R.font.inter, FontWeight.Normal),
        Font(R.font.inter, FontWeight.Medium),
        Font(R.font.inter, FontWeight.SemiBold),
        Font(R.font.inter, FontWeight.Bold)
    )
    val JetBrainsMono = FontFamily(
        Font(R.font.jetbrains_mono, FontWeight.Normal),
        Font(R.font.jetbrains_mono, FontWeight.Medium),
        Font(R.font.jetbrains_mono, FontWeight.SemiBold)
    )
    val SpaceGrotesk = FontFamily(
        Font(R.font.space_grotesk, FontWeight.Medium),
        Font(R.font.space_grotesk, FontWeight.Bold)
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
        fontSize = 24.sp,
        letterSpacing = (-0.4).sp
    ),
    titleMedium = TextStyle(
        fontFamily = PrismFonts.Outfit,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp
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
    background = PrismColors.PureBlack,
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
                if (dense) Color(0xED151519) else Color(0xD4141418),
                if (dense) Color(0xEA0B0B0D) else Color(0xC80D0D0F)
            )
        )
    )
    .border(1.dp, borderColor, shape)

fun Modifier.prismFocusBorder(
    focused: Boolean,
    shape: Shape = RoundedCornerShape(20.dp),
    idleColor: Color = PrismColors.GlassBorder
): Modifier = this.border(
    width = if (focused) 2.dp else 1.dp,
    color = if (focused) PrismColors.PureWhite else idleColor,
    shape = shape
)
