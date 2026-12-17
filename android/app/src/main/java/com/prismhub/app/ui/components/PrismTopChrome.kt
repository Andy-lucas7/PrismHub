package com.prismhub.app.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.ViewCarousel
import androidx.compose.material.icons.rounded.ViewStream
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.input.ControllerNavigationMath
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismGlass
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismFocusHighlight
import com.prismhub.app.ui.theme.prismGlass

@Composable
fun PrismTopChrome(
    isLandscape: Boolean,
    section: HubSection,
    layoutMode: HubLayoutMode,
    favoritesOnly: Boolean,
    connectedController: String?,
    searchQuery: String,
    searchVisible: Boolean,
    onSelectSection: (HubSection) -> Unit,
    onSelectLayout: (HubLayoutMode) -> Unit,
    onToggleFavorites: () -> Unit,
    onToggleSearch: () -> Unit,
    onSearchChange: (String) -> Unit,
    onAddClick: () -> Unit,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier,
    activeTabFocusRequester: FocusRequester? = null,
    searchFocusRequester: FocusRequester? = null
) {
    val hPad = if (isLandscape) 24.dp else 20.dp

    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(
                start = hPad,
                end = hPad,
                top = if (isLandscape) 8.dp else 10.dp,
                bottom = if (isLandscape) 4.dp else 8.dp
            ),
        verticalArrangement = Arrangement.spacedBy(if (isLandscape) 4.dp else 8.dp)
    ) {
        if (isLandscape) {
            // Ultra-slim editorial header for 21:9 Landscape (leaves maximum vertical room for 1:1 gallery)
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(22.dp)
                ) {
                    EditorialBrandMark(connectedController = connectedController)
                    UnderlineSectionTabs(selected = section, onSelect = onSelectSection, activeFocusRequester = activeTabFocusRequester)
                }
                EditorialActionIcons(
                    layoutMode = layoutMode,
                    favoritesOnly = favoritesOnly,
                    searchVisible = searchVisible,
                    onToggleSearch = onToggleSearch,
                    onToggleFavorites = onToggleFavorites,
                    onCycleLayout = {
                        onSelectLayout(ControllerNavigationMath.cycleEnum(layoutMode, HubLayoutMode.entries, forward = true))
                    },
                    onAddClick = onAddClick,
                    onOpenSettings = onOpenSettings
                )
            }
        } else {
            // Clean 2-row editorial header for 21:9 Portrait
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                EditorialBrandMark(connectedController = connectedController)
                EditorialActionIcons(
                    layoutMode = layoutMode,
                    favoritesOnly = favoritesOnly,
                    searchVisible = searchVisible,
                    onToggleSearch = onToggleSearch,
                    onToggleFavorites = onToggleFavorites,
                    onCycleLayout = {
                        onSelectLayout(ControllerNavigationMath.cycleEnum(layoutMode, HubLayoutMode.entries, forward = true))
                    },
                    onAddClick = onAddClick,
                    onOpenSettings = onOpenSettings
                )
            }
            UnderlineSectionTabs(selected = section, onSelect = onSelectSection, activeFocusRequester = activeTabFocusRequester)
        }

        AnimatedVisibility(visible = searchVisible) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .prismGlass(shape = RoundedCornerShape(10.dp))
                    .padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Icon(MIcons.Rounded.Search, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(16.dp))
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
                        modifier = Modifier
                            .fillMaxWidth()
                            .then(searchFocusRequester?.let { Modifier.focusRequester(it) } ?: Modifier)
                    )
                }
                if (searchQuery.isNotEmpty()) {
                    Box(
                        modifier = Modifier
                            .size(26.dp)
                            .prismButton(onClick = { onSearchChange("") }, shape = CircleShape),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(
                            MIcons.Rounded.Close,
                            contentDescription = "Limpar busca",
                            tint = PrismColors.PureWhite,
                            modifier = Modifier.size(14.dp)
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun EditorialBrandMark(connectedController: String?) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Canvas(modifier = Modifier.size(20.dp)) {
            val w = size.width
            val h = size.height
            val hex = Path().apply {
                moveTo(w * 0.5f, h * 0.06f)
                lineTo(w * 0.92f, h * 0.30f)
                lineTo(w * 0.92f, h * 0.70f)
                lineTo(w * 0.5f, h * 0.94f)
                lineTo(w * 0.08f, h * 0.70f)
                lineTo(w * 0.08f, h * 0.30f)
                close()
            }
            drawPath(hex, color = Color.White, style = Stroke(width = 2.6f))
            val inner = Path().apply {
                moveTo(w * 0.5f, h * 0.30f)
                lineTo(w * 0.70f, h * 0.50f)
                lineTo(w * 0.5f, h * 0.70f)
                lineTo(w * 0.30f, h * 0.50f)
                close()
            }
            drawPath(inner, color = Color.White)
        }
        Text(
            text = "PrismHub",
            color = PrismColors.OffWhite,
            fontFamily = PrismFonts.Outfit,
            fontSize = 19.sp,
            fontWeight = FontWeight.Medium,
            letterSpacing = (-0.2).sp
        )
        if (connectedController != null) {
            Icon(
                imageVector = MIcons.Rounded.SportsEsports,
                contentDescription = connectedController,
                tint = PrismColors.SubtleLight,
                modifier = Modifier.size(15.dp)
            )
        }
    }
}

@Composable
fun UnderlineSectionTabs(
    selected: HubSection,
    onSelect: (HubSection) -> Unit,
    activeFocusRequester: FocusRequester? = null
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        HubSection.entries.forEach { item ->
            val active = selected == item
            val interaction = remember(item) { MutableInteractionSource() }
            Column(
                modifier = Modifier
                    .width(IntrinsicSize.Max)
                    .prismFocusHighlight(interaction)
                    .then(if (active && activeFocusRequester != null) Modifier.focusRequester(activeFocusRequester) else Modifier)
                    .clickable(interactionSource = interaction, indication = null) {
                        onSelect(item)
                    }
                    .padding(horizontal = 8.dp, vertical = 3.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Text(
                    text = item.label,
                    color = if (active) PrismColors.PureWhite else PrismColors.MutedZinc,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 13.sp,
                    fontWeight = if (active) FontWeight.Medium else FontWeight.Normal,
                    maxLines = 1
                )
                Spacer(Modifier.height(5.dp))
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(1.5.dp)
                        .background(if (active) PrismColors.PureWhite else Color.Transparent)
                )
            }
        }
    }
}

