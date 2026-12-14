package com.prismhub.app.ui.screens

import android.content.res.Configuration
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.input.ControllerNavigationMath
import com.prismhub.app.input.ControllerNavigator
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.ui.GamesSubFilter
import com.prismhub.app.ui.HubViewModel
import com.prismhub.app.ui.components.ControllerLegendBar
import com.prismhub.app.ui.components.LaunchPortalController
import com.prismhub.app.ui.components.LaunchPortalOverlay
import com.prismhub.app.ui.components.PrismHeroIntro
import com.prismhub.app.ui.components.PrismTopChrome
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.frostedChrome
import kotlinx.coroutines.delay

@Composable
fun PrismHubAppRoot(
    viewModel: HubViewModel,
    controllerNavigator: ControllerNavigator
) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val reducedMotion = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }

    var showIntro by remember { mutableStateOf(!reducedMotion) }
    var introEnterSignal by remember { mutableIntStateOf(0) }

    val entries by viewModel.entries.collectAsStateWithLifecycle()
    val section by viewModel.section.collectAsStateWithLifecycle()
    val selectedConsole by viewModel.selectedConsole.collectAsStateWithLifecycle()
    val gamesFilter by viewModel.gamesFilter.collectAsStateWithLifecycle()
    val searchQuery by viewModel.searchQuery.collectAsStateWithLifecycle()
    val selectedIndex by viewModel.selectedIndex.collectAsStateWithLifecycle()
    val layoutMode by viewModel.layoutMode.collectAsStateWithLifecycle()
    val showDemo by viewModel.showDemoEntries.collectAsStateWithLifecycle()
    val visibleItems by viewModel.visibleSectionItems.collectAsStateWithLifecycle()
    val artworks by viewModel.artworks.collectAsStateWithLifecycle()
    val toastMessage by viewModel.toastMessage.collectAsStateWithLifecycle()

    val connectedController by controllerNavigator.connectedControllerName.collectAsStateWithLifecycle()
    val controllerActive by controllerNavigator.lastInputWasController.collectAsStateWithLifecycle()

    var searchVisible by remember { mutableStateOf(false) }
    var modalTarget by remember { mutableStateOf<HubEntry?>(null) }
    var showAddModal by remember { mutableStateOf(false) }
    var addConsolePreset by remember { mutableStateOf<ConsolePlatform?>(null) }
    var showSettings by remember { mutableStateOf(false) }

    val cardBounds = remember { mutableStateMapOf<String, Rect>() }
    val portalController = remember(scope) { LaunchPortalController(scope) }

    LaunchedEffect(toastMessage) {
        if (toastMessage != null) {
            delay(2400L)
            viewModel.clearToast()
        }
    }

    val config = LocalConfiguration.current
    val isLandscape = config.orientation == Configuration.ORIENTATION_LANDSCAPE ||
        config.screenWidthDp > config.screenHeightDp

    // Active items list depends on whether we are inside Consoles or a regular section
    val activeListForNavigation: List<HubEntry> = remember(section, selectedConsole, entries, visibleItems) {
        if (section == HubSection.CONSOLES && selectedConsole != null) {
            entries.filter { !it.isHidden && it.section != HubSection.EMULATORS && it.consolePlatform == selectedConsole }
        } else {
            visibleItems
        }
    }

    fun triggerLaunch(entry: HubEntry) {
        val snap = artworks[entry.id]?.heroBitmap
        val corner = when (layoutMode) {
            HubLayoutMode.GRID -> 20f
            HubLayoutMode.CAROUSEL -> if (isLandscape) 22f else 28f
            HubLayoutMode.PS5 -> 0f
        }
        portalController.launch(
            snap = snap,
            rect = cardBounds[entry.id],
            cornerDp = corner,
            reducedMotion = reducedMotion || layoutMode == HubLayoutMode.PS5,
            onDispatchLaunch = { viewModel.launchEntry(entry) }
        )
    }

    fun openAddModal(consolePreset: ConsolePlatform? = null) {
        modalTarget = null
        addConsolePreset = consolePreset
        showAddModal = true
    }

    fun openEditModal(entry: HubEntry) {
        modalTarget = entry
        addConsolePreset = entry.consolePlatform
        showAddModal = true
    }

    // Unified Controller Action Handler
    LaunchedEffect(
        showIntro, showAddModal, showSettings, section, selectedConsole,
        layoutMode, selectedIndex, activeListForNavigation, isLandscape
    ) {
        controllerNavigator.actions.collect { action ->
            if (showIntro) {
                if (action == ControllerAction.PRIMARY_LAUNCH || action == ControllerAction.OPEN_SETTINGS) {
                    introEnterSignal++
                }
                return@collect
            }

            if (showAddModal || showSettings) {
                if (action == ControllerAction.BACK_OR_DISMISS) {
                    showAddModal = false
                    showSettings = false
                }
                return@collect
            }

            when (action) {
                ControllerAction.PREV_SECTION -> {
                    val prev = ControllerNavigationMath.cycleEnum(section, HubSection.entries, forward = false)
                    viewModel.selectSection(prev)
                }
                ControllerAction.NEXT_SECTION -> {
                    val next = ControllerNavigationMath.cycleEnum(section, HubSection.entries, forward = true)
                    viewModel.selectSection(next)
                }
                ControllerAction.CYCLE_LAYOUT -> {
                    val next = ControllerNavigationMath.cycleEnum(layoutMode, HubLayoutMode.entries, forward = true)
                    viewModel.setLayoutMode(next)
                }
                ControllerAction.ADD_GAME_APK -> openAddModal(selectedConsole)
                ControllerAction.OPEN_SETTINGS -> showSettings = true
                ControllerAction.BACK_OR_DISMISS -> {
                    if (section == HubSection.CONSOLES && selectedConsole != null) {
                        viewModel.selectConsole(null)
                    } else if (searchVisible) {
                        searchVisible = false
                        viewModel.setSearchQuery("")
                    }
                }
                ControllerAction.EDIT_STEAM_ARTWORK -> {
                    if (section == HubSection.CONSOLES && selectedConsole == null) return@collect
                    activeListForNavigation.getOrNull(selectedIndex)?.let { openEditModal(it) }
                }
                ControllerAction.PRIMARY_LAUNCH -> {
                    if (section == HubSection.CONSOLES && selectedConsole == null) {
                        val plat = ConsolePlatform.entries.getOrNull(selectedIndex)
                        if (plat != null) viewModel.selectConsole(plat)
                    } else {
                        activeListForNavigation.getOrNull(selectedIndex)?.let { triggerLaunch(it) }
                    }
                }
                ControllerAction.MOVE_LEFT,
                ControllerAction.MOVE_RIGHT,
                ControllerAction.MOVE_UP,
                ControllerAction.MOVE_DOWN -> {
                    if (section == HubSection.CONSOLES && selectedConsole == null) {
                        val cols = if (isLandscape) 3 else 2
                        val next = ControllerNavigationMath.stepGridIndex(
                            current = selectedIndex,
                            action = action,
                            count = ConsolePlatform.entries.size,
                            columns = cols
                        )
                        viewModel.setSelectedIndex(next)
                    } else {
                        val count = activeListForNavigation.size
                        val next = if (layoutMode == HubLayoutMode.GRID) {
                            val cols = if (isLandscape) 3 else 2
                            ControllerNavigationMath.stepGridIndex(selectedIndex, action, count, cols)
                        } else {
                            ControllerNavigationMath.stepLinearIndex(selectedIndex, action, count)
                        }
                        viewModel.setSelectedIndex(next)
                    }
                }
            }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(PrismColors.PureBlack)
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        awaitPointerEvent(PointerEventPass.Initial)
                        controllerNavigator.notifyTouchInteraction()
                    }
                }
            }
    ) {
        // 1. Pre-blurred Low-Res Ambient Wallpaper Glow (Carousel & Grid; PS5 draws full hero stage)
        val focusedItem = activeListForNavigation.getOrNull(selectedIndex.coerceIn(0, (activeListForNavigation.size - 1).coerceAtLeast(0)))
        val ambientBmp = focusedItem?.let { artworks[it.id]?.ambientBitmap }
        if (layoutMode != HubLayoutMode.PS5) {
            Crossfade(
                targetState = ambientBmp,
                animationSpec = tween(PrismMotion.Duration.BASE),
                label = "HubAmbientCrossfade"
            ) { img ->
                if (img != null) {
                    Image(
                        bitmap = img,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .fillMaxSize()
                            .alpha(0.36f)
                    )
                }
            }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color(0x9E000000))
            )
        }

        // 2. Main Hub Layout
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
        ) {
            val headerCount = if (section == HubSection.CONSOLES && selectedConsole == null) {
                ConsolePlatform.entries.size
            } else {
                activeListForNavigation.size
            }

            PrismTopChrome(
                isLandscape = isLandscape,
                section = section,
                layoutMode = layoutMode,
                itemCount = headerCount,
                connectedController = connectedController,
                searchQuery = searchQuery,
                searchVisible = searchVisible,
                onSelectSection = { viewModel.selectSection(it) },
                onSelectLayout = { viewModel.setLayoutMode(it) },
                onToggleSearch = {
                    searchVisible = !searchVisible
                    if (!searchVisible) viewModel.setSearchQuery("")
                },
                onSearchChange = { viewModel.setSearchQuery(it) },
                onAddClick = { openAddModal(selectedConsole) },
                onReplayIntro = { showIntro = true },
                onOpenSettings = { showSettings = true }
            )

            // Sub-filter row inside Jogos (Todos · Loja · Ports & APKs · Favoritos)
            if (section == HubSection.GAMES) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = if (isLandscape) 22.dp else 16.dp, vertical = 2.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    GamesSubFilter.entries.forEach { filter ->
                        val active = gamesFilter == filter
                        Box(
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(if (active) PrismColors.PureWhite else Color(0x331B1B22))
                                .border(1.dp, if (active) PrismColors.PureWhite else PrismColors.GlassBorder, CircleShape)
                                .clickable { viewModel.setGamesFilter(filter) }
                                .padding(horizontal = 12.dp, vertical = 5.dp)
                        ) {
                            Text(
                                text = filter.label,
                                color = if (active) PrismColors.PureBlack else PrismColors.MutedZinc,
                                fontFamily = PrismFonts.Inter,
                                fontSize = 11.sp,
                                fontWeight = if (active) FontWeight.Bold else FontWeight.Medium
                            )
                        }
                    }
                }
                Spacer(Modifier.height(4.dp))
            }

            // Viewport Stage
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
            ) {
                AnimatedContent(
                    targetState = section to layoutMode,
                    transitionSpec = {
                        if (reducedMotion) {
                            fadeIn(PrismMotion.fastTween()) togetherWith fadeOut(PrismMotion.fastTween())
                        } else {
                            (fadeIn(PrismMotion.baseTween()) + scaleIn(PrismMotion.baseTween(), initialScale = PrismMotion.Scale.ENTER)) togetherWith
                                (fadeOut(PrismMotion.fastTween()) + scaleOut(PrismMotion.fastTween(), targetScale = PrismMotion.Scale.ENTER))
                        }
                    },
                    label = "HubSectionLayoutTransition",
                    modifier = Modifier.fillMaxSize()
                ) { (activeSection, activeLayout) ->
                    if (activeSection == HubSection.CONSOLES) {
                        ConsolesScreenSection(
                            allEntries = entries,
                            selectedConsole = selectedConsole,
                            selectedIndex = selectedIndex,
                            layoutMode = activeLayout,
                            isLandscape = isLandscape,
                            controllerActive = controllerActive,
                            artworks = artworks,
                            cardBounds = cardBounds,
                            onSelectConsole = { viewModel.selectConsole(it) },
                            onSelectIndex = { viewModel.setSelectedIndex(it) },
                            onLaunch = ::triggerLaunch,
                            onEditArtwork = ::openEditModal,
                            onToggleFavorite = { viewModel.toggleFavorite(it) },
                            onAddConsoleGame = { plat -> openAddModal(plat) }
                        )
                    } else if (visibleItems.isEmpty()) {
                        EmptyHubState(
                            section = activeSection,
                            onAddClick = { openAddModal(null) }
                        )
                    } else {
                        when (activeLayout) {
                            HubLayoutMode.CAROUSEL -> CarouselViewport(
                                items = visibleItems,
                                selectedIndex = selectedIndex,
                                isLandscape = isLandscape,
                                artworks = artworks,
                                cardBounds = cardBounds,
                                onSelectIndex = { viewModel.setSelectedIndex(it) },
                                onLaunch = ::triggerLaunch,
                                onEditArtwork = ::openEditModal
                            )
                            HubLayoutMode.PS5 -> Ps5Viewport(
                                items = visibleItems,
                                selectedIndex = selectedIndex,
                                isLandscape = isLandscape,
                                artworks = artworks,
                                cardBounds = cardBounds,
                                onSelectIndex = { viewModel.setSelectedIndex(it) },
                                onLaunch = ::triggerLaunch,
                                onEditArtwork = ::openEditModal,
                                onToggleFavorite = { viewModel.toggleFavorite(it) }
                            )
                            HubLayoutMode.GRID -> GridViewport(
                                items = visibleItems,
                                selectedIndex = selectedIndex,
                                isLandscape = isLandscape,
                                controllerActive = controllerActive,
                                artworks = artworks,
                                cardBounds = cardBounds,
                                onSelectIndex = { viewModel.setSelectedIndex(it) },
                                onLaunch = ::triggerLaunch,
                                onEditArtwork = ::openEditModal
                            )
                        }
                    }
                }

                // Bottom Touch + Gamepad Action Dock
                val canEditFocused = (section != HubSection.CONSOLES || selectedConsole != null) && focusedItem != null
                val primaryLabel = when {
                    section == HubSection.CONSOLES && selectedConsole == null -> "Abrir Console"
                    focusedItem != null && !focusedItem.isInstalled && !focusedItem.apkPathOrUri.isNullOrBlank() -> "Instalar"
                    else -> "Jogar"
                }

                ControllerLegendBar(
                    primaryLabel = primaryLabel,
                    canEditSteam = canEditFocused,
                    showBackHint = section == HubSection.CONSOLES && selectedConsole != null,
                    onPrimary = {
                        if (section == HubSection.CONSOLES && selectedConsole == null) {
                            ConsolePlatform.entries.getOrNull(selectedIndex)?.let { viewModel.selectConsole(it) }
                        } else {
                            focusedItem?.let { triggerLaunch(it) }
                        }
                    },
                    onEditSteam = { focusedItem?.let { openEditModal(it) } },
                    onAddApk = { openAddModal(selectedConsole) },
                    onCycleLayout = {
                        val next = ControllerNavigationMath.cycleEnum(layoutMode, HubLayoutMode.entries, forward = true)
                        viewModel.setLayoutMode(next)
                    },
                    onBack = { viewModel.selectConsole(null) },
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(bottom = 10.dp, start = 16.dp, end = 16.dp)
                )
            }
        }

        // 3. Toast Pill
        AnimatedVisibility(
            visible = toastMessage != null,
            enter = fadeIn(PrismMotion.fastTween()),
            exit = fadeOut(PrismMotion.fastTween()),
            modifier = Modifier
                .align(Alignment.TopCenter)
                .statusBarsPadding()
                .padding(top = 64.dp)
        ) {
            Box(
                modifier = Modifier
                    .frostedChrome(shape = CircleShape, dense = true, elevation = 16.dp)
                    .padding(horizontal = 18.dp, vertical = 9.dp)
            ) {
                Text(
                    text = toastMessage.orEmpty(),
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium
                )
            }
        }

        // 4. Steam Artwork & APK Modal
        if (showAddModal) {
            val installedEmulators = remember(entries) {
                entries.filter { it.section == HubSection.EMULATORS && !it.isHidden }
            }
            AddEditGameModal(
                initialEntry = modalTarget,
                defaultSection = section,
                defaultConsole = addConsolePreset,
                installedEmulators = installedEmulators,
                isLandscape = isLandscape,
                onDismiss = { showAddModal = false },
                onSave = { saved ->
                    viewModel.saveEntry(saved)
                    showAddModal = false
                },
                onDelete = { toDelete ->
                    viewModel.removeEntry(toDelete)
                    showAddModal = false
                }
            )
        }

        // 5. Settings Dialog
        if (showSettings) {
            PrismSettingsDialog(
                showDemo = showDemo,
                onToggleDemo = { viewModel.setShowDemo(it) },
                onRescan = {
                    viewModel.refreshLibrary()
                    showSettings = false
                },
                onRestoreHidden = {
                    viewModel.unhideAllEntries()
                    showSettings = false
                },
                onReplayIntro = {
                    showSettings = false
                    showIntro = true
                },
                onDismiss = { showSettings = false }
            )
        }

        // 6. Launch Portal Expand Overlay
        LaunchPortalOverlay(controller = portalController, reducedMotion = reducedMotion)

        // 7. Holographic PrismHub Intro (1x per session, replayable)
        if (showIntro) {
            PrismHeroIntro(
                controllerEnterSignal = introEnterSignal,
                onEnterComplete = { showIntro = false }
            )
        }
    }
}

