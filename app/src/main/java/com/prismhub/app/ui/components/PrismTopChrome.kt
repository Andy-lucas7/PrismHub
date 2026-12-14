package com.prismhub.app.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.ViewCarousel
import androidx.compose.material.icons.rounded.ViewStream
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp as lerpColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.frostedChrome
import com.prismhub.app.ui.theme.pressScale
import kotlinx.coroutines.delay
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import kotlin.math.abs
import kotlin.math.sin

@Composable
fun PrismTopChrome(
    isLandscape: Boolean,
    section: HubSection,
    layoutMode: HubLayoutMode,
    itemCount: Int,
    connectedController: String?,
    searchQuery: String,
    searchVisible: Boolean,
    onSelectSection: (HubSection) -> Unit,
    onSelectLayout: (HubLayoutMode) -> Unit,
    onToggleSearch: () -> Unit,
    onSearchChange: (String) -> Unit,
    onAddClick: () -> Unit,
    onReplayIntro: () -> Unit,
    onOpenSettings: () -> Unit
) {
    var clockText by remember { mutableStateOf("") }
    LaunchedEffect(Unit) {
        val fmt = DateTimeFormatter.ofPattern("HH:mm")
        while (true) {
            clockText = LocalTime.now().format(fmt)
            delay(15_000L)
        }
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = if (isLandscape) 20.dp else 16.dp, vertical = if (isLandscape) 10.dp else 12.dp),
        verticalArrangement = Arrangement.spacedBy(if (isLandscape) 8.dp else 10.dp)
    ) {
        if (isLandscape) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                BrandTitleCluster(
                    itemCount = itemCount,
                    sectionLabel = section.label,
                    connectedController = connectedController,
                    compact = true
                )
                LiquidSectionPill(
                    selected = section,
                    onSelect = onSelectSection,
                    modifier = Modifier.width(376.dp)
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    LayoutSwitcherPill(layoutMode = layoutMode, onSelect = onSelectLayout)
                    FrostedCircleButton(
                        onClick = onToggleSearch,
                        contentDescription = "Buscar"
                    ) {
                        Icon(MIcons.Rounded.Search, null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
                    }
                    FrostedCircleButton(
                        onClick = onReplayIntro,
                        contentDescription = "Rever Intro"
                    ) {
                        Icon(MIcons.Rounded.AutoAwesome, null, tint = Color(0xCCFFFFFF), modifier = Modifier.size(17.dp))
                    }
                    FrostedCircleButton(
                        onClick = onOpenSettings,
                        contentDescription = "Configurações"
                    ) {
                        Icon(MIcons.Rounded.Settings, null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
                    }
                    PureWhiteAddButton(onClick = onAddClick)
                    if (clockText.isNotBlank()) {
                        Text(
                            text = clockText,
                            color = PrismColors.MutedZinc,
                            fontFamily = PrismFonts.JetBrainsMono,
                            fontSize = 12.sp,
                            modifier = Modifier.padding(start = 4.dp)
                        )
                    }
                }
            }
        } else {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                BrandTitleCluster(
                    itemCount = itemCount,
                    sectionLabel = section.label,
                    connectedController = connectedController,
                    compact = false
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    LayoutSwitcherPill(layoutMode = layoutMode, onSelect = onSelectLayout)
                    FrostedCircleButton(onClick = onToggleSearch, contentDescription = "Buscar") {
                        Icon(MIcons.Rounded.Search, null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
                    }
                    FrostedCircleButton(onClick = onOpenSettings, contentDescription = "Configurações") {
                        Icon(MIcons.Rounded.Settings, null, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
                    }
                    PureWhiteAddButton(onClick = onAddClick)
                }
            }
            Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                LiquidSectionPill(
                    selected = section,
                    onSelect = onSelectSection,
                    modifier = Modifier.fillMaxWidth()
                )
            }
        }

        AnimatedVisibility(visible = searchVisible) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .frostedChrome(shape = RoundedCornerShape(16.dp), dense = true, elevation = 8.dp)
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Icon(MIcons.Rounded.Search, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(18.dp))
                Box(modifier = Modifier.weight(1f)) {
                    if (searchQuery.isEmpty()) {
                        Text(
                            text = "Buscar jogos, ports, emuladores, consoles...",
                            color = PrismColors.MutedZinc,
                            fontFamily = PrismFonts.Inter,
                            fontSize = 13.sp
                        )
                    }
                    BasicTextField(
                        value = searchQuery,
                        onValueChange = onSearchChange,
                        singleLine = true,
                        textStyle = TextStyle(
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Inter,
                            fontSize = 13.sp
                        ),
                        cursorBrush = SolidColor(PrismColors.PureWhite),
                        modifier = Modifier.fillMaxWidth()
                    )
                }
                if (searchQuery.isNotEmpty()) {
                    Icon(
                        MIcons.Rounded.Close,
                        contentDescription = "Limpar busca",
                        tint = PrismColors.MutedZinc,
                        modifier = Modifier
                            .size(18.dp)
                            .clickable { onSearchChange("") }
                    )
                }
            }
        }
    }
}

