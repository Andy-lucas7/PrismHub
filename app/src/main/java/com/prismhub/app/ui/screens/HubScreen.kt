package com.prismhub.app.ui.screens

import android.app.Activity
import android.content.res.Configuration
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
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
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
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
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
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
import com.prismhub.app.ui.components.AmbientArtBackdrop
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
import kotlinx.coroutines.delay

@Composable
fun PrismHubAppRoot(
    viewModel: HubViewModel,
    controllerNavigator: ControllerNavigator
) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val focusManager = LocalFocusManager.current
    val reducedMotion = remember(ctx) { PrismMotion.isPowerSaveOrReducedMotion(ctx) }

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
    val inputMode by controllerNavigator.inputMode.collectAsStateWithLifecycle()
    // Focus rings and key hints show whenever the hub is driven by keys (gamepad or keyboard)
    val keyNav = inputMode != InputMode.TOUCH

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
        showAddModal = true
    }

    fun openEditModal(entry: HubEntry) {
        modalTarget = entry
        addConsolePreset = entry.consolePlatform
        showAddModal = true
    }

    fun closeSearch() {
        searchVisible = false
        controllerNavigator.textInputFocused = false
        focusManager.clearFocus()
        viewModel.setSearchQuery("")
    }

    fun cycleLayout() {
        viewModel.setLayoutMode(ControllerNavigationMath.cycleEnum(layoutMode, HubLayoutMode.entries, forward = true))
    }

    // Keep the selection valid when the list shrinks (item removed/hidden, filter, rescan)
    val navCount = if (consoleOverview) ConsolePlatform.entries.size else activeListForNavigation.size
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
                if (action == ControllerAction.PRIMARY_LAUNCH || action == ControllerAction.OPEN_SETTINGS) introEnterSignal++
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
                ControllerAction.PREV_SECTION ->
                    viewModel.selectSection(ControllerNavigationMath.cycleEnum(section, HubSection.entries, forward = false))
                ControllerAction.NEXT_SECTION ->
                    viewModel.selectSection(ControllerNavigationMath.cycleEnum(section, HubSection.entries, forward = true))
                ControllerAction.CYCLE_LAYOUT -> cycleLayout()
                ControllerAction.ADD_GAME_APK -> openAddModal(selectedConsole)
                ControllerAction.OPEN_SETTINGS -> showSettings = true
                ControllerAction.OPEN_SEARCH -> searchVisible = true
                ControllerAction.BACK_OR_DISMISS -> when {
                    searchVisible -> closeSearch()
                    section == HubSection.CONSOLES && selectedConsole != null -> viewModel.selectConsole(null)
                }
                ControllerAction.TOGGLE_FAVORITE -> if (!consoleOverview) focusedItem?.let { viewModel.toggleFavorite(it) }
                ControllerAction.EDIT_STEAM_ARTWORK -> if (!consoleOverview) focusedItem?.let { openEditModal(it) }
                ControllerAction.PRIMARY_LAUNCH -> if (consoleOverview) {
                    orderedConsolePlatforms(entries).getOrNull(selectedIndex)?.let { viewModel.selectConsole(it) }
                } else {
                    focusedItem?.let { triggerLaunch(it) }
                }
                ControllerAction.MOVE_LEFT, ControllerAction.MOVE_RIGHT,
                ControllerAction.MOVE_UP, ControllerAction.MOVE_DOWN -> {
                    val cols = if (isLandscape) 4 else 2
                    val next = when {
                        consoleOverview ->
                            ControllerNavigationMath.stepGridIndex(selectedIndex, action, ConsolePlatform.entries.size, cols)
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
    LaunchedEffect(controllerNavigator) {
        controllerNavigator.actions.collect { handleAction(it) }
    }

    val tools = HubToolActions(
        layoutMode = layoutMode,
        searchActive = searchVisible,
        onSearch = { if (searchVisible) closeSearch() else searchVisible = true },
        onAdd = { openAddModal(selectedConsole) },
        onCycleLayout = ::cycleLayout,
        onMenu = { showSettings = true }
    )
    val drilledConsole = selectedConsole
    val sectionTitle = if (section == HubSection.CONSOLES && drilledConsole != null) drilledConsole.displayName else section.label
    val sectionSubtitle = if (consoleOverview) {
        "${ConsolePlatform.entries.size} plataformas"
    } else {
        val n = activeListForNavigation.size
        val noun = if (section == HubSection.GAMES || section == HubSection.CONSOLES) {
            if (n == 1) "jogo" else "jogos"
        } else {
            if (n == 1) "item" else "itens"
        }
        "$n $noun · ${layoutMode.label}"
    }

    CompositionLocalProvider(LocalInputMode provides inputMode) {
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
            // Background: full-bleed key art in "Destaque", pre-blurred ambient elsewhere
            if (fullBleedStage) {
                FeaturedBackdrop(entry = focusedItem, artworks = artworks)
            } else {
                AmbientArtBackdrop(entry = focusedItem, artworks = artworks)
            }

            val mainContent: @Composable () -> Unit = {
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
                            onLaunch = ::triggerLaunch,
                            onEditArtwork = ::openEditModal,
                            onToggleFavorite = { viewModel.toggleFavorite(it) },
                            onAddConsoleGame = { plat -> openAddModal(plat) }
                        )
                        visibleItems.isEmpty() -> EmptyHubState(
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
                            onEditArtwork = ::openEditModal
                        )
                    }
                }
            }

            val filterRow: @Composable (Dp) -> Unit = { hPad ->
                AnimatedVisibility(visible = section == HubSection.GAMES) {
                    val counts = remember(entries) {
                        val games = entries.filter { !it.isHidden && (it.section == HubSection.GAMES || it.section == HubSection.CONSOLES) }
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
                        horizontalPadding = hPad,
                        onSelect = { viewModel.setGamesFilter(it) }
                    )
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
                        tools = tools
                    )
                    Column(modifier = Modifier.weight(1f).fillMaxSize()) {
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
                            modifier = Modifier.padding(start = 8.dp, end = 24.dp, top = 12.dp, bottom = 8.dp)
                        )
                        filterRow(8.dp)
                        Box(modifier = Modifier.weight(1f).fillMaxWidth()) { mainContent() }
                    }
                }
            } else {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .systemBarsPadding()
                ) {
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
                        modifier = Modifier.padding(start = 20.dp, end = 12.dp, top = 10.dp, bottom = 10.dp)
                    )
                    filterRow(20.dp)
                    Box(modifier = Modifier.weight(1f).fillMaxWidth()) { mainContent() }
                    HubNavDock(
                        section = section,
                        onSelectSection = { viewModel.selectSection(it) },
                        modifier = Modifier
                            .align(Alignment.CenterHorizontally)
                            .padding(top = 4.dp, bottom = 10.dp)
                    )
                }
            }

            // Toast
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
                        text = toastMessage?.text.orEmpty(),
                        color = PrismColors.PureWhite,
                        fontFamily = PrismFonts.Inter,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium
                    )
                }
            }

            if (showAddModal) {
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
                    onDismiss = { showAddModal = false },
                    onSave = { saved ->
                        viewModel.saveEntry(saved)
                        showAddModal = false
                    },
                    onDelete = { toDelete ->
                        viewModel.removeEntry(toDelete)
                        showAddModal = false
                    },
                    libraryPackages = libraryPackages
                )
            }

            if (showSettings) {
                PrismSettingsDialog(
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
                .verticalScroll(rememberScrollState())
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("Menu", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 20.sp)
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .clip(PrismShapes.Pill)
                        .background(PrismColors.GlassFill)
                        .clickable(onClick = onDismiss),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(MIcons.Rounded.Close, contentDescription = "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
                }
            }

            SettingsActionRow(icon = MIcons.Rounded.Refresh, title = "Reescanear apps e buscar capas", onClick = onRescan)
            SettingsActionRow(icon = MIcons.Rounded.Visibility, title = "Restaurar itens ocultos", onClick = onRestoreHidden)
            SettingsActionRow(icon = MIcons.Rounded.AutoAwesome, title = "Rever abertura holográfica", onClick = onReplayIntro)

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Vitrine demo", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    Text("Exemplos quando a biblioteca está vazia", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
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

            ControlsReference()
        }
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
        ControllerAction.EDIT_STEAM_ARTWORK to "Personalizar arte",
        ControllerAction.TOGGLE_FAVORITE to "Favoritar",
        ControllerAction.ADD_GAME_APK to "Adicionar jogo",
        ControllerAction.OPEN_SEARCH to "Buscar",
        ControllerAction.CYCLE_LAYOUT to "Trocar layout",
        ControllerAction.OPEN_SETTINGS to "Menu",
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
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(PrismShapes.Control)
            .background(PrismColors.GlassFill)
            .border(1.dp, PrismColors.GlassBorder, PrismShapes.Control)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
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
    horizontalPadding: Dp,
    onSelect: (GamesSubFilter) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(start = horizontalPadding, end = horizontalPadding, bottom = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        GamesSubFilter.entries.forEach { f ->
            val active = f == current
            Row(
                modifier = Modifier
                    .clip(PrismShapes.Pill)
                    .background(if (active) PrismColors.PureWhite else Color(0x66101013))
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
