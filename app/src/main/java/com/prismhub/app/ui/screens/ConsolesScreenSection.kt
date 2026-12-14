package com.prismhub.app.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.ui.components.ConsoleTitlePlate
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.pressAndFocusScale
import com.prismhub.app.ui.theme.pressScale
import com.prismhub.app.ui.theme.prismFocusBorder
import com.prismhub.app.ui.theme.staggeredEnter

@Composable
fun ConsolesScreenSection(
    allEntries: List<HubEntry>,
    selectedConsole: ConsolePlatform?,
    selectedIndex: Int,
    layoutMode: HubLayoutMode,
    isLandscape: Boolean,
    controllerActive: Boolean,
    artworks: Map<String, EntryArtworkBundle>,
    cardBounds: MutableMap<String, Rect>,
    onSelectConsole: (ConsolePlatform?) -> Unit,
    onSelectIndex: (Int) -> Unit,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    onToggleFavorite: (HubEntry) -> Unit,
    onAddConsoleGame: (ConsolePlatform) -> Unit
) {
    AnimatedContent(
        targetState = selectedConsole,
        transitionSpec = {
            fadeIn(PrismMotion.baseTween()) togetherWith fadeOut(PrismMotion.fastTween())
        },
        label = "ConsoleDrillTransition",
        modifier = Modifier.fillMaxSize()
    ) { activeConsole ->
        if (activeConsole == null) {
            val platforms = ConsolePlatform.entries
            val safeIdx = selectedIndex.coerceIn(0, platforms.lastIndex)

            LazyVerticalGrid(
                columns = if (isLandscape) GridCells.Adaptive(minSize = 240.dp) else GridCells.Fixed(2),
                contentPadding = PaddingValues(
                    start = if (isLandscape) 24.dp else 16.dp,
                    end = if (isLandscape) 24.dp else 16.dp,
                    top = 4.dp,
                    bottom = 96.dp
                ),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                modifier = Modifier.fillMaxSize()
            ) {
                itemsIndexed(platforms, key = { _, p -> p.name }) { idx, platform ->
                    val emuCount = allEntries.count { !it.isHidden && it.section == HubSection.EMULATORS && it.consolePlatform == platform }
                    val gameCount = allEntries.count { !it.isHidden && it.section != HubSection.EMULATORS && it.consolePlatform == platform }
                    val focused = controllerActive && idx == safeIdx
                    val interaction = remember(platform) { MutableInteractionSource() }
                    val shape = RoundedCornerShape(22.dp)

                    Box(
                        modifier = Modifier
                            .staggeredEnter(idx)
                            .pressAndFocusScale(interaction, focused)
                            .fillMaxWidth()
                            .aspectRatio(if (isLandscape) 16f / 10f else 1.15f)
                            .shadow(if (focused) 18.dp else 10.dp, shape, ambientColor = Color.Black, spotColor = Color.Black)
                            .clip(shape)
                            .prismFocusBorder(focused = focused, shape = shape)
                            .clickable(interactionSource = interaction, indication = null) {
                                onSelectIndex(idx)
                                onSelectConsole(platform)
                            }
                    ) {
                        ProceduralConsoleBackdrop(platform = platform)
                        ConsoleTitlePlate(
                            platform = platform,
                            gameCount = gameCount,
                            emulatorCount = emuCount,
                            modifier = Modifier
                                .align(Alignment.BottomStart)
                                .padding(14.dp)
                        )
                    }
                }
            }
        } else {
            val consoleEmulators = allEntries.filter {
                !it.isHidden && it.section == HubSection.EMULATORS && it.consolePlatform == activeConsole
            }
            val consoleGames = allEntries.filter {
                !it.isHidden && it.section != HubSection.EMULATORS && it.consolePlatform == activeConsole
            }

            Column(modifier = Modifier.fillMaxSize()) {
                // Console Header + Installed Emulators Strip
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = if (isLandscape) 24.dp else 16.dp, vertical = 6.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        val backInter = remember { MutableInteractionSource() }
                        Row(
                            modifier = Modifier
                                .pressScale(backInter)
                                .clip(CircleShape)
                                .background(Color(0x88141418))
                                .border(1.dp, PrismColors.GlassBorderStrong, CircleShape)
                                .clickable(interactionSource = backInter, indication = null) { onSelectConsole(null) }
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Icon(MIcons.AutoMirrored.Rounded.ArrowBack, "Consoles", tint = PrismColors.PureWhite, modifier = Modifier.size(16.dp))
                            Text(
                                text = "Consoles",
                                color = PrismColors.PureWhite,
                                fontFamily = PrismFonts.Inter,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium
                            )
                        }
                        Text(
                            text = activeConsole.displayName,
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Outfit,
                            fontSize = 18.sp,
                            fontWeight = FontWeight.Bold
                        )
                    }

                    val addInter = remember { MutableInteractionSource() }
                    Row(
                        modifier = Modifier
                            .pressScale(addInter)
                            .clip(CircleShape)
                            .background(PrismColors.PureWhite)
                            .clickable(interactionSource = addInter, indication = null) { onAddConsoleGame(activeConsole) }
                            .padding(horizontal = 12.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp)
                    ) {
                        Icon(MIcons.Rounded.Add, null, tint = PrismColors.PureBlack, modifier = Modifier.size(16.dp))
                        Text(
                            text = "+ Jogo ${activeConsole.shortCode}",
                            color = PrismColors.PureBlack,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = 12.sp
                        )
                    }
                }

                if (consoleEmulators.isNotEmpty()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = if (isLandscape) 24.dp else 16.dp, vertical = 4.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = "EMULADORES:",
                            color = PrismColors.MutedZinc,
                            fontFamily = PrismFonts.JetBrainsMono,
                            fontSize = 10.sp
                        )
                        consoleEmulators.forEach { emu ->
                            Row(
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .background(Color(0x661C1C24))
                                    .border(1.dp, PrismColors.GlassBorder, CircleShape)
                                    .clickable { onLaunch(emu) }
                                    .padding(horizontal = 11.dp, vertical = 5.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(5.dp)
                            ) {
                                Icon(MIcons.Rounded.PlayArrow, null, tint = PrismColors.PureWhite, modifier = Modifier.size(13.dp))
                                Text(
                                    text = emu.title,
                                    color = PrismColors.PureWhite,
                                    fontFamily = PrismFonts.Inter,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Medium
                                )
                            }
                        }
                    }
                }

                if (consoleGames.isEmpty()) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(24.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            Text(
                                text = "Nenhum jogo de ${activeConsole.displayName} ainda",
                                color = PrismColors.PureWhite,
                                fontFamily = PrismFonts.Outfit,
                                fontSize = 17.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                            Text(
                                text = "Adicione um jogo, capa Steam, logo PNG e vincule ao emulador.",
                                color = PrismColors.MutedZinc,
                                fontFamily = PrismFonts.Inter,
                                fontSize = 12.sp
                            )
                        }
                    }
                } else {
                    when (layoutMode) {
                        HubLayoutMode.CAROUSEL -> CarouselViewport(
                            items = consoleGames,
                            selectedIndex = selectedIndex,
                            isLandscape = isLandscape,
                            artworks = artworks,
                            cardBounds = cardBounds,
                            onSelectIndex = onSelectIndex,
                            onLaunch = onLaunch,
                            onEditArtwork = onEditArtwork
                        )
                        HubLayoutMode.PS5 -> Ps5Viewport(
                            items = consoleGames,
                            selectedIndex = selectedIndex,
                            isLandscape = isLandscape,
                            artworks = artworks,
                            cardBounds = cardBounds,
                            onSelectIndex = onSelectIndex,
                            onLaunch = onLaunch,
                            onEditArtwork = onEditArtwork,
                            onToggleFavorite = onToggleFavorite
                        )
                        HubLayoutMode.GRID -> GridViewport(
                            items = consoleGames,
                            selectedIndex = selectedIndex,
                            isLandscape = isLandscape,
                            controllerActive = controllerActive,
                            artworks = artworks,
                            cardBounds = cardBounds,
                            onSelectIndex = onSelectIndex,
                            onLaunch = onLaunch,
                            onEditArtwork = onEditArtwork
                        )
                    }
                }
            }
        }
    }
}
