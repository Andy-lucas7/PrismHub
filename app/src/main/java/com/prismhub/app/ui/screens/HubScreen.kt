package com.prismhub.app.ui.screens

import android.content.res.Configuration
import androidx.activity.compose.BackHandler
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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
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
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.GamesSubFilter
import com.prismhub.app.ui.HubViewModel
import com.prismhub.app.ui.components.ControllerLegendBar
import com.prismhub.app.ui.components.LaunchPortalController
import com.prismhub.app.ui.components.LaunchPortalOverlay
import com.prismhub.app.ui.components.PrismHeroIntro
import com.prismhub.app.ui.components.PrismTopChrome
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismShapes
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

    // Instant startup into the clean game hub (replayable via Settings menu)
    var showIntro by remember { mutableStateOf(false) }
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

    LaunchedEffect(toastMessage?.id) {
        if (toastMessage != null) {
            delay(2400L)
            viewModel.clearToast()
        }
    }

    val config = LocalConfiguration.current
    val isLandscape = config.orientation == Configuration.ORIENTATION_LANDSCAPE ||
        config.screenWidthDp > config.screenHeightDp

    val activeListForNavigation: List<HubEntry> = remember(section, selectedConsole, entries, visibleItems) {
        if (section == HubSection.CONSOLES && selectedConsole != null) {
            entries.filter { !it.isHidden && it.section != HubSection.EMULATORS && it.consolePlatform == selectedConsole }
        } else {
            visibleItems
        }
    }

    fun triggerLaunch(entry: HubEntry) {
        val snap = artworks[entry.id]?.heroBitmap
        portalController.launch(
            snap = snap,
            rect = cardBounds[entry.id],
            cornerDp = 6f,
            reducedMotion = reducedMotion || (layoutMode == HubLayoutMode.PS5 && section != HubSection.CONSOLES),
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

    // Keep the selection valid when the list shrinks (item removed/hidden, filter, rescan)
    val navCount = if (section == HubSection.CONSOLES && selectedConsole == null) {
        ConsolePlatform.entries.size
    } else {
        activeListForNavigation.size
    }
    LaunchedEffect(navCount) {
        if (navCount > 0 && selectedIndex > navCount - 1) viewModel.setSelectedIndex(navCount - 1)
    }

    // Android Back: close overlays / search / console drill-down before leaving the app
    BackHandler(enabled = !showIntro && (searchVisible || (section == HubSection.CONSOLES && selectedConsole != null))) {
        if (section == HubSection.CONSOLES && selectedConsole != null) {
            viewModel.selectConsole(null)
        } else {
            searchVisible = false
            viewModel.setSearchQuery("")
        }
    }

    // Unified Controller Action Handler.
    // Collect ONCE and read the latest state through rememberUpdatedState: restarting the
    // collector on every selection change dropped gamepad events emitted in between.
    val handleControllerAction by rememberUpdatedState<(ControllerAction) -> Unit> { action ->
        run {
            if (showIntro) {
                if (action == ControllerAction.PRIMARY_LAUNCH || action == ControllerAction.OPEN_SETTINGS) {
                    introEnterSignal++
                }
                return@run
            }

            if (showAddModal || showSettings) {
                if (action == ControllerAction.BACK_OR_DISMISS) {
                    showAddModal = false
                    showSettings = false
                }
                return@run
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
                    if (section == HubSection.CONSOLES && selectedConsole == null) return@run
                    activeListForNavigation.getOrNull(selectedIndex)?.let { openEditModal(it) }
                }
                ControllerAction.PRIMARY_LAUNCH -> {
                    if (section == HubSection.CONSOLES && selectedConsole == null) {
                        val plat = orderedConsolePlatforms(entries).getOrNull(selectedIndex)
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
                        val cols = if (isLandscape) 4 else 2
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
                            val cols = if (isLandscape) 4 else 2
                            ControllerNavigationMath.stepGridIndex(selectedIndex, action, count, cols)
                        } else {
                            ControllerNavigationMath.stepLinearIndex(selectedIndex, action, count)
                        }
                        viewModel.setSelectedIndex(next)
                    }
                }
            }
            Unit
        }
    }
    LaunchedEffect(controllerNavigator) {
        controllerNavigator.actions.collect { handleControllerAction(it) }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(PrismColors.MatteCarbon)
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        awaitPointerEvent(PointerEventPass.Initial)
                        controllerNavigator.notifyTouchInteraction()
                    }
                }
            }
    ) {
        // Subtle pre-blurred ambient wash behind dark matte surface
        val focusedItem = activeListForNavigation.getOrNull(
            selectedIndex.coerceIn(0, (activeListForNavigation.size - 1).coerceAtLeast(0))
        )
        val ambientBmp = focusedItem?.let { artworks[it.id]?.ambientBitmap }
        val fullBleedStage = layoutMode == HubLayoutMode.PS5 && section != HubSection.CONSOLES
        if (!fullBleedStage) {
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
                            .alpha(0.20f)
                    )
                }
            }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            0.0f to Color(0xCC0B0C0E),
                            0.4f to Color(0xBA0B0C0E),
                            1.0f to Color(0xF50B0C0E)
                        )
                    )
            )
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
        ) {
            PrismTopChrome(
                isLandscape = isLandscape,
                section = section,
                layoutMode = layoutMode,
                favoritesOnly = section == HubSection.GAMES && gamesFilter == GamesSubFilter.FAVORITES,
                connectedController = connectedController,
                searchQuery = searchQuery,
                searchVisible = searchVisible,
                onSelectSection = { viewModel.selectSection(it) },
                onSelectLayout = { viewModel.setLayoutMode(it) },
                onToggleFavorites = {
                    if (section != HubSection.GAMES) viewModel.selectSection(HubSection.GAMES)
                    val next = if (gamesFilter == GamesSubFilter.FAVORITES) GamesSubFilter.ALL else GamesSubFilter.FAVORITES
                    viewModel.setGamesFilter(next)
                },
                onToggleSearch = {
                    searchVisible = !searchVisible
                    if (!searchVisible) viewModel.setSearchQuery("")
                },
                onSearchChange = { viewModel.setSearchQuery(it) },
                onAddClick = { openAddModal(selectedConsole) },
                onOpenSettings = { showSettings = true }
            )

            // Games sub-filters as a visible chip row (was hidden inside the Options dialog)
            AnimatedVisibility(visible = section == HubSection.GAMES && !(isLandscape && layoutMode == HubLayoutMode.PS5)) {
                val counts = remember(entries) {
                    val games = entries.filter {
                        !it.isHidden && (it.section == HubSection.GAMES || it.section == HubSection.CONSOLES)
                    }
                    mapOf(
                        GamesSubFilter.ALL to games.size,
                        GamesSubFilter.STORE to games.count { it.sourceOrigin == SourceOrigin.OFFICIAL_STORE },
                        GamesSubFilter.RECOMP_PORTS to games.count { it.sourceOrigin == SourceOrigin.RECOMP_PORT_APK },
                        GamesSubFilter.FAVORITES to games.count { it.isFavorite }
                    )
                }
                GamesFilterRow(
                    current = gamesFilter,
                    counts = counts,
                    horizontalPadding = if (isLandscape) 24.dp else 20.dp,
                    onSelect = { viewModel.setGamesFilter(it) }
                )
            }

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
                                onEditArtwork = ::openEditModal,
                                onToggleFavorite = { viewModel.toggleFavorite(it) },
                                reducedMotion = reducedMotion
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

                // Minimal gamepad prompt ONLY when physical controller input is active (zero clutter in touch mode)
                if (controllerActive) {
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
                                orderedConsolePlatforms(entries).getOrNull(selectedIndex)?.let { viewModel.selectConsole(it) }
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
                            .align(Alignment.BottomEnd)
                            .padding(bottom = 10.dp, end = 16.dp)
                    )
                }
            }
        }

        // Toast Pill
        AnimatedVisibility(
            visible = toastMessage != null,
            enter = fadeIn(PrismMotion.fastTween()),
            exit = fadeOut(PrismMotion.fastTween()),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .navigationBarsPadding()
                .padding(bottom = if (controllerActive) 64.dp else 24.dp)
        ) {
            Box(
                modifier = Modifier
                    .frostedChrome(shape = PrismShapes.Pill, dense = true, elevation = 14.dp)
                    .padding(horizontal = 16.dp, vertical = 8.dp)
            ) {
                Text(
                    text = toastMessage?.text.orEmpty(),
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium
                )
            }
        }

        // Steam Artwork & APK Modal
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
                },
                libraryPackages = remember(entries) {
                    entries.filter { !it.isHidden }.mapNotNull { it.packageName }.toSet()
                }
            )
        }

        // Settings & Filters Dialog
        if (showSettings) {
            PrismSettingsDialog(
                gamesFilter = gamesFilter,
                onSelectFilter = {
                    viewModel.selectSection(HubSection.GAMES)
                    viewModel.setGamesFilter(it)
                    showSettings = false
                },
                showDemo = showDemo,
                onToggleDemo = { viewModel.setShowDemo(it) },
                onRescan = {
                    viewModel.refreshLibrary(forceArtworkRefresh = true)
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

        LaunchPortalOverlay(controller = portalController, reducedMotion = reducedMotion)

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
                    .clip(PrismShapes.Control)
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
    gamesFilter: GamesSubFilter,
    onSelectFilter: (GamesSubFilter) -> Unit,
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
                .frostedChrome(shape = PrismShapes.Card, dense = true, elevation = 24.dp, borderColor = PrismColors.GlassBorderStrong)
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "PrismHub · Opções",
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

            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    text = "FILTRO DE JOGOS",
                    color = PrismColors.MutedZinc,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 10.sp
                )
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    GamesSubFilter.entries.forEach { f ->
                        val active = gamesFilter == f
                        Box(
                            modifier = Modifier
                                .clip(PrismShapes.Control)
                                .background(if (active) PrismColors.PureWhite else Color(0x1EFFFFFF))
                                .border(0.5.dp, if (active) PrismColors.PureWhite else PrismColors.GlassBorder, PrismShapes.Control)
                                .clickable { onSelectFilter(f) }
                                .padding(horizontal = 10.dp, vertical = 6.dp)
                        ) {
                            Text(
                                text = f.label,
                                color = if (active) PrismColors.PureBlack else PrismColors.OffWhite,
                                fontFamily = PrismFonts.Inter,
                                fontSize = 11.sp,
                                fontWeight = if (active) FontWeight.Bold else FontWeight.Medium
                            )
                        }
                    }
                }
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Vitrine Demo (se biblioteca vazia)", color = PrismColors.PureWhite, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    Text("Exemplos de Recomp, Switch 1/2, PC, PS3, PS4", color = PrismColors.MutedZinc, fontSize = 11.sp)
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

            SettingsActionRow(icon = MIcons.Rounded.Refresh, title = "Reescanear apps & buscar capas online", onClick = onRescan)
            SettingsActionRow(icon = MIcons.Rounded.Visibility, title = "Restaurar itens ocultos", onClick = onRestoreHidden)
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
            .clip(PrismShapes.Control)
            .background(Color(0x1EFFFFFF))
            .border(0.5.dp, PrismColors.GlassBorder, PrismShapes.Control)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Icon(icon, null, tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
        Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
    }
}

@Composable
private fun GamesFilterRow(
    current: GamesSubFilter,
    counts: Map<GamesSubFilter, Int>,
    horizontalPadding: androidx.compose.ui.unit.Dp,
    onSelect: (GamesSubFilter) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(start = horizontalPadding, end = horizontalPadding, bottom = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        GamesSubFilter.entries.forEach { f ->
            val active = f == current
            Row(
                modifier = Modifier
                    .clip(PrismShapes.Pill)
                    .background(if (active) PrismColors.PureWhite else Color.Transparent)
                    .border(1.dp, if (active) PrismColors.PureWhite else PrismColors.GlassBorder, PrismShapes.Pill)
                    .clickable { onSelect(f) }
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Text(
                    text = f.label,
                    color = if (active) PrismColors.PureBlack else PrismColors.SubtleLight,
                    fontFamily = PrismFonts.Inter,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    fontSize = 12.sp
                )
                Text(
                    text = (counts[f] ?: 0).toString(),
                    color = if (active) Color(0x99000000) else PrismColors.MutedZinc,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 10.sp
                )
            }
        }
    }
}