@Composable
private fun EmptyHubState(
    section: HubSection,
    onAddClick: () -> Unit
) {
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
                text = "Nenhum item em ${section.label}",
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Outfit,
                fontWeight = FontWeight.SemiBold,
                fontSize = 18.sp
            )
            Text(
                text = "Adicione um APK de port/recomp ou configure capa & logo estilo Steam.",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.Inter,
                fontSize = 12.sp
            )
            Row(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(PrismColors.PureWhite)
                    .clickable(onClick = onAddClick)
                    .padding(horizontal = 18.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(MIcons.Rounded.Add, null, tint = PrismColors.PureBlack, modifier = Modifier.size(18.dp))
                Text(
                    text = "Adicionar Jogo / APK",
                    color = PrismColors.PureBlack,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp
                )
            }
        }
    }
}

@Composable
private fun PrismSettingsDialog(
    showDemo: Boolean,
    onToggleDemo: (Boolean) -> Unit,
    onRescan: () -> Unit,
    onRestoreHidden: () -> Unit,
    onReplayIntro: () -> Unit,
    onDismiss: () -> Unit
) {
    Dialog(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .frostedChrome(shape = RoundedCornerShape(24.dp), dense = true, elevation = 24.dp, borderColor = PrismColors.GlassBorderStrong)
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "PrismHub · Hub",
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.Bold,
                    fontSize = 18.sp
                )
                Icon(
                    MIcons.Rounded.Close,
                    contentDescription = "Fechar",
                    tint = PrismColors.MutedZinc,
                    modifier = Modifier
                        .size(20.dp)
                        .clickable(onClick = onDismiss)
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Vitrine Demo", color = PrismColors.PureWhite, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    Text("Mostrar exemplos de Recomp, GameHub, Switch 1/2, PC, PS3, PS4", color = PrismColors.MutedZinc, fontSize = 11.sp)
                }
                Switch(
                    checked = showDemo,
                    onCheckedChange = onToggleDemo,
                    colors = SwitchDefaults.colors(
                        checkedThumbColor = PrismColors.PureBlack,
                        checkedTrackColor = PrismColors.PureWhite,
                        uncheckedThumbColor = PrismColors.MutedZinc,
                        uncheckedTrackColor = PrismColors.TrackZinc
                    )
                )
            }

            SettingsActionRow(icon = MIcons.Rounded.Refresh, title = "Reescanear apps, emuladores e hubs", onClick = onRescan)
            SettingsActionRow(icon = MIcons.Rounded.Visibility, title = "Restaurar itens removidos/ocultos", onClick = onRestoreHidden)
            SettingsActionRow(icon = MIcons.Rounded.AutoAwesome, title = "Rever abertura holográfica", onClick = onReplayIntro)
        }
    }
}

@Composable
private fun SettingsActionRow(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Color(0x1EFFFFFF))
            .border(1.dp, PrismColors.GlassBorder, RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Icon(icon, null, tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
        Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
    }
}
