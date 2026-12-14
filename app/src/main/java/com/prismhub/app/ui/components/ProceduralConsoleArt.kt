package com.prismhub.app.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts

@Composable
fun ProceduralConsoleBackdrop(
    platform: ConsolePlatform,
    modifier: Modifier = Modifier
) {
    val c1 = Color(platform.accentPrimary)
    val c2 = Color(platform.accentSecondary)
    Box(
        modifier = modifier
            .fillMaxSize()
            .background(PrismColors.CarbonBlack)
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val w = size.width
            val h = size.height
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(c1.copy(alpha = 0.34f), Color.Transparent),
                    center = Offset(w * 0.78f, h * 0.25f),
                    radius = maxOf(w, h) * 0.8f
                )
            )
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(c2.copy(alpha = 0.22f), Color.Transparent),
                    center = Offset(w * 0.20f, h * 0.78f),
                    radius = maxOf(w, h) * 0.7f
                )
            )

            // Crisp architectural prism facets
            val facet = Path().apply {
                moveTo(w * 0.56f, 0f)
                lineTo(w, 0f)
                lineTo(w, h * 0.72f)
                lineTo(w * 0.72f, h)
                close()
            }
            drawPath(facet, color = Color.White.copy(alpha = 0.03f))
            drawPath(facet, color = Color.White.copy(alpha = 0.07f), style = Stroke(width = 1.5f))

            // Hairline rings
            drawCircle(
                color = Color.White.copy(alpha = 0.06f),
                radius = minOf(w, h) * 0.42f,
                center = Offset(w * 0.76f, h * 0.38f),
                style = Stroke(width = 1.5f)
            )
        }

        // Subtle giant optical monogram
        Text(
            text = platform.shortCode,
            color = Color.White.copy(alpha = 0.08f),
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.ExtraBold,
            fontSize = 68.sp,
            letterSpacing = (-2).sp,
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(top = 12.dp, end = 16.dp)
        )

        // Bottom dark scrim for clean title legibility
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.Transparent,
                        0.45f to Color(0x55000000),
                        1.0f to Color(0xE8000000)
                    )
                )
        )
    }
}

@Composable
fun ConsoleTitlePlate(
    platform: ConsolePlatform,
    gameCount: Int,
    emulatorCount: Int,
    modifier: Modifier = Modifier
) {
    Column(modifier = modifier) {
        Text(
            text = platform.displayName,
            color = PrismColors.PureWhite,
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.Bold,
            fontSize = 20.sp,
            letterSpacing = (-0.3).sp
        )
        Spacer(Modifier.height(2.dp))
        Text(
            text = platform.subtitle,
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.Inter,
            fontSize = 11.sp
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = "$emulatorCount emu · $gameCount ${if (gameCount == 1) "jogo" else "jogos"}",
            color = Color(0xCCFFFFFF),
            fontFamily = PrismFonts.JetBrainsMono,
            fontSize = 10.sp
        )
    }
}
