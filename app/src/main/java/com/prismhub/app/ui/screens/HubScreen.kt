package com.prismhub.app.ui.screens

import com.prismhub.app.stream.transferBackdrop
import com.prismhub.app.stream.libraryBackdrop
import androidx.compose.material.icons.rounded.SystemUpdate
import androidx.compose.material.icons.rounded.VolumeUp
import androidx.compose.material.icons.rounded.VolumeOff
import com.prismhub.app.audio.SoundTheme
import com.prismhub.app.audio.Sfx
import com.prismhub.app.audio.PrismSounds
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.CheckCircle
import android.app.Activity
import android.content.res.Configuration
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import com.prismhub.app.ui.theme.PrismGlass
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.prismhub.app.data.PrismArtworkCache
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.input.ControllerNavigationMath
import com.prismhub.app.input.ControllerNavigator
import com.prismhub.app.input.InputMode
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.GamesSubFilter
import com.prismhub.app.ui.HubViewModel
import com.prismhub.app.ui.components.DialogPresence
import com.prismhub.app.ui.components.AmbientArtBackdrop
import com.prismhub.app.ui.components.ArtworkHooks
import com.prismhub.app.ui.components.LocalArtworkHooks
import com.prismhub.app.ui.components.HubNavDock
import com.prismhub.app.ui.components.HubNavRail
import com.prismhub.app.ui.components.HubToolActions
import com.prismhub.app.ui.components.HubTopBar
import com.prismhub.app.ui.components.KeyHint
import com.prismhub.app.ui.components.LaunchPortalController
import com.prismhub.app.ui.components.LaunchPortalOverlay
import com.prismhub.app.ui.components.LocalInputMode
import com.prismhub.app.ui.components.PrimaryPillButton
import com.prismhub.app.ui.components.PrismHeroIntro
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.frostedChrome
import com.prismhub.app.ui.theme.LocalPrismBackdrop
import com.prismhub.app.ui.theme.prismBackdropSource
import com.prismhub.app.ui.theme.LocalPrismPopupBlur
import com.prismhub.app.ui.theme.rememberPrismPopupBlur
import com.prismhub.app.ui.theme.prismPopupBackdropSource
import com.prismhub.app.ui.theme.prismPopupPanel
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismFocusZone
import com.prismhub.app.ui.theme.rememberPrismBackdrop
import com.prismhub.app.ui.components.PrismDialog
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusTarget
import androidx.compose.ui.platform.LocalInputModeManager
import kotlinx.coroutines.delay
import com.prismhub.app.stream.PairCodeDialog
import com.prismhub.app.stream.PcLibraryDialog
import com.prismhub.app.stream.StreamCards
import com.prismhub.app.stream.HubTransfer
import com.prismhub.app.stream.transferRipple
import com.prismhub.app.stream.StreamSettingsEntry
import com.prismhub.app.update.AppUpdate
import com.prismhub.app.update.UpdateState
import com.prismhub.app.stream.openStreamFromPad

