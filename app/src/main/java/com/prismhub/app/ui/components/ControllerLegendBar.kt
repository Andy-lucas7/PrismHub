package com.prismhub.app.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.pressScale

@Composable
fun ControllerLegendBar(
    primaryLabel: String,
    canEditSteam: Boolean,
    showBackHint: Boolean,
    onPrimary: () -> Unit,
    onEditSteam: () -> Unit,
    onAddApk: () -> Unit,
    onCycleLayout: () -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier
) {
    Row(
        modifier = modifier
            .shadow(18.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black)
            .clip(CircleShape)
            .background(Color(0xB8141418))
            .border(1.dp, PrismColors.GlassBorder, CircleShape)
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 10.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        LegendActionChip(keyBadge = "A", label = primaryLabel, emphasized = true, onClick = onPrimary)
        if (canEditSteam) {
            LegendActionChip(keyBadge = "X", label = "Arte Steam", onClick = onEditSteam)
        }
        LegendActionChip(keyBadge = "Y", label = "+ APK", onClick = onAddApk)
        LegendActionChip(keyBadge = "L2/R2", label = "Layout", onClick = onCycleLayout)
        if (showBackHint) {
            LegendActionChip(keyBadge = "B", label = "Voltar", onClick = onBack)
        }
    }
}

@Composable
private fun LegendActionChip(
    keyBadge: String,
    label: String,
    emphasized: Boolean = false,
    onClick: () -> Unit
) {
    val interaction = remember { MutableInteractionSource() }
    Row(
        modifier = Modifier
            .pressScale(interaction)
            .clip(CircleShape)
            .background(if (emphasized) PrismColors.PureWhite else Color(0x1EFFFFFF))
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 5.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .clip(CircleShape)
                .background(if (emphasized) PrismColors.PureBlack else Color(0x33FFFFFF))
                .padding(horizontal = 5.dp, vertical = 1.dp),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = keyBadge,
                color = if (emphasized) PrismColors.PureWhite else PrismColors.PureWhite,
                fontFamily = PrismFonts.JetBrainsMono,
                fontWeight = FontWeight.SemiBold,
                fontSize = 9.sp
            )
        }
        Text(
            text = label,
            color = if (emphasized) PrismColors.PureBlack else Color(0xE6FFFFFF),
            fontFamily = PrismFonts.Inter,
            fontWeight = if (emphasized) FontWeight.Bold else FontWeight.Medium,
            fontSize = 11.sp
        )
    }
}
