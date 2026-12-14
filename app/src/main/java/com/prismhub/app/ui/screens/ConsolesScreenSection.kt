package com.prismhub.app.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.SportsEsports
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
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.ui.components.ConsoleTitlePlate
import com.prismhub.app.ui.components.ConsoleVectorIcon
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.pressAndFocusScale
import com.prismhub.app.ui.theme.pressScale
import com.prismhub.app.ui.theme.prismFocusBorder
import com.prismhub.app.ui.theme.staggeredEnter

fun orderedConsolePlatforms(allEntries: List<HubEntry>): List<ConsolePlatform> {
    return ConsolePlatform.entries.sortedByDescending { platform ->
        allEntries.count { !it.isHidden && it.consolePlatform == platform }
    }
}

@OptIn(ExperimentalFoundationApi::class)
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
            val platforms = remember(allEntries) { orderedConsolePlatforms(allEntries) }
            val safeIdx = selectedIndex.coerceIn(0, platforms.lastIndex)

            LazyVerticalGrid(
                columns = if (isLandscape) GridCells.Fixed(4) else GridCells.Fixed(2),
                contentPadding = PaddingValues(
                    start = if (isLandscape) 24.dp else 20.dp,
                    end = if (isLandscape) 24.dp else 20.dp,
                    top = 6.dp,
                    bottom = 28.dp
                ),
                horizontalArrangement = Arrangement.spacedBy(if (isLandscape) 12.dp else 10.dp),
                verticalArrangement = Arrangement.spacedBy(if (isLandscape) 12.dp else 10.dp),
                modifier = Modifier.fillMaxSize()
            ) {
                itemsIndexed(platforms, key = { _, p -> p.name }) { idx, platform ->
                    val emulators = allEntries.filter {
                        !it.isHidden && it.section == HubSection.EMULATORS && it.consolePlatform == platform
                    }
                    val gameCount = allEntries.count {
                        !it.isHidden && it.section != HubSection.EMULATORS && it.consolePlatform == platform
                    }
                    val focused = controllerActive && idx == safeIdx
                    val interaction = remember(platform) { MutableInteractionSource() }
                    val shape = RoundedCornerShape(6.dp)
                    val iconShape = RoundedCornerShape(10.dp)

                    Box(
                        modifier = Modifier
                            .staggeredEnter(idx)
                            .pressAndFocusScale(interaction, focused)
                            .fillMaxWidth()
                            .aspectRatio(if (isLandscape) 1.08f else 0.94f)
                            .shadow(if (focused) 16.dp else 6.dp, shape, ambientColor = Color.Black, spotColor = Color.Black)
                            .clip(shape)
                            .prismFocusBorder(focused = focused, shape = shape)
                            .clickable(interactionSource = interaction, indication = null) {
                                onSelectIndex(idx)
                                onSelectConsole(platform)
                            }
                    ) {
                        ProceduralConsoleBackdrop(platform = platform)

                        // Top-left 42dp Console Icon Badge
                        Box(
                            modifier = Modifier
                                .align(Alignment.TopStart)
                                .padding(10.dp)
                                .size(42.dp)
                                .shadow(8.dp, iconShape, ambientColor = Color.Black, spotColor = Color.Black)
                                .clip(iconShape)
                                .background(Color(0xDC111216))
                                .border(1.dp, Color(0x40FFFFFF), iconShape),
                            contentAlignment = Alignment.Center
                        ) {
                            ConsoleVectorIcon(
                                platform = platform,
                                modifier = Modifier.size(24.dp),
                                tint = PrismColors.PureWhite
                            )
                        }

                        // Top-right EMU count status pill
                        Box(
                            modifier = Modifier
                                .align(Alignment.TopEnd)
                                .padding(10.dp)
                                .clip(CircleShape)
                                .background(if (emulators.isNotEmpty()) PrismColors.PureWhite else Color(0x78111216))
                                .border(
                                    0.5.dp,
                                    if (emulators.isNotEmpty()) PrismColors.PureWhite else PrismColors.GlassBorder,
                                    CircleShape
                                )
                                .padding(horizontal = 8.dp, vertical = 3.dp)
                        ) {
                            Text(
                                text = "${emulators.size} EMU",
                                color = if (emulators.isNotEmpty()) PrismColors.PureBlack else PrismColors.MutedZinc,
                                fontFamily = PrismFonts.JetBrainsMono,
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 9.sp
                            )
                        }

                        // Bottom Plate: Installed Emulator Icon+Name Chips + Console Title
                        Column(
                            modifier = Modifier
                                .align(Alignment.BottomStart)
                                .fillMaxWidth()
                                .padding(12.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            if (emulators.isNotEmpty()) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .horizontalScroll(rememberScrollState()),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    emulators.take(3).forEach { emu ->
                                        val emuIcon = artworks[emu.id]?.iconBitmap
                                        Row(
                                            modifier = Modifier
                                                .clip(RoundedCornerShape(6.dp))
                                                .background(Color(0xC814151A))
                                                .border(0.5.dp, Color(0x38FFFFFF), RoundedCornerShape(6.dp))
                                                .padding(horizontal = 6.dp, vertical = 4.dp),
                                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                                            verticalAlignment = Alignment.CenterVertically
                                        ) {
                                            Box(
                                                modifier = Modifier
                                                    .size(20.dp)
                                                    .clip(RoundedCornerShape(4.dp))
                                                    .background(Color(0xFF1C1D24)),
                                                contentAlignment = Alignment.Center
                                            ) {
                                                if (emuIcon != null) {
                                                    Image(
                                                        bitmap = emuIcon,
                                                        contentDescription = null,
                                                        contentScale = ContentScale.Crop,
                                                        modifier = Modifier.fillMaxSize()
                                                    )
                                                } else {
                                                    Icon(
                                                        MIcons.Rounded.SportsEsports,
                                                        null,
                                                        tint = PrismColors.PureWhite,
                                                        modifier = Modifier.size(12.dp)
                                                    )
                                                }
                                            }
                                            Text(
                                                text = emu.title,
                                                color = PrismColors.PureWhite,
                                                fontFamily = PrismFonts.Inter,
                                                fontSize = 10.sp,
                                                fontWeight = FontWeight.Medium,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis
                                            )
                                        }
                                    }
                                }
                            }

                            ConsoleTitlePlate(
                                platform = platform,
                                gameCount = gameCount,
                                emulatorCount = emulators.size
                            )
                        }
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
            val hPad = if (isLandscape) 24.dp else 20.dp

            Column(
                modifier = Modifier.fillMaxSize(),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                // Header with Console Icon + Back + Add Game
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = hPad, vertical = 4.dp),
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
                                .clip(RoundedCornerShape(6.dp))
                                .background(Color(0xFF16171C))
                                .border(0.5.dp, PrismColors.GlassBorderStrong, RoundedCornerShape(6.dp))
                                .clickable(interactionSource = backInter, indication = null) { onSelectConsole(null) }
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp)
                        ) {
                            Icon(MIcons.AutoMirrored.Rounded.ArrowBack, "Consoles", tint = PrismColors.PureWhite, modifier = Modifier.size(15.dp))
                            Text("Consoles", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp)
                        }
                        ConsoleVectorIcon(
                            platform = activeConsole,
                            modifier = Modifier.size(20.dp),
                            tint = PrismColors.PureWhite
                        )
                        Text(
                            text = activeConsole.displayName,
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Outfit,
                            fontSize = 17.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                    }

                    val addInter = remember { MutableInteractionSource() }
                    Row(
                        modifier = Modifier
                            .pressScale(addInter)
                            .clip(RoundedCornerShape(6.dp))
                            .background(PrismColors.PureWhite)
                            .clickable(interactionSource = addInter, indication = null) { onAddConsoleGame(activeConsole) }
                            .padding(horizontal = 11.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(MIcons.Rounded.Add, null, tint = PrismColors.PureBlack, modifier = Modifier.size(15.dp))
                        Text(
                            text = "Jogo ${activeConsole.shortCode}",
                            color = PrismColors.PureBlack,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = 12.sp
                        )
                    }
                }

                // Prominent Emulator Cards Section
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        text = "Emuladores (${consoleEmulators.size})",
                        color = PrismColors.OffWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontWeight = FontWeight.Medium,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(horizontal = hPad)
                    )

                    if (consoleEmulators.isNotEmpty()) {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = hPad),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            items(consoleEmulators, key = { it.id }) { emu ->
                                val emuArt = artworks[emu.id]
                                val emuInter = remember(emu.id) { MutableInteractionSource() }
                                Row(
                                    modifier = Modifier
                                        .width(244.dp)
                                        .height(82.dp)
                                        .pressScale(emuInter)
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(Color(0xFF14151A))
                                        .border(1.dp, PrismColors.GlassBorderStrong, RoundedCornerShape(8.dp))
                                        .combinedClickable(
                                            interactionSource = emuInter,
                                            indication = null,
                                            onClick = { onLaunch(emu) },
                                            onLongClick = { onEditArtwork(emu) }
                                        )
                                        .padding(horizontal = 12.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(12.dp)
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(52.dp)
                                            .clip(RoundedCornerShape(12.dp))
                                            .background(Color(0xFF1E2028))
                                            .border(0.5.dp, Color(0x33FFFFFF), RoundedCornerShape(12.dp)),
                                        contentAlignment = Alignment.Center
                                    ) {
                                        if (emuArt?.iconBitmap != null) {
                                            Image(
                                                bitmap = emuArt.iconBitmap,
                                                contentDescription = emu.title,
                                                contentScale = ContentScale.Crop,
                                                modifier = Modifier.fillMaxSize()
                                            )
                                        } else {
                                            ConsoleVectorIcon(platform = activeConsole, modifier = Modifier.size(26.dp))
                                        }
                                    }

                                    Column(
                                        modifier = Modifier.weight(1f),
                                        verticalArrangement = Arrangement.spacedBy(2.dp)
                                    ) {
                                        Text(
                                            text = emu.title,
                                            color = PrismColors.PureWhite,
                                            fontFamily = PrismFonts.Outfit,
                                            fontWeight = FontWeight.SemiBold,
                                            fontSize = 14.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                        Text(
                                            text = emu.packageName ?: activeConsole.displayName,
                                            color = PrismColors.MutedZinc,
                                            fontFamily = PrismFonts.JetBrainsMono,
                                            fontSize = 9.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                    }

                                    Box(
                                        modifier = Modifier
                                            .size(32.dp)
                                            .clip(RoundedCornerShape(6.dp))
                                            .background(PrismColors.PureWhite),
                                        contentAlignment = Alignment.Center
                                    ) {
                                        Icon(
                                            MIcons.Rounded.PlayArrow,
                                            contentDescription = "Abrir ${emu.title}",
                                            tint = PrismColors.PureBlack,
                                            modifier = Modifier.size(18.dp)
                                        )
                                    }
                                }
                            }
                        }
                    } else {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = hPad)
                                .clip(RoundedCornerShape(8.dp))
                                .background(Color(0xFF14151A))
                                .border(0.5.dp, PrismColors.GlassBorder, RoundedCornerShape(8.dp))
                                .clickable { onAddConsoleGame(activeConsole) }
                                .padding(horizontal = 14.dp, vertical = 14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            ConsoleVectorIcon(platform = activeConsole, modifier = Modifier.size(24.dp), tint = PrismColors.MutedZinc)
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "Nenhum emulador de ${activeConsole.displayName} detectado",
                                    color = PrismColors.OffWhite,
                                    fontFamily = PrismFonts.Inter,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Medium
                                )
                                Text(
                                    text = "Toque para vincular um APK ou emulador manualmente.",
                                    color = PrismColors.MutedZinc,
                                    fontFamily = PrismFonts.Inter,
                                    fontSize = 11.sp
                                )
                            }
                        }
                    }
                }

                // Console Games Section below Emulators
                if (consoleGames.isEmpty()) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = hPad)
                            .height(104.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(Color(0xFF111216))
                            .border(0.5.dp, PrismColors.GlassBorder, RoundedCornerShape(8.dp))
                            .clickable { onAddConsoleGame(activeConsole) }
                            .padding(16.dp),
                        contentAlignment = Alignment.CenterStart
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(38.dp)
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(Color(0x1EFFFFFF)),
                                contentAlignment = Alignment.Center
                            ) {
                                Icon(MIcons.Rounded.Add, null, tint = PrismColors.PureWhite, modifier = Modifier.size(20.dp))
                            }
                            Column {
                                Text(
                                    text = "Adicionar jogo ou ROM de ${activeConsole.displayName}",
                                    color = PrismColors.PureWhite,
                                    fontFamily = PrismFonts.Outfit,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Medium
                                )
                                Text(
                                    text = "Configure capa Hero, logo PNG e vincule a um dos emuladores acima.",
                                    color = PrismColors.MutedZinc,
                                    fontFamily = PrismFonts.Inter,
                                    fontSize = 11.sp
                                )
                            }
                        }
                    }
                    Spacer(Modifier.weight(1f))
                } else {
                    Text(
                        text = "Jogos de ${activeConsole.displayName} (${consoleGames.size})",
                        color = PrismColors.OffWhite,
                        fontFamily = PrismFonts.Outfit,
                        fontWeight = FontWeight.Medium,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(horizontal = hPad)
                    )
                    Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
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
}