@Composable
fun PrismHubAppRoot(
    viewModel: HubViewModel,
    controllerNavigator: ControllerNavigator
) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val focusManager = LocalFocusManager.current
    val reducedMotion = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }

    // The intro plays every time PrismHub opens from scratch (a new activity without saved
    // state); coming back from the background keeps the hub as it was.
    var showIntro by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(true) }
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
    val artworks = viewModel.artworks
    val toastMessage by viewModel.toastMessage.collectAsStateWithLifecycle()
    // Read by each card for its own id, never here: a download starting or ending redraws one card
    val artworkFetching = viewModel.artworkFetching.collectAsStateWithLifecycle()
    val artworkFailed = viewModel.artworkFailed.collectAsStateWithLifecycle()
    val steamGridDbKey by viewModel.steamGridDbKey.collectAsStateWithLifecycle()
    val soundTheme by viewModel.soundTheme.collectAsStateWithLifecycle()

    val connectedController by controllerNavigator.connectedControllerName.collectAsStateWithLifecycle()
    val inputMode by controllerNavigator.inputMode.collectAsStateWithLifecycle()
    // Focus rings and key hints show whenever the hub is driven by keys (gamepad or keyboard)
    val keyNav = inputMode != InputMode.TOUCH

    var searchVisible by remember { mutableStateOf(false) }
    var showAllConsoles by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
    var modalTarget by remember { mutableStateOf<HubEntry?>(null) }
    var showAddModal by remember { mutableStateOf(false) }
    var modalOpening by remember { mutableIntStateOf(0) }
    var addConsolePreset by remember { mutableStateOf<ConsolePlatform?>(null) }
    var showSettings by remember { mutableStateOf(false) }
    var optionsOpen by remember { mutableStateOf(false) }

    // Controller focus zones: the nav rail and the top bar buttons are reached with the D-pad / stick
    val railFocus = remember { FocusRequester() }
    val topBarFocus = remember { FocusRequester() }
    var railFocused by remember { mutableStateOf(false) }
    var topBarFocused by remember { mutableStateOf(false) }
    val inputModeManager = LocalInputModeManager.current
    fun updateRouting() { controllerNavigator.focusRoutingEnabled = railFocused || topBarFocused }
    fun enterChrome(target: FocusRequester) {
        inputModeManager.requestInputMode(androidx.compose.ui.input.InputMode.Keyboard)
        runCatching { target.requestFocus() }
    }
    // The cards area is a focus target of its own. Leaving the chrome moves focus there instead of
    // clearing it: a cleared focus outside touch mode makes Android re-focus the first focusable
    // (the cat logo in the rail), which trapped the controller between the logo and the rail.
    val cardsFocus = remember { FocusRequester() }
    fun focusCards() {
        if (runCatching { cardsFocus.requestFocus() }.getOrDefault(false) != true) focusManager.clearFocus()
    }
    fun railExit(dir: FocusDirection): Boolean {
        if (controllerNavigator.textInputFocused) return false
        when (dir) {
            FocusDirection.Right -> focusCards()
            FocusDirection.Up -> if (!focusManager.moveFocus(dir)) enterChrome(topBarFocus)
            else -> focusManager.moveFocus(dir)
        }
        return true
    }
    fun topBarExit(dir: FocusDirection): Boolean {
        if (controllerNavigator.textInputFocused) return false
        when (dir) {
            FocusDirection.Down -> focusCards()
            FocusDirection.Left -> if (!focusManager.moveFocus(dir)) enterChrome(railFocus)
            else -> focusManager.moveFocus(dir)
        }
        return true
    }
    val backdrop = rememberPrismBackdrop()

    // Written by every card on every scroll frame and only read at a launch: a plain map, not observable state
    val cardBounds = remember { HashMap<String, Rect>() }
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

    // Landscape behaves like a console dashboard: the status bar hides (swipe to peek) and the
    // hub's own clock takes over; portrait keeps the system bars.
    val view = LocalView.current
    LaunchedEffect(isLandscape) {
        val window = (ctx as? Activity)?.window ?: return@LaunchedEffect
        val insets = WindowCompat.getInsetsController(window, view)
        insets.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (isLandscape) insets.hide(WindowInsetsCompat.Type.statusBars()) else insets.show(WindowInsetsCompat.Type.statusBars())
    }

    val activeListForNavigation: List<HubEntry> = remember(section, selectedConsole, entries, visibleItems) {
        if (section == HubSection.CONSOLES && selectedConsole != null) {
            entries.filter { !it.isHidden && it.section != HubSection.EMULATORS && it.consolePlatform == selectedConsole }
        } else {
            visibleItems
        }
    }
    val consoleOverview = section == HubSection.CONSOLES && selectedConsole == null
    val fullBleedStage = layoutMode == HubLayoutMode.PS5 && section != HubSection.CONSOLES
    val focusedItem = activeListForNavigation.getOrNull(
        selectedIndex.coerceIn(0, (activeListForNavigation.size - 1).coerceAtLeast(0))
    )

    fun triggerLaunch(entry: HubEntry) {
        PrismSounds.play(Sfx.SELECT)
        // The portal animation is only for something that will actually open; installers/errors go straight through.
        if (!viewModel.canLaunchDirectly(entry)) {
            viewModel.launchEntry(entry)
            return
        }
        portalController.launch(
            snap = artworks[entry.id]?.heroBitmap,
            rect = cardBounds[entry.id],
            cornerDp = 16f,
            reducedMotion = reducedMotion,
            onDispatchLaunch = { viewModel.launchEntry(entry) }
        )
    }

    fun openAddModal(consolePreset: ConsolePlatform? = null) {
        modalTarget = null
        addConsolePreset = consolePreset
        modalOpening++
        showAddModal = true
    }

    fun openEditModal(entry: HubEntry) {
        modalTarget = entry
        addConsolePreset = entry.consolePlatform
        modalOpening++
        showAddModal = true
    }

    fun closeSearch() {
        searchVisible = false
        controllerNavigator.textInputFocused = false
        focusCards()
        viewModel.setSearchQuery("")
    }

    fun cycleLayout(forward: Boolean = true) {
        viewModel.setLayoutMode(ControllerNavigationMath.cycleEnum(layoutMode, HubLayoutMode.entries, forward = forward))
    }

    // Keep the selection valid when the list shrinks (item removed/hidden, filter, rescan)
    val consoleItems = remember(entries, showAllConsoles) { consoleOverviewItems(entries, showAllConsoles) }
    val navCount = if (consoleOverview) consoleItems.size else activeListForNavigation.size
    LaunchedEffect(navCount) {
        if (navCount > 0 && selectedIndex > navCount - 1) viewModel.setSelectedIndex(navCount - 1)
    }

    // Android Back: close search / console drill-down before leaving the app
    BackHandler(enabled = !showIntro && (searchVisible || (section == HubSection.CONSOLES && selectedConsole != null))) {
        if (searchVisible) closeSearch() else viewModel.selectConsole(null)
    }

    // One collector for gamepad + keyboard. State is read through rememberUpdatedState so
    // no event is dropped while the UI recomposes.
    val handleAction by rememberUpdatedState<(ControllerAction) -> Unit> { action ->
        run {
            if (showIntro) {
                // Any button skips the intro (the stick and d-pad stay free for the cat)
                if (action !in INTRO_FREE_ACTIONS) introEnterSignal++
                return@run
            }
            if (showAddModal || showSettings) {
                if (action == ControllerAction.BACK_OR_DISMISS) {
                    PrismSounds.play(Sfx.BACK)
                    showAddModal = false
                    showSettings = false
                }
                return@run
            }
            when (action) {
                ControllerAction.PREV_SECTION ->
                    viewModel.selectSection(ControllerNavigationMath.cycleEnum(section, HubSection.entries, forward = false))
                ControllerAction.NEXT_SECTION ->
                    viewModel.selectSection(ControllerNavigationMath.cycleEnum(section, HubSection.entries, forward = true))
                ControllerAction.CYCLE_LAYOUT -> cycleLayout()
                ControllerAction.CYCLE_LAYOUT_BACK -> cycleLayout(forward = false)
                ControllerAction.ADD_GAME_APK -> openAddModal(selectedConsole)
                ControllerAction.OPEN_SETTINGS -> showSettings = true
                ControllerAction.OPEN_SEARCH -> searchVisible = true
                ControllerAction.OPEN_STREAM -> openStreamFromPad(ctx)
                ControllerAction.FLIP_BOX -> if (!consoleOverview && layoutMode == HubLayoutMode.SHELF) focusedItem?.let {
                    ShelfFlip.flippedId = if (ShelfFlip.flippedId == it.id) null else it.id
                    PrismSounds.play(Sfx.MOVE)
                }
                ControllerAction.BACK_OR_DISMISS -> when {
                    ShelfFlip.flippedId != null -> { PrismSounds.play(Sfx.BACK); ShelfFlip.flippedId = null }
                    searchVisible -> { PrismSounds.play(Sfx.BACK); closeSearch() }
                    railFocused || topBarFocused -> focusCards()
                    section == HubSection.CONSOLES && selectedConsole != null -> viewModel.selectConsole(null)
                }
                ControllerAction.TOGGLE_FAVORITE -> if (!consoleOverview) focusedItem?.let { viewModel.toggleFavorite(it) }
                ControllerAction.EDIT_STEAM_ARTWORK -> if (!consoleOverview) focusedItem?.let { openEditModal(it) }
                ControllerAction.PRIMARY_LAUNCH -> if (consoleOverview) {
                    if (selectedIndex in consoleItems.indices) {
                        val item = consoleItems[selectedIndex]
                        if (item == null) showAllConsoles = !showAllConsoles else viewModel.selectConsole(item)
                    }
                } else {
                    focusedItem?.let { triggerLaunch(it) }
                }
                ControllerAction.MOVE_LEFT, ControllerAction.MOVE_RIGHT,
                ControllerAction.MOVE_UP, ControllerAction.MOVE_DOWN -> {
                    val cols = if (isLandscape) 4 else 2
                    val gridLike = consoleOverview || layoutMode == HubLayoutMode.GRID
                    // Leaving the cards: up from the first row → top bar, left from the first column → rail
                    if (action == ControllerAction.MOVE_UP && (!gridLike || selectedIndex < cols)) {
                        enterChrome(topBarFocus); return@run
                    }
                    if (action == ControllerAction.MOVE_LEFT && isLandscape &&
                        (if (gridLike) selectedIndex % cols == 0 else selectedIndex == 0)
                    ) {
                        enterChrome(railFocus); return@run
                    }
                    val next = when {
                        consoleOverview ->
                            ControllerNavigationMath.stepGridIndex(selectedIndex, action, consoleItems.size, cols)
                        layoutMode == HubLayoutMode.GRID ->
                            ControllerNavigationMath.stepGridIndex(selectedIndex, action, activeListForNavigation.size, cols)
                        else -> ControllerNavigationMath.stepLinearIndex(selectedIndex, action, activeListForNavigation.size)
                    }
                    viewModel.setSelectedIndex(next)
                }
            }
            Unit
        }
    }
    // Interface sounds follow the state, so touch, drag, gamepad and keyboard all sound alike
    run {
        var primed by remember { mutableStateOf(false) }
        LaunchedEffect(selectedIndex) { if (primed) PrismSounds.play(Sfx.MOVE) }
        LaunchedEffect(section, selectedConsole) { if (primed) PrismSounds.play(Sfx.SECTION) }
        LaunchedEffect(layoutMode) { if (primed) PrismSounds.play(Sfx.LAYOUT) }
        LaunchedEffect(showAddModal, showSettings) {
            if (primed && (showAddModal || showSettings)) PrismSounds.play(Sfx.OPEN)
            primed = true
        }
    }
    LaunchedEffect(controllerNavigator) {
        controllerNavigator.actions.collect { handleAction(it) }
    }

    val filterCounts = remember(entries) {
        val games = entries.filter { !it.isHidden && (it.section == HubSection.GAMES || it.section == HubSection.CONSOLES) }
        mapOf(
            GamesSubFilter.ALL to games.size,
            GamesSubFilter.STORE to games.count { it.sourceOrigin == SourceOrigin.OFFICIAL_STORE },
            GamesSubFilter.RECOMP_PORTS to games.count { it.sourceOrigin == SourceOrigin.RECOMP_PORT_APK },
            GamesSubFilter.FAVORITES to games.count { it.isFavorite }
        )
    }
    val tools = HubToolActions(
        layoutMode = layoutMode,
        searchActive = searchVisible,
        onSearch = { if (searchVisible) closeSearch() else searchVisible = true },
        onAdd = { openAddModal(selectedConsole) },
        onCycleLayout = ::cycleLayout,
        onMenu = { showSettings = true },
        menuOpen = optionsOpen,
        onMenuOpenChange = { optionsOpen = it },
        gamesFilter = if (section == HubSection.GAMES) gamesFilter else null,
        filterCounts = filterCounts,
        onFilter = { viewModel.setGamesFilter(it) },
        onSelectLayout = { viewModel.setLayoutMode(it) }
    )
    val drilledConsole = selectedConsole
    val sectionTitle = if (section == HubSection.CONSOLES && drilledConsole != null) drilledConsole.displayName else section.label
    val sectionSubtitle = if (consoleOverview) {
        "${consoleItems.count { it != null }} consoles"
    } else {
        val n = activeListForNavigation.size
        val noun = if (section == HubSection.GAMES || section == HubSection.CONSOLES) {
            if (n == 1) "jogo" else "jogos"
        } else {
            if (n == 1) "item" else "itens"
        }
        "$n $noun"
    }

    val popupBlur = rememberPrismPopupBlur()
    val artworkHooks = remember(artworkFetching, artworkFailed) {
        ArtworkHooks(viewModel::ensureArtwork, PrismArtworkCache::onScreen, viewModel::preloadArtwork, artworkFetching, artworkFailed, viewModel::retryArtwork)
    }
    CompositionLocalProvider(
        LocalInputMode provides inputMode,
        LocalPrismPopupBlur provides popupBlur,
        LocalArtworkHooks provides artworkHooks
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .prismPopupBackdropSource(popupBlur)
                .transferRipple()
                .libraryBackdrop()
                .transferBackdrop()
                .background(PrismColors.MatteCarbon)
                .pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) {
                            // Only a real press switches to touch mode (layout changes during
                            // animations also send synthetic pointer events)
                            val ev = awaitPointerEvent(PointerEventPass.Initial)
                            if (ev.type == androidx.compose.ui.input.pointer.PointerEventType.Press) {
                                controllerNavigator.notifyTouchInteraction()
                                if (controllerNavigator.focusRoutingEnabled && !controllerNavigator.textInputFocused) focusCards()
                            }
                        }
                    }
                }
        ) {
            // Background: full-bleed key art in "Destaque", pre-blurred ambient elsewhere
            // The backdrop art is the source the frosted glass buttons blur
            // It only changes with the focused game: kept as one ready-made layer, so a still backdrop
            // costs a single copy per frame instead of its full-screen gradients and images again
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .prismBackdropSource(backdrop)
                    .graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }
            ) {
                if (fullBleedStage) {
                    FeaturedBackdrop(entry = focusedItem, artworks = artworks)
                } else {
                    AmbientArtBackdrop(entry = focusedItem, artworks = artworks)
                }
            }
            CompositionLocalProvider(LocalPrismBackdrop provides backdrop) {

            // Grade runs under the top bar (progressive blur behind the buttons)
            val gridUnderBar = layoutMode == HubLayoutMode.GRID && section != HubSection.CONSOLES && visibleItems.isNotEmpty()
            var gridTopInset by remember { mutableStateOf(0.dp) }
            val mainContent: @Composable () -> Unit = {
                AnimatedContent(
                    // The empty state is a content of its own, so it fades in and out like the others
                    targetState = Triple(section, layoutMode, section != HubSection.CONSOLES && visibleItems.isEmpty()),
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
                ) { (activeSection, activeLayout, empty) ->
                    when {
                        activeSection == HubSection.CONSOLES -> ConsolesScreenSection(
                            allEntries = entries,
                            selectedConsole = selectedConsole,
                            selectedIndex = selectedIndex,
                            layoutMode = activeLayout,
                            isLandscape = isLandscape,
                            controllerActive = keyNav,
                            artworks = artworks,
                            cardBounds = cardBounds,
                            onSelectConsole = { viewModel.selectConsole(it) },
                            onSelectIndex = { viewModel.setSelectedIndex(it) },
                            showAllConsoles = showAllConsoles,
                            onToggleShowAll = { showAllConsoles = !showAllConsoles },
                            onLaunch = ::triggerLaunch,
                            onEditArtwork = ::openEditModal,
                            onToggleFavorite = { viewModel.toggleFavorite(it) },
                            onAddConsoleGame = { plat -> openAddModal(plat) }
                        )
                        empty -> EmptyHubState(
                            section = activeSection,
                            searching = searchQuery.isNotBlank(),
                            onAddClick = { openAddModal(null) }
                        )
                        activeLayout == HubLayoutMode.CAROUSEL -> CarouselViewport(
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
                        activeLayout == HubLayoutMode.PS5 -> Ps5Viewport(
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
                        activeLayout == HubLayoutMode.SHELF -> ShelfViewport(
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
                        activeLayout == HubLayoutMode.ORBIT -> OrbitViewport(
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
                        else -> GridViewport(
                            items = visibleItems,
                            selectedIndex = selectedIndex,
                            isLandscape = isLandscape,
                            controllerActive = keyNav,
                            artworks = artworks,
                            cardBounds = cardBounds,
                            onSelectIndex = { viewModel.setSelectedIndex(it) },
                            onLaunch = ::triggerLaunch,
                            onEditArtwork = ::openEditModal,
                            topInset = if (activeLayout == HubLayoutMode.GRID && activeSection != HubSection.CONSOLES) gridTopInset else 0.dp
                        )
                    }
                }
            }

            if (isLandscape) {
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .systemBarsPadding()
                        .displayCutoutPadding()
                ) {
                    HubNavRail(
                        section = section,
                        onSelectSection = { viewModel.selectSection(it) },
                        tools = tools,
                        sectionFocusRequester = railFocus,
                        modifier = Modifier.prismFocusZone(
                            onZoneFocusChanged = { railFocused = it; updateRouting() },
                            onExit = { railExit(it) }
                        )
                    )
                    BarOverContent(
                        underBar = gridUnderBar,
                        modifier = Modifier.weight(1f).fillMaxSize(),
                        contentModifier = Modifier.focusRequester(cardsFocus).focusTarget(),
                        bar = {
                        HubTopBar(
                            isLandscape = true,
                            title = sectionTitle,
                            subtitle = sectionSubtitle,
                            connectedController = connectedController,
                            tools = tools,
                            searchVisible = searchVisible,
                            searchQuery = searchQuery,
                            onSearchChange = { viewModel.setSearchQuery(it) },
                            onCloseSearch = ::closeSearch,
                            onSearchFocusChanged = { controllerNavigator.textInputFocused = it },
                            firstButtonFocusRequester = topBarFocus,
                            beside = { if (!showIntro) StreamCards() },
                            modifier = Modifier
                                .padding(start = 8.dp, end = 20.dp, top = 8.dp, bottom = 4.dp)
                                .prismFocusZone(
                                    onZoneFocusChanged = { topBarFocused = it; updateRouting() },
                                    onExit = { topBarExit(it) }
                                )
                        )
                        }
                    ) { inset -> gridTopInset = inset; mainContent() }
                }
            } else {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .systemBarsPadding()
                ) {
                    BarOverContent(
                        underBar = gridUnderBar,
                        modifier = Modifier.weight(1f).fillMaxWidth(),
                        contentModifier = Modifier.focusRequester(cardsFocus).focusTarget(),
                        bar = {
                    HubTopBar(
                        isLandscape = false,
                        title = sectionTitle,
                        subtitle = sectionSubtitle,
                        connectedController = connectedController,
                        tools = tools,
                        searchVisible = searchVisible,
                        searchQuery = searchQuery,
                        onSearchChange = { viewModel.setSearchQuery(it) },
                        onCloseSearch = ::closeSearch,
                        onSearchFocusChanged = { controllerNavigator.textInputFocused = it },
                        firstButtonFocusRequester = topBarFocus,
                        beside = { if (!showIntro) StreamCards() },
                        modifier = Modifier
                            .padding(start = 20.dp, end = 12.dp, top = 6.dp, bottom = 4.dp)
                            .prismFocusZone(
                                onZoneFocusChanged = { topBarFocused = it; updateRouting() },
                                onExit = { topBarExit(it) }
                            )
                    )
                        }
                    ) { inset -> gridTopInset = inset; mainContent() }
                    HubNavDock(
                        section = section,
                        onSelectSection = { viewModel.selectSection(it) },
                        modifier = Modifier
                            .align(Alignment.CenterHorizontally)
                            .padding(top = 4.dp, bottom = 10.dp)
                    )
                }
            }

            }

            // Toast (the last text stays while the pill fades out)
            var toastText by remember { mutableStateOf("") }
            toastMessage?.let { toastText = it.text }
            AnimatedVisibility(
                visible = toastMessage != null,
                enter = fadeIn(PrismMotion.fastTween()),
                exit = fadeOut(PrismMotion.fastTween()),
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .navigationBarsPadding()
                    .padding(bottom = if (isLandscape) 24.dp else 84.dp)
            ) {
                Box(
                    modifier = Modifier
                        .frostedChrome(shape = PrismShapes.Pill, dense = true, elevation = 14.dp)
                        .padding(horizontal = 18.dp, vertical = 10.dp)
                ) {
                    Text(
                        text = toastText,
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Inter,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium
                    )
                }
            }

            DialogPresence(if (showAddModal) Unit else null, opening = modalOpening) {
                val installedEmulators = remember(entries) {
                    entries.filter { it.section == HubSection.EMULATORS && !it.isHidden }
                }
                val libraryPackages = remember(entries) {
                    entries.filter { !it.isHidden }.mapNotNull { it.packageName }.toSet()
                }
                AddEditGameModal(
                    initialEntry = modalTarget,
                    defaultSection = section,
                    defaultConsole = addConsolePreset,
                    installedEmulators = installedEmulators,
                    isLandscape = isLandscape,
                    controllerActive = keyNav,
                    onDismiss = { showAddModal = false },
                    onSave = { saved ->
                        viewModel.saveEntry(saved)
                        showAddModal = false
                    },
                    onDelete = { toDelete ->
                        viewModel.removeEntry(toDelete)
                        showAddModal = false
                    },
                    libraryPackages = libraryPackages,
                    onDiscardFiles = viewModel::discardArtworkFiles
                )
            }

            DialogPresence(if (showSettings) Unit else null) {
                PrismSettingsDialog(
                    controllerActive = keyNav,
                    showDemo = showDemo,
                    onToggleDemo = { viewModel.setShowDemo(it) },
                    soundTheme = soundTheme,
                    onSoundTheme = { viewModel.setSoundTheme(it) },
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
                    onDismiss = { showSettings = false },
                    steamGridDbKey = steamGridDbKey,
                    onSaveSteamGridDbKey = { key, done -> viewModel.saveSteamGridDbKey(key, done) }
                )
            }

            if (!showIntro) {
                PairCodeDialog(controllerActive = keyNav)
                PcLibraryDialog(controllerActive = keyNav)
            }

            LaunchPortalOverlay(controller = portalController, reducedMotion = reducedMotion)

            if (showIntro) {
                PrismHeroIntro(
                    controllerEnterSignal = introEnterSignal,
                    stick = controllerNavigator.stick,
                    onEnterComplete = { showIntro = false }
                )
            }
        }
        HubTransfer()
    }
}