@Composable
private fun EditorialActionIcons(
    layoutMode: HubLayoutMode,
    favoritesOnly: Boolean,
    searchVisible: Boolean,
    onToggleSearch: () -> Unit,
    onToggleFavorites: () -> Unit,
    onCycleLayout: () -> Unit,
    onAddClick: () -> Unit,
    onOpenSettings: () -> Unit
) {
    val layoutIcon = when (layoutMode) {
        HubLayoutMode.CAROUSEL -> MIcons.Rounded.ViewCarousel
        HubLayoutMode.PS5 -> MIcons.Rounded.ViewStream
        HubLayoutMode.GRID -> MIcons.Rounded.GridView
    }
    Row(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        CleanToolbarIcon(
            icon = MIcons.Rounded.Search,
            contentDescription = "Buscar",
            active = searchVisible,
            onClick = onToggleSearch
        )
        CleanToolbarIcon(
            icon = if (favoritesOnly) MIcons.Rounded.Favorite else MIcons.Rounded.FavoriteBorder,
            contentDescription = "Favoritos",
            active = favoritesOnly,
            onClick = onToggleFavorites
        )
        CleanToolbarIcon(
            icon = layoutIcon,
            contentDescription = "Layout: ${layoutMode.label}",
            active = false,
            onClick = onCycleLayout
        )
        CleanToolbarIcon(
            icon = MIcons.Rounded.Add,
            contentDescription = "Adicionar Jogo / APK",
            active = false,
            onClick = onAddClick
        )
        CleanToolbarIcon(
            icon = MIcons.Rounded.MoreHoriz,
            contentDescription = "Opções",
            active = false,
            onClick = onOpenSettings
        )
    }
}

@Composable
private fun CleanToolbarIcon(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    contentDescription: String,
    active: Boolean,
    onClick: () -> Unit
) {
    Box(
        modifier = Modifier
            .size(38.dp)
            .prismButton(onClick = onClick, shape = CircleShape, selected = active),
        contentAlignment = Alignment.Center
    ) {
        Icon(
            imageVector = icon,
            contentDescription = contentDescription,
            tint = PrismGlass.contentColor(active),
            modifier = Modifier.size(19.dp)
        )
    }
}
