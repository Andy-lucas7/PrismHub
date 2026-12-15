package com.prismhub.app.ui.screens

import com.prismhub.app.ui.theme.prismButton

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
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.components.accent
import com.prismhub.app.ui.components.ProceduralConsoleBackdrop
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.pressAndFocusScale
import com.prismhub.app.ui.theme.pressScale
import com.prismhub.app.ui.theme.prismFocusBorder
import com.prismhub.app.ui.theme.staggeredEnter

/** True when [this] entry is a game of [platform], or an emulator that runs it. */
fun HubEntry.belongsTo(platform: ConsolePlatform): Boolean {
    if (consolePlatform == platform) return true
    if (section != HubSection.EMULATORS) return false
    return platform in com.prismhub.app.data.CategoryClassifier.emulatorPlatforms(
        packageName.orEmpty().lowercase(), title.lowercase()
    )
}

/**
 * Cards of the Consoles tab, grouped by maker. By default only the consoles you have an
 * emulator or a game for; the last card (null) switches to every console and back.
 */
fun consoleOverviewItems(allEntries: List<HubEntry>, showAll: Boolean): List<ConsolePlatform?> {
    val visible = allEntries.filter { !it.isHidden }
    val all = ConsolePlatform.ordered +
        (if (visible.any { it.consolePlatform == ConsolePlatform.RETRO }) listOf(ConsolePlatform.RETRO) else emptyList())
    val mine = all.filter { p -> visible.any { it.belongsTo(p) } }
    if (mine.isEmpty() || mine.size == all.size) return all
    return (if (showAll) all else mine) + listOf(null)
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
    showAllConsoles: Boolean = false,
    onToggleShowAll: () -> Unit = {},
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
            val platforms = remember(allEntries, showAllConsoles) { consoleOverviewItems(allEntries, showAllConsoles) }
            val safeIdx = selectedIndex.coerceIn(0, platforms.lastIndex)

            LazyVerticalGrid(
                columns = if (isLandscape) GridCells.Fixed(4) else GridCells.Fixed(2),
                contentPadding = PaddingValues(
                    start = if (isLandscape) 8.dp else 20.dp,
                    end = if (isLandscape) 24.dp else 20.dp,
                    top = 6.dp,
                    bottom = 28.dp
                ),
                horizontalArrangement = Arrangement.spacedBy(if (isLandscape) 12.dp else 10.dp),
                verticalArrangement = Arrangement.spacedBy(if (isLandscape) 12.dp else 10.dp),
                modifier = Modifier.fillMaxSize()
            ) {
                itemsIndexed(platforms, key = { _, p -> p?.name ?: "toggle" }) { idx, item ->
                    if (item == null) {
                        // "Ver todos" / back to only yours
                        val focusedToggle = controllerActive && idx == safeIdx
                        val tInter = remember { MutableInteractionSource() }
                        Box(
                            modifier = Modifier
                                .staggeredEnter(idx)
                                .pressAndFocusScale(tInter, focusedToggle)
                                .fillMaxWidth()
                                .aspectRatio(if (isLandscape) 1.08f else 0.94f)
                                .clip(PrismShapes.Tile)
                                .background(if (focusedToggle) PrismColors.PureWhite else Color(0x14FFFFFF))
                                .prismFocusBorder(focused = focusedToggle, shape = PrismShapes.Tile, idleColor = Color(0x33FFFFFF))
                                .clickable(interactionSource = tInter, indication = null) {
                                    onSelectIndex(idx)
                                    onToggleShowAll()
                                },
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                if (showAllConsoles) "Mostrar só os meus" else "Ver todos os consoles",
                                color = if (focusedToggle) Color.Black else PrismColors.PureWhite,
                                fontFamily = PrismFonts.Outfit,
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 15.sp,
                                textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                                modifier = Modifier.padding(14.dp)
                            )
                        }
                        return@itemsIndexed
                    }
                    val platform: ConsolePlatform = item
                    val emulators = allEntries.filter {
                        !it.isHidden && it.section == HubSection.EMULATORS && it.belongsTo(platform)
                    }
                    val gameCount = allEntries.count {
                        !it.isHidden && it.section != HubSection.EMULATORS && it.consolePlatform == platform
                    }
                    val focused = controllerActive && idx == safeIdx
                    val interaction = remember(platform) { MutableInteractionSource() }
                    val shape = PrismShapes.Tile
                    val iconShape = RoundedCornerShape(10.dp)

                    Box(
                        modifier = Modifier
                            .staggeredEnter(idx)
                            .pressAndFocusScale(interaction, focused)
                            .fillMaxWidth()
                            .aspectRatio(if (isLandscape) 1.08f else 0.94f)
                            .shadow(if (focused) 16.dp else 6.dp, shape, ambientColor = Color.Black, spotColor = Color.Black)
                            .clip(shape)
                            .prismFocusBorder(focused = focused, shape = shape, idleColor = platform.accent.copy(alpha = 0.35f))
                            .clickable(interactionSource = interaction, indication = null) {
                                onSelectIndex(idx)
                                onSelectConsole(platform)
                            }
                    ) {
                        ProceduralConsoleBackdrop(platform = platform)

                        // One column, top to bottom: nothing can overlap however tall the text gets
                        Column(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(14.dp)
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                ConsolePlatformBadge(
                                    platform = platform,
                                    size = 40.dp,
                                    tile = true,
                                    modifier = Modifier.shadow(10.dp, iconShape, ambientColor = Color.Black, spotColor = platform.accent)
                                )
                                // Only the console's white icon here (the emulator app icons are gone)
                            }
                            Spacer(Modifier.weight(1f))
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
                !it.isHidden && it.section == HubSection.EMULATORS && it.belongsTo(activeConsole)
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
                                .prismButton(onClick = { onSelectConsole(null) }, shape = PrismShapes.Control, interactionSource = backInter)
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp)
                        ) {
                            Icon(MIcons.AutoMirrored.Rounded.ArrowBack, "Consoles", tint = PrismColors.PureWhite, modifier = Modifier.size(15.dp))
                            Text("Consoles", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp)
                        }
                        ConsolePlatformBadge(platform = activeConsole, size = 28.dp, tile = true)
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
                            .prismButton(onClick = { onAddConsoleGame(activeConsole) }, shape = PrismShapes.Pill, interactionSource = addInter)
                            .background(activeConsole.accent.copy(alpha = 0.55f))
                            .padding(horizontal = 14.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(MIcons.Rounded.Add, null, tint = PrismColors.PureWhite, modifier = Modifier.size(15.dp))
                        Text(
                            text = "Jogo ${activeConsole.shortCode}",
                            color = PrismColors.PureWhite,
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
                                        .prismButton(
                                            onClick = { onLaunch(emu) },
                                            onLongClick = { onEditArtwork(emu) },
                                            shape = PrismShapes.Tile,
                                            interactionSource = emuInter,
                                            focusedScale = 1.04f
                                        )
                                        .padding(horizontal = 12.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(12.dp)
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(52.dp)
                                            .clip(RoundedCornerShape(12.dp))
                                            .background(Color(0xFF1E2028)),
                                        contentAlignment = Alignment.Center
                                    ) {
                                        // The console's own white icon, not the emulator app's icon
                                        ConsoleVectorIcon(platform = activeConsole, modifier = Modifier.size(30.dp))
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
                                            .size(34.dp)
                                            .clip(PrismShapes.Pill)
                                            .background(activeConsole.accent),
                                        contentAlignment = Alignment.Center
                                    ) {
                                        Icon(
                                            MIcons.Rounded.PlayArrow,
                                            contentDescription = "Abrir ${emu.title}",
                                            tint = PrismColors.PureWhite,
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
                                .prismButton(onClick = { onAddConsoleGame(activeConsole) }, shape = PrismShapes.Control, focusedScale = 1.02f)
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
                            .prismButton(onClick = { onAddConsoleGame(activeConsole) }, shape = PrismShapes.Control, focusedScale = 1.02f)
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
                                    .clip(PrismShapes.Control)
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
                            // PS5's full-bleed stage needs the whole screen; inside the console
                            // panel it is rendered as the carousel instead.
                            HubLayoutMode.CAROUSEL, HubLayoutMode.PS5 -> CarouselViewport(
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
                            HubLayoutMode.SHELF -> ShelfViewport(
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
                            HubLayoutMode.ORBIT -> OrbitViewport(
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
                        }
                    }
                }
            }
        }
    }
}

/** Overlapping app icons of the installed emulators + count pill in the platform colour. */
@Suppress("unused")
@Composable
private fun EmulatorStack(
    emulators: List<HubEntry>,
    artworks: Map<String, EntryArtworkBundle>,
    accent: Color
) {
    if (emulators.isEmpty()) {
        Text(
            text = "Sem emulador",
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.Inter,
            fontWeight = FontWeight.Medium,
            fontSize = 10.sp,
            modifier = Modifier
                .clip(CircleShape)
                .background(Color(0x66000000))
                .padding(horizontal = 9.dp, vertical = 4.dp)
        )
        return
    }
    Row(
        modifier = Modifier
            .clip(CircleShape)
            .background(Color(0x8C000000))
            .border(1.dp, accent.copy(alpha = 0.55f), CircleShape)
            .padding(start = 4.dp, end = 10.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy((-6).dp)
    ) {
        emulators.take(3).forEach { emu ->
            val icon = artworks[emu.id]?.iconBitmap
            Box(
                modifier = Modifier
                    .size(22.dp)
                    .clip(CircleShape)
                    .background(Color(0xFF1C1D24))
                    .border(1.5.dp, Color(0xFF0D0D0F), CircleShape),
                contentAlignment = Alignment.Center
            ) {
                if (icon != null) {
                    Image(bitmap = icon, contentDescription = emu.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                } else {
                    Icon(MIcons.Rounded.SportsEsports, null, tint = PrismColors.PureWhite, modifier = Modifier.size(12.dp))
                }
            }
        }
        Text(
            text = "${emulators.size}",
            color = PrismColors.PureWhite,
            fontFamily = PrismFonts.Inter,
            fontWeight = FontWeight.SemiBold,
            fontSize = 11.sp,
            modifier = Modifier.padding(start = 12.dp)
        )
    }
}