private val INTRO_FREE_ACTIONS = setOf(
    ControllerAction.MOVE_LEFT, ControllerAction.MOVE_RIGHT,
    ControllerAction.MOVE_UP, ControllerAction.MOVE_DOWN
)

@Composable
private fun EmptyHubState(
    section: HubSection,
    searching: Boolean,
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
                text = if (searching) "Nada encontrado" else "Nenhum item em ${section.label}",
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Outfit,
                fontWeight = FontWeight.SemiBold,
                fontSize = 20.sp
            )
            Text(
                text = if (searching) "Tente outro nome ou limpe a busca." else "Vincule um app instalado ou um APK e personalize o card.",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.Inter,
                fontSize = 13.sp
            )
            if (!searching) {
                PrimaryPillButton(
                    label = "Adicionar jogo",
                    icon = MIcons.Rounded.Add,
                    onClick = onAddClick,
                    hint = ControllerAction.ADD_GAME_APK,
                    modifier = Modifier.padding(top = 6.dp)
                )
            }
        }
    }
}

@Composable
private fun PrismSettingsDialog(
    controllerActive: Boolean,
    showDemo: Boolean,
    onToggleDemo: (Boolean) -> Unit,
    soundTheme: SoundTheme,
    onSoundTheme: (SoundTheme) -> Unit,
    onRescan: () -> Unit,
    onRestoreHidden: () -> Unit,
    onReplayIntro: () -> Unit,
    onDismiss: () -> Unit,
    steamGridDbKey: String = "",
    onSaveSteamGridDbKey: (String, (Boolean) -> Unit) -> Unit = { _, _ -> }
) {
    val closeFocus = remember { FocusRequester() }
    PrismDialog(onDismiss = onDismiss, controllerActive = controllerActive, initialFocus = closeFocus) {
        Column(
            modifier = Modifier
                .padding(16.dp)
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .prismPopupPanel(RoundedCornerShape(30.dp))
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 22.dp, vertical = 20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column {
                    Text("Configurações", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 22.sp)
                    Text("Biblioteca, sons e controles do PrismHub", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp)
                }
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .prismButton(onClick = onDismiss, shape = PrismShapes.Pill, focusRequester = closeFocus),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(MIcons.Rounded.Close, contentDescription = "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
                }
            }

            StreamSettingsEntry(controllerActive)

            SteamGridDbKeyField(current = steamGridDbKey, onSave = onSaveSteamGridDbKey)

            SettingsGroup("BIBLIOTECA") {
                SettingsActionRow(icon = MIcons.Rounded.Refresh, title = "Reescanear apps e buscar capas", subtitle = "Procura jogos novos e baixa as capas que faltam", onClick = onRescan)
                SettingsActionRow(icon = MIcons.Rounded.Visibility, title = "Restaurar itens ocultos", subtitle = "Traz de volta o que você escondeu", onClick = onRestoreHidden)
                SettingsActionRow(icon = MIcons.Rounded.AutoAwesome, title = "Rever abertura holográfica", subtitle = "Toca a animação de entrada de novo", onClick = onReplayIntro)
                UpdateRow()
            }

            SettingsGroup("SOM E VITRINE") {
                SoundThemePicker(soundTheme, onSoundTheme)
                SettingsSwitchRow("Vitrine demo", "Exemplos quando a biblioteca está vazia", showDemo, onToggleDemo)
            }

            SettingsGroup("ATALHOS") {
                ControlsReference()
            }
        }
    }
}

