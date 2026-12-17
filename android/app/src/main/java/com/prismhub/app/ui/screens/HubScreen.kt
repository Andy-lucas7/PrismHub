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
import androidx.compose.runtime.rememberUpdatedState
import androidx.activity.compose.BackHandler
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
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
import com.prismhub.app.ui.GamesSubFilter
import com.prismhub.app.ui.HubViewModel
import com.prismhub.app.ui.components.ArtworkHooks
import com.prismhub.app.ui.components.ControllerLegendBar
import com.prismhub.app.ui.components.LocalArtworkHooks
import com.prismhub.app.ui.components.LaunchPortalController
import com.prismhub.app.ui.components.LaunchPortalOverlay
import com.prismhub.app.ui.components.PrismHeroIntro
import com.prismhub.app.ui.components.PrismTopChrome
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.frostedChrome
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Scaffold
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalInputModeManager
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.theme.LocalPrismBackdrop
import com.prismhub.app.ui.theme.PrismGlass
import com.prismhub.app.ui.theme.prismBackdropSource
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismFocusZone
import com.prismhub.app.ui.theme.prismGlass
import com.prismhub.app.ui.theme.rememberPrismBackdrop
import kotlinx.coroutines.delay

@OptIn(ExperimentalComposeUiApi::class)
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
    val toast by viewModel.toast.collectAsStateWithLifecycle()
    val artworkFetching by viewModel.artworkFetching.collectAsStateWithLifecycle()

    val connectedController by controllerNavigator.connectedControllerName.collectAsStateWithLifecycle()
    val controllerActive by controllerNavigator.lastInputWasController.collectAsStateWithLifecycle()

    var searchVisible by remember { mutableStateOf(false) }
    var modalTarget by remember { mutableStateOf<HubEntry?>(null) }
    var showAddModal by remember { mutableStateOf(false) }
    var addConsolePreset by remember { mutableStateOf<ConsolePlatform?>(null) }
    var showSettings by remember { mutableStateOf(false) }

    // Read only when a launch starts (never during composition), so a plain map avoids per-frame snapshot writes.
    val cardBounds = remember { HashMap<String, Rect>() }

    // Compose-focus zones (top bar + PS5 action row) navigated natively by D-pad / joystick.
    val focusManager = LocalFocusManager.current
    val inputModeManager = LocalInputModeManager.current
    val chromeFocusRequester = remember { FocusRequester() }
    val ps5ActionsFocusRequester = remember { FocusRequester() }
    var chromeFocused by remember { mutableStateOf(false) }
    var actionsFocused by remember { mutableStateOf(false) }
    val focusZoneActive = chromeFocused || actionsFocused
    val hubBackdrop = rememberPrismBackdrop()

    fun syncFocusRouting() {
        controllerNavigator.focusRoutingEnabled = chromeFocused || actionsFocused
    }

    fun exitFocusZones() {
        focusManager.clearFocus(force = true)
        chromeFocused = false
        actionsFocused = false
        syncFocusRouting()
    }

    fun enterFocusZone(requester: FocusRequester) {
        inputModeManager.requestInputMode(InputMode.Keyboard)
        runCatching { requester.requestFocus() }
    }

    /** Inside a zone, a vertical move that leaves it hands control back to the card selection model. */
    fun zoneVerticalExit(dir: FocusDirection, stillInZone: () -> Boolean): Boolean {
        if (dir != FocusDirection.Up && dir != FocusDirection.Down) return false
        val moved = focusManager.moveFocus(dir)
        if (!moved || !stillInZone()) exitFocusZones()
        return true
    }
    val portalController = remember(scope) { LaunchPortalController(scope) }

    LaunchedEffect(toast) {
        if (toast != null) {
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
        // The portal animation is only for something that will actually open; installers/errors go straight through.
        if (!viewModel.canLaunchDirectly(entry)) {
            viewModel.launchEntry(entry)
            return
        }
        val snap = artworks[entry.id]?.heroBitmap
        portalController.launch(
            snap = snap,
            rect = cardBounds[entry.id],
            cornerDp = 6f,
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

    fun handleBack(): Boolean {
        when {
            controllerNavigator.focusRoutingEnabled -> exitFocusZones()
            section == HubSection.CONSOLES && selectedConsole != null -> viewModel.selectConsole(null)
            searchVisible -> {
                searchVisible = false
                viewModel.setSearchQuery("")
            }
            else -> return false
        }
        return true
    }

    // System back (gesture / nav bar) mirrors the B button instead of leaving the app from a sub-state.
    BackHandler(enabled = focusZoneActive || searchVisible || (section == HubSection.CONSOLES && selectedConsole != null)) {
        handleBack()
    }
    BackHandler(enabled = showIntro) { showIntro = false }

    // Unified Controller Action Handler. One collector for the whole screen lifetime: restarting it on every
    // selection change dropped inputs emitted while no collector was subscribed (fast stick scrolling).
    val onControllerAction: (ControllerAction) -> Unit = handler@{ action ->
            if (showIntro) {
                if (action == ControllerAction.PRIMARY_LAUNCH || action == ControllerAction.OPEN_SETTINGS) {
                    introEnterSignal++
                }
                return@handler
            }

            if (showAddModal || showSettings) {
                if (action == ControllerAction.BACK_OR_DISMISS) {
                    showAddModal = false
                    showSettings = false
                }
                return@handler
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
                ControllerAction.BACK_OR_DISMISS -> handleBack()
                ControllerAction.EDIT_STEAM_ARTWORK -> {
                    if (section == HubSection.CONSOLES && selectedConsole == null) return@handler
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
                    val gridCols = hubGridColumns(isLandscape)
                    val isGridLike = (section == HubSection.CONSOLES && selectedConsole == null) ||
                        layoutMode == HubLayoutMode.GRID
                    if (action == ControllerAction.MOVE_UP && (!isGridLike || selectedIndex < gridCols)) {
                        enterFocusZone(chromeFocusRequester)
                        return@handler
                    }
                    if (action == ControllerAction.MOVE_DOWN && section != HubSection.CONSOLES &&
                        layoutMode == HubLayoutMode.PS5 && activeListForNavigation.isNotEmpty()
                    ) {
                        enterFocusZone(ps5ActionsFocusRequester)
                        return@handler
                    }
                    if (section == HubSection.CONSOLES && selectedConsole == null) {
                        val next = ControllerNavigationMath.stepGridIndex(
                            current = selectedIndex,
                            action = action,
                            count = ConsolePlatform.entries.size,
                            columns = gridCols
                        )
                        viewModel.setSelectedIndex(next)
                    } else {
                        val count = activeListForNavigation.size
                        val next = if (layoutMode == HubLayoutMode.GRID) {
                            ControllerNavigationMath.stepGridIndex(selectedIndex, action, count, gridCols)
                        } else {
                            ControllerNavigationMath.stepLinearIndex(selectedIndex, action, count)
                        }
                        viewModel.setSelectedIndex(next)
                    }
                }
            }
    }
    val latestControllerAction by rememberUpdatedState(onControllerAction)
    LaunchedEffect(controllerNavigator) {
        controllerNavigator.actions.collect { latestControllerAction(it) }
    }

    val artworkHooks = remember(artworkFetching) { ArtworkHooks(viewModel::ensureArtwork, artworkFetching) }
    CompositionLocalProvider(LocalArtworkHooks provides artworkHooks) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(PrismColors.MatteCarbon)
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        awaitPointerEvent(PointerEventPass.Initial)
                        // Touch after controller navigation drops the controller focus ring (keeps touch-focused text fields).
                        if (controllerNavigator.lastInputWasController.value && controllerNavigator.focusRoutingEnabled) {
                            exitFocusZones()
                        }
                        controllerNavigator.notifyTouchInteraction()
                    }
                }
            }
    ) {
        val focusedItem = activeListForNavigation.getOrNull(
            selectedIndex.coerceIn(0, (activeListForNavigation.size - 1).coerceAtLeast(0))
        )
        val cardsControllerHighlight = controllerActive && !focusZoneActive

        Scaffold(
            containerColor = Color.Transparent,
            contentWindowInsets = WindowInsets(0, 0, 0, 0),
            topBar = {
                CompositionLocalProvider(LocalPrismBackdrop provides hubBackdrop) {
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
                        onOpenSettings = { showSettings = true },
                        activeTabFocusRequester = chromeFocusRequester,
                        modifier = Modifier
                            .statusBarsPadding()
                            .prismFocusZone(
                                onZoneFocusChanged = {
                                    chromeFocused = it
                                    syncFocusRouting()
                                },
                                onExit = { dir ->
                                    if (dir == FocusDirection.Down) zoneVerticalExit(dir) { chromeFocused } else false
                                }
                            )
                    )
                }
            },
            floatingActionButton = {
                // Minimal gamepad prompt ONLY when physical controller input is active (zero clutter in touch mode)
                if (controllerActive) {
                    val canEditFocused = (section != HubSection.CONSOLES || selectedConsole != null) && focusedItem != null
                    val primaryLabel = when {
                        section == HubSection.CONSOLES && selectedConsole == null -> "Abrir Console"
                        focusedItem != null && !focusedItem.isInstalled && !focusedItem.apkPathOrUri.isNullOrBlank() -> "Instalar"
                        else -> "Jogar"
                    }
                    CompositionLocalProvider(LocalPrismBackdrop provides hubBackdrop) {
                        ControllerLegendBar(
                            primaryLabel = primaryLabel,
                            canEditSteam = canEditFocused,
                            showBackHint = focusZoneActive || (section == HubSection.CONSOLES && selectedConsole != null),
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
                            onBack = { handleBack() },
                            modifier = Modifier.navigationBarsPadding()
                        )
                    }
                }
            }
        ) { innerPadding ->
            // Backdrop source: everything the glass chrome floats over (ambient wash + hub content).
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .prismBackdropSource(hubBackdrop)
            ) {
                // Subtle pre-blurred ambient wash behind dark matte surface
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

                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(innerPadding)
                        .navigationBarsPadding()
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
                                controllerActive = cardsControllerHighlight,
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
                                    onToggleFavorite = { viewModel.toggleFavorite(it) },
                                    actionsFocusRequester = ps5ActionsFocusRequester,
                                    actionsZoneModifier = Modifier.prismFocusZone(
                                        onZoneFocusChanged = {
                                            actionsFocused = it
                                            syncFocusRouting()
                                        },
                                        onExit = { dir -> zoneVerticalExit(dir) { actionsFocused } }
                                    )
                                )
                                HubLayoutMode.GRID -> GridViewport(
                                    items = visibleItems,
                                    selectedIndex = selectedIndex,
                                    isLandscape = isLandscape,
                                    controllerActive = cardsControllerHighlight,
                                    artworks = artworks,
                                    cardBounds = cardBounds,
                                    onSelectIndex = { viewModel.setSelectedIndex(it) },
                                    onLaunch = ::triggerLaunch,
                                    onEditArtwork = ::openEditModal
                                )
                            }
                        }
                    }
                }
            }
        }

        // Toast Pill
        AnimatedVisibility(
            visible = toast != null,
            enter = fadeIn(PrismMotion.fastTween()),
            exit = fadeOut(PrismMotion.fastTween()),
            modifier = Modifier
                .align(Alignment.TopCenter)
                .statusBarsPadding()
                .padding(top = 56.dp)
        ) {
            Box(
                modifier = Modifier
                    .shadow(14.dp, RoundedCornerShape(10.dp), ambientColor = Color.Black, spotColor = Color.Black)
                    .prismGlass(RoundedCornerShape(10.dp), tint = Color(0x33FFFFFF))
                    .padding(horizontal = 16.dp, vertical = 8.dp)
            ) {
                Text(
                    text = toast?.message.orEmpty(),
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
                controllerActive = controllerActive,
                onDismiss = { showAddModal = false },
                onSave = { saved ->
                    viewModel.saveEntry(saved)
                    showAddModal = false
                },
                onDelete = { toDelete ->
                    viewModel.removeEntry(toDelete)
                    showAddModal = false
                },
                onDiscardFiles = { viewModel.discardArtworkFiles(it) }
            )
        }

        // Settings & Filters Dialog
        if (showSettings) {
            PrismSettingsDialog(
                controllerActive = controllerActive,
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
                    .prismButton(onClick = onAddClick, shape = RoundedCornerShape(10.dp), selected = true)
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

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PrismSettingsDialog(
    controllerActive: Boolean,
    gamesFilter: GamesSubFilter,
    onSelectFilter: (GamesSubFilter) -> Unit,
    showDemo: Boolean,
    onToggleDemo: (Boolean) -> Unit,
    onRescan: () -> Unit,
    onRestoreHidden: () -> Unit,
    onReplayIntro: () -> Unit,
    onDismiss: () -> Unit
) {
    val firstFocus = remember { FocusRequester() }
    PrismDialog(
        onDismiss = onDismiss,
        controllerActive = controllerActive,
        initialFocus = firstFocus
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 640.dp)
                .fillMaxWidth(0.72f)
                .heightIn(max = 520.dp)
                .frostedChrome(shape = RoundedCornerShape(22.dp), elevation = 24.dp, borderColor = Color.Transparent)
                .padding(horizontal = 22.dp, vertical = 18.dp),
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
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .prismButton(onClick = onDismiss, shape = CircleShape),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(MIcons.Rounded.Close, contentDescription = "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
                }
            }

            // Two balanced columns sized for landscape: filters/toggles left, actions right
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f, fill = false),
                horizontalArrangement = Arrangement.spacedBy(18.dp)
            ) {
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    SettingsSectionLabel("FILTRO DE JOGOS")
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        GamesSubFilter.entries.forEachIndexed { idx, f ->
                            val active = gamesFilter == f
                            Box(
                                modifier = Modifier
                                    .prismButton(
                                        onClick = { onSelectFilter(f) },
                                        shape = CircleShape,
                                        selected = active,
                                        focusRequester = if (idx == 0) firstFocus else null
                                    )
                                    .padding(horizontal = 14.dp, vertical = 8.dp)
                            ) {
                                Text(
                                    text = f.label,
                                    color = PrismGlass.contentColor(active),
                                    fontFamily = PrismFonts.Inter,
                                    fontSize = 12.sp,
                                    fontWeight = if (active) FontWeight.Bold else FontWeight.Medium
                                )
                            }
                        }
                    }

                    SettingsSectionLabel("BIBLIOTECA")
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .prismButton(onClick = { onToggleDemo(!showDemo) }, shape = RoundedCornerShape(12.dp))
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text("Vitrine Demo (se biblioteca vazia)", color = PrismColors.PureWhite, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                            Text("Exemplos de Recomp, Switch 1/2, PC, PS3, PS4", color = PrismColors.SubtleLight, fontSize = 11.sp)
                        }
                        // Visual state only: the whole row is the (focusable) toggle target
                        Switch(
                            checked = showDemo,
                            onCheckedChange = null,
                            colors = SwitchDefaults.colors(
                                checkedThumbColor = PrismColors.PureBlack,
                                checkedTrackColor = PrismColors.PureWhite,
                                uncheckedThumbColor = PrismColors.SubtleLight,
                                uncheckedTrackColor = Color(0x33FFFFFF),
                                uncheckedBorderColor = Color.Transparent,
                                checkedBorderColor = Color.Transparent
                            )
                        )
                    }
                }

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    SettingsSectionLabel("AÇÕES")
                    SettingsActionRow(icon = MIcons.Rounded.Refresh, title = "Reescanear apps & buscar capas online", onClick = onRescan)
                    SettingsActionRow(icon = MIcons.Rounded.Visibility, title = "Restaurar itens ocultos", onClick = onRestoreHidden)
                    SettingsActionRow(icon = MIcons.Rounded.AutoAwesome, title = "Rever abertura holográfica", onClick = onReplayIntro)
                }
            }
        }
    }
}

@Composable
private fun SettingsSectionLabel(text: String) {
    Text(
        text = text,
        color = PrismColors.MutedZinc,
        fontFamily = PrismFonts.JetBrainsMono,
        fontSize = 10.sp
    )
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
            .prismButton(onClick = onClick, shape = RoundedCornerShape(12.dp))
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Icon(icon, null, tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
        Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
    }
}
