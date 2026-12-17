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
    val MatteCarbon = Color(0xFF0B0C0E)
    val CarbonBlack = Color(0xFF111216)
    val SurfaceElevated = Color(0xFF16171C)
    val GlassCarbon = Color(0xCC0D0D0F)
    val GlassCarbonDense = Color(0xE80D0D0F)
    val GlassHighlight = Color(0x16FFFFFF)
    val GlassBorder = Color(0x16FFFFFF)
    val GlassBorderStrong = Color(0x38FFFFFF)
    val PureWhite = Color(0xFFFFFFFF)
    val OffWhite = Color(0xFFF4F4F6)
    val MutedZinc = Color(0xFF8A8A93)
    val SubtleLight = Color(0xFFD4D4D8)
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
    shape: Shape = RoundedCornerShape(16.dp),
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
    shape: Shape = RoundedCornerShape(6.dp),
    idleColor: Color = PrismColors.GlassBorder
): Modifier = this.border(
    width = if (focused) 1.5.dp else 0.5.dp,
    color = if (focused) PrismColors.PureWhite else idleColor,
    shape = shape
)