/** Same states as the PC's "Atualização" row. */
@Composable
private fun UpdateRow() {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    val state by AppUpdate.state.collectAsState()
    val title = when (val s = state) {
        is UpdateState.Available -> "Atualizar para a versão ${s.release.version}"
        is UpdateState.Downloading -> "Baixando a versão ${s.release.version}: ${s.percent}%"
        is UpdateState.Failed -> "${s.why}. Tentar de novo"
        UpdateState.Checking -> "Procurando atualização…"
        UpdateState.Latest -> "Esta é a versão mais recente"
        UpdateState.Idle -> "Procurar atualização"
    }
    SettingsActionRow(icon = MIcons.Rounded.SystemUpdate, title = title) {
        val s = state
        if (s is UpdateState.Available || s is UpdateState.Failed && s.release != null) AppUpdate.install(ctx) else AppUpdate.check(ctx)
    }
}

/** Sound style: Moderno (default), Divertido, Retrô or off; picking one plays a sample. */
@Composable
private fun SoundThemePicker(current: SoundTheme, onPick: (SoundTheme) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Sons da interface", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
        Text(current.description, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            listOf(SoundTheme.MODERN, SoundTheme.NOTES, SoundTheme.FUN, SoundTheme.RETRO, SoundTheme.OFF).forEach { t ->
                val selected = t == current
                Row(
                    modifier = Modifier
                        .prismButton(onClick = { onPick(t) }, shape = CircleShape, selected = selected, invertOnFocus = true)
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Icon(
                        if (t == SoundTheme.OFF) MIcons.Rounded.VolumeOff else MIcons.Rounded.VolumeUp, null,
                        tint = if (selected) PrismColors.PureBlack else PrismColors.SubtleLight,
                        modifier = Modifier.size(14.dp)
                    )
                    Text(
                        t.label,
                        color = if (selected) PrismColors.PureBlack else PrismColors.PureWhite,
                        fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp
                    )
                }
            }
        }
    }
}