@Composable
private fun BrandTitleCluster(
    itemCount: Int,
    sectionLabel: String,
    connectedController: String?,
    compact: Boolean
) {
    Column {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Text(
                text = "PrismHub",
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Outfit,
                fontSize = if (compact) 21.sp else 24.sp,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = (-0.4).sp
            )
            if (connectedController != null) {
                Row(
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(Color(0x22FFFFFF))
                        .border(1.dp, PrismColors.GlassBorderStrong, CircleShape)
                        .padding(horizontal = 7.dp, vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Icon(
                        imageVector = MIcons.Rounded.SportsEsports,
                        contentDescription = null,
                        tint = PrismColors.PureWhite,
                        modifier = Modifier.size(11.dp)
                    )
                    Text(
                        text = if (compact) "PAD" else connectedController.take(10),
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.JetBrainsMono,
                        fontSize = 9.sp
                    )
                }
            }
        }
        Text(
            text = "$itemCount ${if (itemCount == 1) "item" else "itens"} · $sectionLabel",
            color = Color(0x99FFFFFF),
            fontFamily = PrismFonts.Inter,
            fontSize = 11.sp
        )
    }
}

@Composable
fun LiquidSectionPill(
    selected: HubSection,
    onSelect: (HubSection) -> Unit,
    modifier: Modifier = Modifier
) {
    val sections = HubSection.entries
    val targetIdx = sections.indexOf(selected).toFloat()
    val animatedIdx by animateFloatAsState(
        targetValue = targetIdx,
        animationSpec = PrismMotion.TactileFloatSpring,
        label = "LiquidSectionPillIndex"
    )
    val morphPulse = abs(sin((animatedIdx - animatedIdx.toInt()) * Math.PI)).toFloat().coerceIn(0f, 1f)
    val density = LocalDensity.current

    BoxWithConstraints(
        modifier = modifier
            .height(38.dp)
            .clip(CircleShape)
            .background(Color(0x5C1B1B22))
            .border(1.dp, PrismColors.GlassBorder, CircleShape)
            .padding(3.dp)
    ) {
        val segW = maxWidth / sections.size
        val segWPx = with(density) { segW.toPx() }
        Box(
            modifier = Modifier
                .width(segW)
                .fillMaxHeight()
                .graphicsLayer {
                    translationX = animatedIdx * segWPx
                    scaleX = 1f + 0.08f * morphPulse
                }
                .clip(CircleShape)
                .background(PrismColors.PureWhite)
        )
        Row(
            modifier = Modifier.fillMaxSize(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            sections.forEachIndexed { idx, item ->
                val dist = abs(animatedIdx - idx).coerceIn(0f, 1f)
                val frac = 1f - dist
                val textColor = lerpColor(Color(0xCCFFFFFF), PrismColors.PureBlack, frac)
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clip(CircleShape)
                        .clickable { onSelect(item) },
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = item.label,
                        color = textColor,
                        fontFamily = PrismFonts.Inter,
                        fontSize = 11.sp,
                        fontWeight = if (frac > 0.5f) FontWeight.Bold else FontWeight.Medium,
                        maxLines = 1
                    )
                }
            }
        }
    }
}

@Composable
fun LayoutSwitcherPill(
    layoutMode: HubLayoutMode,
    onSelect: (HubLayoutMode) -> Unit
) {
    val modes = listOf(
        HubLayoutMode.CAROUSEL to MIcons.Rounded.ViewCarousel,
        HubLayoutMode.PS5 to MIcons.Rounded.ViewStream,
        HubLayoutMode.GRID to MIcons.Rounded.GridView
    )
    Row(
        modifier = Modifier
            .height(38.dp)
            .clip(CircleShape)
            .background(Color(0x521B1B22))
            .border(1.dp, PrismColors.GlassBorder, CircleShape)
            .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        modes.forEach { (mode, icon) ->
            val active = layoutMode == mode
            val interaction = remember(mode) { MutableInteractionSource() }
            Box(
                modifier = Modifier
                    .size(32.dp)
                    .pressScale(interaction)
                    .clip(CircleShape)
                    .background(if (active) PrismColors.PureWhite else Color.Transparent)
                    .clickable(interactionSource = interaction, indication = null) {
                        onSelect(mode)
                    },
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    imageVector = icon,
                    contentDescription = mode.label,
                    tint = if (active) PrismColors.PureBlack else PrismColors.MutedZinc,
                    modifier = Modifier.size(16.dp)
                )
            }
        }
    }
}

@Composable
fun FrostedCircleButton(
    onClick: () -> Unit,
    contentDescription: String,
    sizeDp: Int = 38,
    content: @Composable () -> Unit
) {
    val interaction = remember { MutableInteractionSource() }
    Box(
        modifier = Modifier
            .size(sizeDp.dp)
            .pressScale(interaction)
            .shadow(10.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black)
            .clip(CircleShape)
            .background(Color(0x66222228))
            .border(1.dp, PrismColors.GlassBorder, CircleShape)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        content()
    }
}

@Composable
fun PureWhiteAddButton(onClick: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    Box(
        modifier = Modifier
            .size(38.dp)
            .pressScale(interaction)
            .shadow(12.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black)
            .clip(CircleShape)
            .background(PrismColors.PureWhite)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Icon(
            imageVector = MIcons.Rounded.Add,
            contentDescription = "Adicionar Jogo / APK",
            tint = PrismColors.PureBlack,
            modifier = Modifier.size(20.dp)
        )
    }
}