@Composable
internal fun SettingsSwitchRow(title: String, subtitle: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val pressed by source.collectIsPressedAsState()
    val on = focused || pressed
    // Focused option: solid white with black content (the switch keeps its own look)
    val fg by animateColorAsState(if (on) PrismColors.PureBlack else PrismColors.PureWhite, PrismGlass.invertTween(), label = "SwitchRowFg")
    val sub by animateColorAsState(if (on) Color(0xFF55555C) else PrismColors.MutedZinc, PrismGlass.invertTween(), label = "SwitchRowSub")
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .prismButton(
                onClick = { onChange(!checked) },
                shape = PrismShapes.Control,
                focusedScale = 1.02f,
                interactionSource = source,
                idleTint = Color.Transparent,
                invertOnFocus = false
            )
            .padding(horizontal = 8.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, color = fg, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            Text(subtitle, color = sub, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
        }
        Switch(
            checked = checked,
            onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedThumbColor = if (on) PrismColors.PureWhite else PrismColors.PureBlack,
                checkedTrackColor = if (on) PrismColors.PureBlack else PrismColors.PureWhite,
                uncheckedThumbColor = PrismColors.MutedZinc,
                uncheckedTrackColor = PrismColors.TrackZinc
            )
        )
    }
}

@Composable
private fun SettingsHeader(text: String) {
    Text(text, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp, letterSpacing = 0.8.sp)
}

/** A titled block on a soft glass card: the settings read as groups, not one long list. */
@Composable
private fun SettingsGroup(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            title,
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.JetBrainsMono,
            fontSize = 10.sp,
            letterSpacing = 1.sp,
            modifier = Modifier.padding(start = 6.dp)
        )
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(24.dp))
                .background(Color(0x0FFFFFFF))
                .padding(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) { content() }
    }
}

private const val SGDB_API_PAGE = "https://www.steamgriddb.com/profile/preferences/api"

/**
 * "Quer seus jogos mais bonitos automaticamente?": a step-by-step to create a free
 * SteamGridDB key, a button that opens the right page, and a masked field to paste it.
 * The key stays on this phone and is only ever sent to SteamGridDB.
 */
@Composable
private fun SteamGridDbKeyField(current: String, onSave: (String, (Boolean) -> Unit) -> Unit) {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    val connected = current.isNotBlank()
    var editing by remember(current) { mutableStateOf(!connected) }
    var text by remember(current) { mutableStateOf("") }
    var reveal by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(PrismShapes.Tile)
            .background(Brush.linearGradient(listOf(Color(0x2E3B82F6), Color(0x14A855F7))))
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Icon(MIcons.Rounded.AutoAwesome, null, tint = PrismColors.PureWhite, modifier = Modifier.size(20.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    if (connected) "Capas automáticas ativadas" else "Quer seus jogos mais bonitos automaticamente?",
                    color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 15.sp
                )
                Text(
                    if (connected) "Fundos sem logo, logos e ícones vêm do SteamGridDB, também para jogos fora da Steam."
                    else "Com uma chave grátis do SteamGridDB, o PrismHub busca fundos sem logo, logos e ícones para todos os seus jogos.",
                    color = PrismColors.SubtleLight, fontFamily = PrismFonts.Inter, fontSize = 11.sp
                )
            }
            if (connected) {
                Icon(MIcons.Rounded.CheckCircle, "Conectado", tint = Color(0xFF4ADE80), modifier = Modifier.size(22.dp))
            }
        }

        if (!editing) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                SmallSettingsPill("Trocar chave") { editing = true }
                SmallSettingsPill("Remover") { onSave("") { } }
            }
            return@Column
        }

        listOf(
            "Toque em Abrir site e entre com sua conta Steam (é o login do próprio SteamGridDB).",
            "Na página de API, toque em Generate API Key.",
            "Copie a chave, volte aqui, cole abaixo e toque em Salvar."
        ).forEachIndexed { i, step ->
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.Top) {
                Box(
                    modifier = Modifier.size(20.dp).clip(CircleShape).background(Color(0x33FFFFFF)),
                    contentAlignment = Alignment.Center
                ) {
                    Text("${i + 1}", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 11.sp)
                }
                Text(step, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp, modifier = Modifier.weight(1f))
            }
        }
        SmallSettingsPill("Abrir site", icon = MIcons.Rounded.OpenInNew) {
            runCatching {
                ctx.startActivity(
                    android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(SGDB_API_PAGE))
                        .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
                )
            }
        }

        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .clip(PrismShapes.Control)
                    .background(if (error != null) Color(0x55FF6B6B) else Color(0x66000000))
                    .padding(start = 12.dp, end = 4.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(Modifier.weight(1f).padding(vertical = 10.dp)) {
                    if (text.isEmpty()) {
                        Text("Cole a chave aqui", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 13.sp)
                    }
                    androidx.compose.foundation.text.BasicTextField(
                        value = text,
                        onValueChange = { text = it.trim(); error = null },
                        singleLine = true,
                        visualTransformation = if (reveal) androidx.compose.ui.text.input.VisualTransformation.None
                            else androidx.compose.ui.text.input.PasswordVisualTransformation(),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                            keyboardType = androidx.compose.ui.text.input.KeyboardType.Password,
                            autoCorrectEnabled = false
                        ),
                        textStyle = androidx.compose.ui.text.TextStyle(color = PrismColors.PureWhite, fontFamily = PrismFonts.JetBrainsMono, fontSize = 13.sp),
                        cursorBrush = androidx.compose.ui.graphics.SolidColor(PrismColors.PureWhite),
                        modifier = Modifier.fillMaxWidth()
                    )
                }
                Box(
                    modifier = Modifier.size(36.dp).prismButton(onClick = { reveal = !reveal }, shape = CircleShape),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        if (reveal) MIcons.Rounded.VisibilityOff else MIcons.Rounded.Visibility,
                        contentDescription = if (reveal) "Esconder chave" else "Mostrar chave",
                        tint = PrismColors.MutedZinc, modifier = Modifier.size(18.dp)
                    )
                }
            }
            PrimaryPillButton(
                label = if (busy) "Verificando…" else "Salvar",
                icon = MIcons.Rounded.Check,
                onClick = {
                    if (!busy && text.isNotBlank()) {
                        busy = true
                        onSave(text) { ok ->
                            busy = false
                            error = if (ok) null else "O SteamGridDB recusou essa chave. Confira se copiou ela inteira."
                        }
                    }
                }
            )
        }
        error?.let { Text(it, color = Color(0xFFFF6B6B), fontFamily = PrismFonts.Inter, fontSize = 11.sp) }
        Text(
            "A chave fica só neste aparelho e é enviada apenas ao SteamGridDB. Sem ela, as capas da Steam continuam funcionando.",
            color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 10.sp
        )
    }
}

@Composable
private fun SmallSettingsPill(label: String, icon: androidx.compose.ui.graphics.vector.ImageVector? = null, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .prismButton(onClick = onClick, shape = CircleShape, invertOnFocus = true)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        icon?.let { Icon(it, null, tint = PrismColors.PureWhite, modifier = Modifier.size(14.dp)) }
        Text(label, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp)
    }
}

/** Every hub action with its gamepad button and keyboard key. */
@Composable
private fun ControlsReference() {
    val rows = listOf(
        ControllerAction.PRIMARY_LAUNCH to "Jogar / abrir",
        ControllerAction.MOVE_RIGHT to "Navegar",
        ControllerAction.PREV_SECTION to "Seção anterior",
        ControllerAction.NEXT_SECTION to "Próxima seção",
        ControllerAction.EDIT_STEAM_ARTWORK to "Detalhes / editar",
        ControllerAction.TOGGLE_FAVORITE to "Favoritar",
        ControllerAction.ADD_GAME_APK to "Adicionar jogo",
        ControllerAction.OPEN_SEARCH to "Buscar",
        ControllerAction.OPEN_STREAM to "Jogar o que está no PC",
        ControllerAction.FLIP_BOX to "Virar a caixa (Estante)",
        ControllerAction.CYCLE_LAYOUT_BACK to "Estilo anterior",
        ControllerAction.CYCLE_LAYOUT to "Próximo estilo",
        ControllerAction.OPEN_SETTINGS to "Configurações",
        ControllerAction.BACK_OR_DISMISS to "Voltar / fechar"
    )
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("CONTROLES", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp, letterSpacing = 0.8.sp, modifier = Modifier.weight(1f))
            Text("GAMEPAD", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp, modifier = Modifier.width(64.dp))
            Text("TECLADO", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp, modifier = Modifier.width(64.dp))
        }
        rows.forEach { (action, label) ->
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(label, color = PrismColors.OffWhite, fontFamily = PrismFonts.Inter, fontSize = 12.sp, modifier = Modifier.weight(1f))
                Box(Modifier.width(64.dp)) {
                    CompositionLocalProvider(LocalInputMode provides InputMode.GAMEPAD) { KeyHint(action) }
                }
                Box(Modifier.width(64.dp)) {
                    CompositionLocalProvider(LocalInputMode provides InputMode.KEYBOARD) { KeyHint(action) }
                }
            }
        }
        Text(
            text = "Toque: toque no card para selecionar, toque de novo para jogar; segure para personalizar.",
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.Inter,
            fontSize = 11.sp
        )
    }
}

@Composable
private fun SettingsActionRow(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    subtitle: String? = null,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .prismButton(onClick = onClick, shape = RoundedCornerShape(18.dp), focusedScale = 1.02f, invertOnFocus = true, idleTint = Color.Transparent)
            .padding(horizontal = 10.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Box(
            modifier = Modifier.size(36.dp).clip(RoundedCornerShape(12.dp)).background(Color(0x1FFFFFFF)),
            contentAlignment = Alignment.Center
        ) {
            Icon(icon, null, tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            if (subtitle != null) {
                Text(subtitle, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
            }
        }
        Icon(MIcons.Rounded.ChevronRight, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(18.dp))
    }
}
