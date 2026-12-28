package com.prismhub.app.ui.screens

import com.prismhub.app.ui.theme.prismPopupPanel
import android.content.Intent
import android.net.Uri
import android.view.KeyEvent as AndroidKeyEvent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.material.icons.rounded.Download
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import com.prismhub.app.ui.theme.PrismSkeleton
import com.prismhub.app.ui.theme.PrismSparkles
import com.prismhub.app.ui.theme.prismShimmer
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Android
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.ViewCarousel
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.ApkArchiveInspector
import com.prismhub.app.data.ArtworkStorage
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.data.GameMatch
import androidx.compose.runtime.CompositionLocalProvider
import com.prismhub.app.ui.components.ArtworkHooks
import com.prismhub.app.ui.components.LocalArtworkHooks
import com.prismhub.app.data.HubRepository
import com.prismhub.app.data.LaunchableAppCandidate
import com.prismhub.app.data.OnlineArtworkFetcher
import com.prismhub.app.data.PrismArtworkCache
import com.prismhub.app.input.ControllerNavigationMath
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.components.AppIcon
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.components.InstalledAppPickerDialog
import com.prismhub.app.ui.components.DialogPresence
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.components.PrismGameCard
import com.prismhub.app.ui.components.accent
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismGlass
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.frostedChrome
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismGlass
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.UUID

/**
 * Add / edit a hub card.
 * Landscape-first: live preview rail on the left, tabbed editor on the right (L1 / R1 switch tabs).
 * Portrait: preview on top, the same tabs below.
 * Every control is a frosted glass button reachable by touch and controller (A confirms, B closes).
 */
@Composable
fun AddEditGameModal(
    initialEntry: HubEntry?,
    defaultSection: HubSection,
    defaultConsole: ConsolePlatform?,
    installedEmulators: List<HubEntry>,
    isLandscape: Boolean,
    controllerActive: Boolean = false,
    onDismiss: () -> Unit,
    onSave: (HubEntry) -> Unit,
    onDelete: ((HubEntry) -> Unit)? = null,
    libraryPackages: Set<String> = emptySet(),
    /** Artwork files created by this editor session that end up unused (cancel / replaced before saving). */
    onDiscardFiles: (List<String>) -> Unit = {}
) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val isEditing = initialEntry != null

    val draftId = remember(initialEntry) { initialEntry?.id ?: "custom:${UUID.randomUUID()}" }
    var title by remember(initialEntry) { mutableStateOf(initialEntry?.title ?: "") }
    var packageName by remember(initialEntry) { mutableStateOf(initialEntry?.packageName ?: "") }
    var apkPathOrUri by remember(initialEntry) { mutableStateOf(initialEntry?.apkPathOrUri ?: "") }
    var romOrLaunchUri by remember(initialEntry) { mutableStateOf(initialEntry?.romOrLaunchUri ?: "") }
    var section by remember(initialEntry) {
        mutableStateOf(
            // New items land in the section the user is looking at (Emuladores/Hubs included)
            initialEntry?.section ?: defaultSection
        )
    }
    var sourceOrigin by remember(initialEntry) {
        mutableStateOf(
            initialEntry?.sourceOrigin
                ?: if (defaultConsole != null) SourceOrigin.CONSOLE_GAME else SourceOrigin.RECOMP_PORT_APK
        )
    }
    var consolePlatform by remember(initialEntry) { mutableStateOf(initialEntry?.consolePlatform ?: defaultConsole) }
    var showPortTag by remember(initialEntry) { mutableStateOf(initialEntry?.showPortTag ?: false) }
    var gridLogoOverlay by remember(initialEntry) { mutableStateOf(initialEntry?.gridLogoOverlay) }
    var targetEmulatorPkg by remember(initialEntry) { mutableStateOf(initialEntry?.targetEmulatorPackage ?: "") }
    var customBgPath by remember(initialEntry) { mutableStateOf(initialEntry?.customBackgroundPath) }
    var customLogoPath by remember(initialEntry) { mutableStateOf(initialEntry?.customLogoPath) }
    var customIconPath by remember(initialEntry) { mutableStateOf(initialEntry?.customIconPath) }
    var logoScale by remember(initialEntry) { mutableFloatStateOf(initialEntry?.logoScale ?: 1.0f) }
    var isFavorite by remember(initialEntry) { mutableStateOf(initialEntry?.isFavorite ?: false) }
    var isInstalled by remember(initialEntry) { mutableStateOf(initialEntry?.isInstalled ?: false) }
    var previewMode by remember { mutableStateOf(HubLayoutMode.CAROUSEL) }
    // Editing usually starts from the art; adding starts from what the card opens (app / APK).
    var activeTab by remember(initialEntry) { mutableStateOf(if (isEditing) ModalTab.ART else ModalTab.SOURCE) }
    var statusNote by remember { mutableStateOf<String?>(null) }
    var fetchingArt by remember { mutableStateOf(false) }
    // Files written by this editor session (picked or downloaded); unused ones are discarded on close.
    val createdFiles = remember { mutableListOf<String>() }
    fun track(path: String?): String? = path?.also { if (it !in createdFiles) createdFiles += it }

    // "Which game is this?" lookup
    val sgdbKey by HubRepository.steamGridDbKeyFlow(ctx).collectAsState(initial = "")
    var lookupQuery by remember(initialEntry) { mutableStateOf("") }
    var lookupResults by remember { mutableStateOf<List<GameMatch>>(emptyList()) }
    var lookupBusy by remember { mutableStateOf(false) }
    var lookupSearched by remember { mutableStateOf(false) }
    // The match whose art is being downloaded: its row stays on screen, alive, until the art is in
    var applying by remember { mutableStateOf<GameMatch?>(null) }

    var showInstalledPicker by remember { mutableStateOf(false) }
    var installedCandidates by remember { mutableStateOf<List<LaunchableAppCandidate>?>(null) }

    LaunchedEffect(showInstalledPicker) {
        if (showInstalledPicker && installedCandidates == null) {
            installedCandidates = HubRepository.listAllLaunchableCandidates(ctx)
        }
    }

    fun inspectApkPath(pathOrUri: String) {
        if (pathOrUri.isBlank()) return
        scope.launch {
            statusNote = "Analisando APK..."
            val res = withContext(Dispatchers.IO) { ApkArchiveInspector.inspect(ctx, pathOrUri) }
            if (res == null) {
                statusNote = "Não foi possível ler os metadados do APK (verifique o caminho)."
                return@launch
            }
            packageName = res.packageName
            if (title.isBlank()) title = res.label
            isInstalled = res.isInstalledOnDevice
            sourceOrigin = SourceOrigin.RECOMP_PORT_APK
            if (res.iconBitmap != null && customIconPath.isNullOrBlank()) {
                val savedIcon = track(ArtworkStorage.saveExtractedIconBitmap(ctx, draftId, res.iconBitmap))
                if (savedIcon != null) customIconPath = savedIcon
            }
            statusNote = if (res.isInstalledOnDevice) {
                "APK reconhecido (${res.packageName}), já instalado"
            } else {
                "APK reconhecido (${res.packageName}), pronto para instalar"
            }
        }
    }

    fun fetchOnlineArtworkForDraft() {
        val cleanTitle = title.trim()
        if (cleanTitle.isBlank()) {
            statusNote = "Digite o nome do jogo antes de buscar capa & logo online."
            return
        }
        if (fetchingArt) return
        scope.launch {
            fetchingArt = true
            statusNote = "Buscando capa e logo PNG na Steam / Wikipedia / Play Store..."
            val draftForFetch = HubEntry(
                id = draftId,
                title = cleanTitle,
                packageName = packageName.ifBlank { null },
                section = section,
                sourceOrigin = sourceOrigin,
                consolePlatform = consolePlatform
            )
            val fetched = try {
                OnlineArtworkFetcher.fetchForEntry(ctx, draftForFetch, forceRefresh = true, steamGridDbKey = sgdbKey)
            } finally {
                fetchingArt = false
            }
            if (!fetched.backgroundPath.isNullOrBlank() && fetched.backgroundPath != customBgPath) {
                customBgPath = track(fetched.backgroundPath)
            }
            if (!fetched.logoPath.isNullOrBlank() && fetched.logoPath != customLogoPath) {
                customLogoPath = track(fetched.logoPath)
            }
            statusNote = when {
                !fetched.backgroundPath.isNullOrBlank() && !fetched.logoPath.isNullOrBlank() ->
                    "Capa Hero e Logo transparente baixados!"
                !fetched.backgroundPath.isNullOrBlank() ->
                    "Capa Hero baixada! Adicione uma Logo PNG se desejar."
                !fetched.logoPath.isNullOrBlank() ->
                    "Logo transparente baixada!"
                else ->
                    "Nenhuma capa encontrada para \"$cleanTitle\". Confira o nome e a conexão, ou adicione a arte manualmente."
            }
        }
    }

    fun runLookup() {
        val q = lookupQuery.trim().ifBlank { title.trim() }
        if (q.length < 2) {
            statusNote = "Digite o nome do jogo para procurar."
            return
        }
        lookupQuery = q
        scope.launch {
            lookupBusy = true
            lookupResults = OnlineArtworkFetcher.searchGames(q, sgdbKey)
            lookupBusy = false
            lookupSearched = true
        }
    }

    fun pickMatch(match: GameMatch) {
        if (applying != null) return
        scope.launch {
            statusNote = "Baixando capa, logo e ícone de ${match.name}…"
            applying = match
            title = match.name
            val applied = try {
                OnlineArtworkFetcher.applyGameMatch(ctx, draftId, match, sgdbKey)
            } finally {
                applying = null
                lookupResults = emptyList()
                lookupSearched = false
            }
            track(applied.backgroundPath)?.let { customBgPath = it }
            track(applied.logoPath)?.let { customLogoPath = it }
            track(applied.iconPath)?.let { customIconPath = it }
            val got = listOfNotNull(
                "capa".takeIf { applied.backgroundPath != null },
                "logo".takeIf { applied.logoPath != null },
                "ícone".takeIf { applied.iconPath != null }
            )
            statusNote = when {
                got.isEmpty() -> "Nenhuma arte encontrada para ${match.name}."
                applied.iconPath == null && sgdbKey.isBlank() ->
                    "${match.name}: ${got.joinToString(", ")} aplicados. Ícone vem do SteamGridDB (chave nas configurações)."
                else -> "${match.name}: ${got.joinToString(", ")} aplicados."
            }
        }
    }

    val apkPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
            runCatching {
                ctx.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            apkPathOrUri = uri.toString()
            inspectApkPath(uri.toString())
        }
    }

    val bgPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val saved = track(ArtworkStorage.saveBackgroundFromUri(ctx, draftId, uri))
                if (saved != null) customBgPath = saved
            }
        }
    }

    val logoPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val saved = track(ArtworkStorage.saveLogoFromUri(ctx, draftId, uri))
                if (saved != null) customLogoPath = saved
            }
        }
    }

    val iconPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val saved = track(ArtworkStorage.saveIconFromUri(ctx, draftId, uri))
                if (saved != null) customIconPath = saved
            }
        }
    }

    // Every edited field is a key: a missing key silently dropped that edit on save (ROM / emulator did).
    val previewEntry = remember(
        draftId, title, packageName, apkPathOrUri, romOrLaunchUri, targetEmulatorPkg, section, sourceOrigin,
        consolePlatform, customBgPath, customLogoPath, customIconPath, logoScale, isFavorite, isInstalled,
        showPortTag, gridLogoOverlay
    ) {
        // Start from the existing entry so fields the editor does not show (hidden state, colors, stats) survive.
        (initialEntry ?: HubEntry(id = draftId, title = "")).copy(
            id = draftId,
            title = title.ifBlank { "Novo Jogo" },
            packageName = packageName.ifBlank { null },
            apkPathOrUri = apkPathOrUri.ifBlank { null },
            romOrLaunchUri = romOrLaunchUri.ifBlank { null },
            targetEmulatorPackage = targetEmulatorPkg.ifBlank { null },
            section = section,
            sourceOrigin = sourceOrigin,
            consolePlatform = consolePlatform,
            customBackgroundPath = customBgPath,
            customLogoPath = customLogoPath,
            customIconPath = customIconPath,
            logoScale = logoScale,
            isInstalled = isInstalled,
            isFavorite = isFavorite,
            isDemoSeed = false,
            showPortTag = showPortTag && consolePlatform == null,
            gridLogoOverlay = gridLogoOverlay
        )
    }

    fun discardUnusedFiles(kept: HubEntry?) {
        val keep = setOfNotNull(kept?.customBackgroundPath, kept?.customLogoPath, kept?.customIconPath)
        val unused = createdFiles.filter { it !in keep }
        createdFiles.clear()
        if (unused.isNotEmpty()) onDiscardFiles(unused)
    }

    val dismiss: () -> Unit = {
        discardUnusedFiles(initialEntry)
        onDismiss()
    }

    val romPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
            // Persist the grant so the emulator can still be handed the ROM after a reboot.
            runCatching {
                ctx.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            romOrLaunchUri = uri.toString()
        }
    }

    var previewArtwork by remember { mutableStateOf<EntryArtworkBundle?>(null) }
    LaunchedEffect(previewEntry) {
        previewArtwork = PrismArtworkCache.loadOrGenerate(ctx, previewEntry)
    }

    fun linkInstalledApp(cand: LaunchableAppCandidate) {
        val previousLabel = installedCandidates?.firstOrNull { it.packageName == packageName }?.label
        packageName = cand.packageName
        if (title.isBlank() || title == previousLabel) title = cand.label
        isInstalled = true
        sourceOrigin = if (cand.isOfficialStore) SourceOrigin.OFFICIAL_STORE else SourceOrigin.RECOMP_PORT_APK
        showInstalledPicker = false
        statusNote = "${cand.label} vinculado"
        // New card without artwork: fetch hero + logo right away so the preview is never empty.
        if (customBgPath.isNullOrBlank()) fetchOnlineArtworkForDraft()
    }

    // Looked up again only when a download may have changed it
    val gridHasLogo = remember(draftId, fetchingArt, applying) { OnlineArtworkFetcher.gridHasLogo(ctx, draftId) }
    val tabFocus = remember { FocusRequester() }
    val pickApk = { apkPicker.launch(arrayOf("application/vnd.android.package-archive", "*/*")) }
    val pickBg = { bgPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
    val pickLogo = { logoPicker.launch(arrayOf("image/png", "image/webp", "image/*")) }
    val pickIcon = { iconPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }

    PrismDialog(
        onDismiss = dismiss,
        controllerActive = controllerActive,
        initialFocus = tabFocus,
        onControllerKey = { ev ->
            // L1 / R1 switch tabs, like the hub sections
            val forward: Boolean? = when (ev.keyCode) {
                AndroidKeyEvent.KEYCODE_BUTTON_R1 -> true
                AndroidKeyEvent.KEYCODE_BUTTON_L1 -> false
                else -> null
            }
            if (forward != null && ev.action == AndroidKeyEvent.ACTION_DOWN && ev.repeatCount == 0) {
                activeTab = ControllerNavigationMath.cycleEnum(activeTab, ModalTab.entries, forward)
                if (controllerActive) runCatching { tabFocus.requestFocus() }
            }
            forward != null
        }
    ) {
        // With the keyboard up the dialog shrinks to what is left above it. In that "typing" mode
        // only the editor stays (header, preview and footer fold away), so the field being
        // typed in is always on screen, big, right above the keyboard.
        val typing = WindowInsets.ime.getBottom(LocalDensity.current) > 0
        Column(
            modifier = Modifier
                .padding(horizontal = if (isLandscape) 12.dp else 8.dp, vertical = 6.dp)
                .fillMaxWidth(if (isLandscape) 0.97f else 1f)
                .widthIn(max = 1180.dp)
                .fillMaxHeight(if (typing) 1f else if (isLandscape) 0.97f else 0.95f)
                .prismPopupPanel(RoundedCornerShape(24.dp))
                .padding(horizontal = 18.dp, vertical = if (typing) 8.dp else 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            if (!typing) ModalHeader(
                isEditing = isEditing,
                isFavorite = isFavorite,
                onToggleFavorite = { isFavorite = !isFavorite },
                onDismiss = dismiss
            )

            val previewRail: @Composable (Modifier) -> Unit = { mod ->
                PreviewRail(
                    entry = previewEntry,
                    artwork = previewArtwork,
                    previewMode = previewMode,
                    onTogglePreviewMode = {
                        previewMode = if (previewMode == HubLayoutMode.GRID) HubLayoutMode.CAROUSEL else HubLayoutMode.GRID
                    },
                    logoScale = logoScale,
                    onLogoScaleChange = { logoScale = it },
                    hasLogo = !customLogoPath.isNullOrBlank(),
                    fetchingArt = fetchingArt,
                    modifier = mod
                )
            }
            val editorPane: @Composable (Modifier) -> Unit = { mod ->
                Column(modifier = mod, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (!typing) ModalTabSelector(active = activeTab, onSelect = { activeTab = it }, activeFocus = tabFocus)
                    // Status of the last action (lookup, APK read, download) always visible, never buried
                    StatusNote(statusNote, busy = applying != null || fetchingArt || lookupBusy)
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth()
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        when (activeTab) {
                            ModalTab.SOURCE -> SourceTab(
                                title = title,
                                packageName = packageName,
                                isInstalled = isInstalled,
                                sourceOrigin = sourceOrigin,
                                apkPathOrUri = apkPathOrUri,
                                onApkPathChange = { apkPathOrUri = it },
                                onPickApk = pickApk,
                                onInspectPath = { inspectApkPath(apkPathOrUri) },
                                onOpenInstalledPicker = { showInstalledPicker = true },
                                onUnlinkApp = {
                                    packageName = ""
                                    isInstalled = false
                                }
                            )
                            ModalTab.GAME -> GameTab(
                                title = title,
                                onTitleChange = { title = it },
                                lookup = {}
                            )
                            ModalTab.ART -> ArtTab(
                                title = title,
                                onTitleChange = { title = it },
                                artwork = previewArtwork,
                                customBgPath = customBgPath,
                                customLogoPath = customLogoPath,
                                customIconPath = customIconPath,
                                onPickBg = pickBg,
                                onClearBg = { customBgPath = null },
                                onPickLogo = pickLogo,
                                onClearLogo = { customLogoPath = null },
                                onPickIcon = pickIcon,
                                onClearIcon = { customIconPath = null },
                                // Search by the name and list the matches; nothing is applied until one is picked
                                onFetchOnlineArtwork = {
                                    lookupQuery = title
                                    runLookup()
                                },
                                searchBusy = lookupBusy,
                                searched = lookupSearched,
                                results = lookupResults,
                                applying = applying,
                                onPick = ::pickMatch,
                                // Default: off when the grid cover already has the logo printed on it
                                logoOverCover = gridLogoOverlay ?: !gridHasLogo,
                                onLogoOverCoverChange = { gridLogoOverlay = it }
                            )
                            ModalTab.PLACE -> PlaceTab(
                                section = section,
                                onSectionChange = { section = it },
                                consolePlatform = consolePlatform,
                                isPort = showPortTag,
                                onPortChange = { showPortTag = it },
                                onConsoleChange = {
                                    consolePlatform = it
                                    if (it != null && sourceOrigin != SourceOrigin.OFFICIAL_STORE && packageName.isBlank()) {
                                        sourceOrigin = SourceOrigin.CONSOLE_GAME
                                    }
                                },
                                installedEmulators = installedEmulators,
                                targetEmulatorPkg = targetEmulatorPkg,
                                onEmulatorChange = { targetEmulatorPkg = it },
                                romOrLaunchUri = romOrLaunchUri,
                                onRomUriChange = { romOrLaunchUri = it },
                                onPickRom = { romPicker.launch(arrayOf("*/*")) }
                            )
                        }
                    }
                }
            }

            // One fixed tree whatever the keyboard does: the editor must keep its place, or the focused
            // field is rebuilt and the keyboard closes. Only the preview comes and goes beside it.
            if (isLandscape) {
                Row(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(18.dp)
                ) {
                    if (!typing) previewRail(Modifier.weight(0.34f).fillMaxHeight())
                    editorPane(Modifier.weight(if (typing) 1f else 0.66f).fillMaxHeight())
                }
            } else {
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    if (!typing) previewRail(Modifier.fillMaxWidth().weight(0.38f))
                    editorPane(Modifier.fillMaxWidth().weight(if (typing) 1f else 0.62f))
                }
            }

            if (!typing) ModalFooter(
                canDelete = initialEntry != null && onDelete != null,
                onDelete = {
                    if (initialEntry != null) {
                        discardUnusedFiles(null)
                        onDelete?.invoke(initialEntry)
                    }
                },
                onCancel = dismiss,
                onSave = {
                    discardUnusedFiles(previewEntry)
                    onSave(previewEntry)
                }
            )
        }
    }

    DialogPresence(if (showInstalledPicker) Unit else null) {
        InstalledAppPickerDialog(
            candidates = installedCandidates,
            alreadyInLibrary = libraryPackages,
            onPick = ::linkInstalledApp,
            onDismiss = { showInstalledPicker = false },
            controllerActive = controllerActive
        )
    }
}

private enum class ModalTab(val label: String) {
    SOURCE("Como abrir"),
    GAME("Jogo"),
    ART("Arte"),
    PLACE("Onde aparece")
}

@Composable
private fun ModalHeader(
    isEditing: Boolean,
    isFavorite: Boolean,
    onToggleFavorite: () -> Unit,
    onDismiss: () -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = if (isEditing) "Editar jogo" else "Adicionar jogo",
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Outfit,
                fontWeight = FontWeight.Bold,
                fontSize = 18.sp,
                maxLines = 1
            )
            Text(
                text = "Identifique o jogo, ajuste a arte e diga como ele abre",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.Inter,
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        Row(
            modifier = Modifier
                .height(36.dp)
                .prismButton(onClick = onToggleFavorite, shape = CircleShape, selected = isFavorite)
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Icon(
                imageVector = if (isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                contentDescription = null,
                tint = PrismGlass.contentColor(isFavorite),
                modifier = Modifier.size(17.dp)
            )
            Text(
                text = "Favorito",
                color = PrismGlass.contentColor(isFavorite),
                fontFamily = PrismFonts.Inter,
                fontWeight = FontWeight.Medium,
                fontSize = 12.sp
            )
        }
        Box(
            modifier = Modifier
                .size(36.dp)
                .prismButton(onClick = onDismiss, shape = CircleShape),
            contentAlignment = Alignment.Center
        ) {
            Icon(MIcons.Rounded.Close, "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
        }
    }
}

@Composable
private fun ModalTabSelector(
    active: ModalTab,
    onSelect: (ModalTab) -> Unit,
    activeFocus: FocusRequester
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        ModalTab.entries.forEach { tab ->
            val selected = tab == active
            Box(
                modifier = Modifier
                    .weight(1f)
                    .height(36.dp)
                    .prismButton(
                        onClick = { onSelect(tab) },
                        shape = CircleShape,
                        selected = selected,
                        focusRequester = if (selected) activeFocus else null,
                        focusedScale = 1.03f,
                        invertOnFocus = true
                    ),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = tab.label,
                    color = PrismGlass.contentColor(selected),
                    fontFamily = PrismFonts.Inter,
                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        Text(
            text = "L1 / R1",
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.JetBrainsMono,
            fontSize = 9.sp
        )
    }
}

@Composable
private fun StatusNote(statusNote: String?, busy: Boolean = false) {
    if (statusNote.isNullOrBlank()) return
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .prismGlass(RoundedCornerShape(12.dp), Color(0x14FFFFFF))
            // While something downloads, a glass reflection sweeps over the note
            .prismShimmer(active = busy, highlight = Color(0x30FFFFFF))
            .padding(horizontal = 12.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        // The sparkles twinkle and turn while it works, and rest when it is done
        PrismSparkles(active = busy, size = 14.dp, tint = PrismColors.SubtleLight)
        Text(
            text = statusNote,
            color = PrismColors.SubtleLight,
            fontFamily = PrismFonts.Inter,
            fontSize = 11.sp,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
private fun PreviewRail(
    entry: HubEntry,
    artwork: EntryArtworkBundle?,
    previewMode: HubLayoutMode,
    onTogglePreviewMode: () -> Unit,
    logoScale: Float,
    onLogoScaleChange: (Float) -> Unit,
    hasLogo: Boolean,
    fetchingArt: Boolean,
    modifier: Modifier = Modifier
) {
    // The preview decodes its own draft art; it must not push draft bitmaps into the hub's shared cache.
    val previewFetching = rememberUpdatedState(if (fetchingArt) setOf(entry.id) else emptySet())
    val previewHooks = remember {
        ArtworkHooks(request = {}, visible = { _, _ -> }, fetching = previewFetching, failed = mutableStateOf(emptySet()), retry = {})
    }
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(8.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            ModalSectionLabel(if (previewMode == HubLayoutMode.GRID) "PRÉVIA DA GRADE" else "PRÉVIA DO CARROSSEL")
            Row(
                modifier = Modifier
                    .height(28.dp)
                    .prismButton(onClick = onTogglePreviewMode, shape = CircleShape)
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Icon(
                    if (previewMode == HubLayoutMode.GRID) MIcons.Rounded.ViewCarousel else MIcons.Rounded.GridView,
                    contentDescription = null,
                    tint = PrismColors.PureWhite,
                    modifier = Modifier.size(14.dp)
                )
                Text(
                    text = if (previewMode == HubLayoutMode.GRID) "Ver Carrossel" else "Ver Grade",
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Medium
                )
            }
        }

        // Same proportions as the real hub (carousel card 4:5, grid tile 1:1),
        // always fitting the rail (limited by height on short landscape screens)
        val ratio = if (previewMode == HubLayoutMode.GRID) 1f else 0.8f
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentAlignment = Alignment.Center
        ) {
            CompositionLocalProvider(LocalArtworkHooks provides previewHooks) {
                PrismGameCard(
                    entry = entry,
                    artwork = artwork,
                    layoutMode = previewMode,
                    isFocused = false,
                    cornerDp = if (previewMode == HubLayoutMode.GRID) PrismShapes.TileRadius else PrismShapes.CardRadius,
                    modifier = Modifier.aspectRatio(ratio, matchHeightConstraintsFirst = true)
                )
            }
        }

        if (hasLogo) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Text("Logo", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
                Slider(
                    value = logoScale,
                    onValueChange = onLogoScaleChange,
                    valueRange = 0.6f..1.5f,
                    colors = SliderDefaults.colors(
                        thumbColor = PrismColors.PureWhite,
                        activeTrackColor = PrismColors.PureWhite,
                        inactiveTrackColor = Color(0x33FFFFFF)
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .height(28.dp)
                )
                Text(
                    text = "${(logoScale * 100).toInt()}%",
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 11.sp
                )
            }
        }
    }
}

/** Como abrir: installed app (with its real launcher icon) or an APK file to install. */
@Composable
private fun SourceTab(
    title: String,
    packageName: String,
    isInstalled: Boolean,
    sourceOrigin: SourceOrigin,
    apkPathOrUri: String,
    onApkPathChange: (String) -> Unit,
    onPickApk: () -> Unit,
    onInspectPath: () -> Unit,
    onOpenInstalledPicker: () -> Unit,
    onUnlinkApp: () -> Unit
) {
    if (packageName.isNotBlank()) {
        // Linked app summary
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .prismGlass(RoundedCornerShape(16.dp), PrismGlass.Idle)
                .padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            AppIcon(packageName = packageName, size = 48.dp)
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = title.ifBlank { packageName },
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 15.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = packageName,
                    color = PrismColors.MutedZinc,
                    fontFamily = PrismFonts.JetBrainsMono,
                    fontSize = 10.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                com.prismhub.app.ui.theme.PrismTagRow(
                    when {
                        !isInstalled -> listOf("NÃO INSTALADO")
                        sourceOrigin == SourceOrigin.OFFICIAL_STORE -> listOf("INSTALADO", "LOJA")
                        else -> listOf("INSTALADO", "SIDELOAD")
                    },
                    modifier = Modifier.padding(top = 3.dp)
                )
            }
            GlassActionButton(icon = MIcons.Rounded.SwapHoriz, label = "Trocar app", onClick = onOpenInstalledPicker)
            GlassActionButton(icon = MIcons.Rounded.LinkOff, label = "Desvincular", onClick = onUnlinkApp)
        }
    } else {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            SourceTile(
                icon = MIcons.Rounded.Android,
                title = "App instalado",
                subtitle = "Jogos, ports e launchers",
                onClick = onOpenInstalledPicker,
                modifier = Modifier.weight(1f)
            )
            SourceTile(
                icon = MIcons.Rounded.FolderOpen,
                title = "Arquivo APK",
                subtitle = "Port ou recomp para instalar",
                onClick = onPickApk,
                modifier = Modifier.weight(1f)
            )
        }
    }

    if (apkPathOrUri.isNotBlank() || packageName.isBlank()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.Bottom
        ) {
            PrismTextField(
                value = apkPathOrUri,
                onValueChange = onApkPathChange,
                label = "Caminho do APK (opcional)",
                placeholder = "content://… ou /storage/…/port.apk",
                modifier = Modifier.weight(1f)
            )
            GlassActionButton(icon = MIcons.Rounded.Search, label = "Ler APK", onClick = onInspectPath)
        }
    }
}

/** Jogo: identify it (fills name + art) and name the card. */
@Composable
private fun GameTab(
    title: String,
    onTitleChange: (String) -> Unit,
    lookup: @Composable () -> Unit
) {
    PrismTextField(
        value = title,
        onValueChange = onTitleChange,
        label = "Nome no card",
        placeholder = "Ex: Zelda 64 Recompiled"
    )
    lookup()
}

/** Arte do card: automatic search by name + manual hero / logo / icon with thumbnails. */
@Composable
private fun ArtTab(
    title: String,
    onTitleChange: (String) -> Unit,
    artwork: EntryArtworkBundle?,
    customBgPath: String?,
    customLogoPath: String?,
    customIconPath: String?,
    onPickBg: () -> Unit,
    onClearBg: () -> Unit,
    onPickLogo: () -> Unit,
    onClearLogo: () -> Unit,
    onPickIcon: () -> Unit,
    onClearIcon: () -> Unit,
    onFetchOnlineArtwork: () -> Unit,
    searchBusy: Boolean = false,
    searched: Boolean = false,
    results: List<GameMatch> = emptyList(),
    applying: GameMatch? = null,
    onPick: (GameMatch) -> Unit = {},
    logoOverCover: Boolean = true,
    onLogoOverCoverChange: (Boolean) -> Unit = {}
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.Bottom
    ) {
        PrismTextField(
            value = title,
            onValueChange = onTitleChange,
            label = "Nome usado na busca",
            placeholder = "Ex: Zelda 64 Recompiled",
            leadingIcon = MIcons.Rounded.Search,
            // The keyboard's own key searches, like any search field
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { if (!searchBusy) onFetchOnlineArtwork() }),
            onClear = { onTitleChange("") },
            modifier = Modifier.weight(1f)
        )
        GlassActionButton(
            icon = MIcons.Rounded.AutoAwesome,
            label = if (searchBusy) "Buscando…" else "Buscar pelo nome",
            onClick = { if (!searchBusy) onFetchOnlineArtwork() },
            selected = true
        )
    }
    // Search results to choose from (the art is only applied after a pick)
    if (searchBusy) {
        // Skeletons keep the place of the answers: the list does not jump when they arrive
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            repeat(3) { MatchRowSkeleton() }
        }
    } else if (searched && results.isEmpty()) {
        Text("Nada encontrado. Tente o nome em inglês, como na Steam.", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
    }
    if (results.isNotEmpty()) {
        Text("Escolha o jogo certo", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp)
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            results.forEach { m ->
                GameMatchRow(
                    match = m,
                    applying = applying != null && applying == m,
                    dimmed = applying != null && applying != m,
                    onClick = { onPick(m) }
                )
            }
        }
    }

    ModalSectionLabel("CAPA DA ESTANTE")
    SelectableChipPill(
        label = "Mostrar logo sobre a capa",
        selected = logoOverCover,
        onClick = { onLogoOverCoverChange(!logoOverCover) }
    )

    ModalSectionLabel("ARTE DO CARD")
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        ArtworkSlotButton(
            title = "Fundo",
            hint = "Imagem larga",
            thumbnail = if (!customBgPath.isNullOrBlank() && artwork?.hasRealHeroArt == true) artwork.heroBitmap else null,
            fit = false,
            hasValue = !customBgPath.isNullOrBlank(),
            onPick = onPickBg,
            onClear = onClearBg,
            modifier = Modifier.weight(1.4f)
        )
        ArtworkSlotButton(
            title = "Logo",
            hint = "PNG transparente",
            thumbnail = artwork?.logoBitmap,
            fit = true,
            hasValue = !customLogoPath.isNullOrBlank(),
            onPick = onPickLogo,
            onClear = onClearLogo,
            modifier = Modifier.weight(1f)
        )
        ArtworkSlotButton(
            title = "Ícone",
            hint = "Usado na grade",
            thumbnail = artwork?.iconBitmap,
            fit = false,
            hasValue = !customIconPath.isNullOrBlank(),
            onPick = onPickIcon,
            onClear = onClearIcon,
            modifier = Modifier.weight(1f)
        )
    }
}

/** Onde aparece: hub section, platform (with its own colour/badge), emulator and ROM. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PlaceTab(
    section: HubSection,
    onSectionChange: (HubSection) -> Unit,
    consolePlatform: ConsolePlatform?,
    isPort: Boolean,
    onPortChange: (Boolean) -> Unit,
    onConsoleChange: (ConsolePlatform?) -> Unit,
    installedEmulators: List<HubEntry>,
    targetEmulatorPkg: String,
    onEmulatorChange: (String) -> Unit,
    romOrLaunchUri: String,
    onRomUriChange: (String) -> Unit,
    onPickRom: () -> Unit
) {
    ModalSectionLabel("SEÇÃO DO HUB")
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        HubSection.entries.forEach { sec ->
            SelectableChipPill(label = sec.label, selected = section == sec, onClick = { onSectionChange(sec) })
        }
    }

    ModalSectionLabel("PLATAFORMA")
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        // What the game is: plain Android (no tag), a port (PORT / APK tags) or a console game
        // (only the console's white logo is shown)
        SelectableChipPill(label = "Android", selected = consolePlatform == null && !isPort, onClick = {
            onConsoleChange(null); onPortChange(false)
        })
        SelectableChipPill(label = "Port APK", selected = consolePlatform == null && isPort, onClick = {
            onConsoleChange(null); onPortChange(true)
        })
        (ConsolePlatform.ordered + listOfNotNull(ConsolePlatform.RETRO.takeIf { consolePlatform == it })).forEach { plat ->
            SelectableChipPill(
                label = plat.displayName,
                selected = consolePlatform == plat,
                accent = plat.accent,
                leading = { ConsolePlatformBadge(platform = plat, size = 18.dp) },
                onClick = { onConsoleChange(plat); onPortChange(false) }
            )
        }
    }

    if (consolePlatform != null) {
        val matchingEmus = installedEmulators.filter { it.belongsTo(consolePlatform) && !it.packageName.isNullOrBlank() }
        ModalSectionLabel("EMULADOR E ROM")
        if (matchingEmus.isEmpty()) {
            Text(
                text = "Nenhum emulador de ${consolePlatform.displayName} instalado.",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.Inter,
                fontSize = 12.sp
            )
        } else {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                matchingEmus.forEach { emu ->
                    val pkg = emu.packageName.orEmpty()
                    SelectableChipPill(
                        label = emu.title,
                        selected = targetEmulatorPkg == pkg,
                        accent = consolePlatform.accent,
                        leading = { AppIcon(packageName = pkg, size = 20.dp) },
                        onClick = { onEmulatorChange(if (targetEmulatorPkg == pkg) "" else pkg) }
                    )
                }
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.Bottom
        ) {
            PrismTextField(
                value = romOrLaunchUri,
                onValueChange = onRomUriChange,
                label = "ROM / atalho (opcional)",
                placeholder = "Selecione a ROM (recomendado) ou cole um URI",
                modifier = Modifier.weight(1f)
            )
            GlassActionButton(icon = MIcons.Rounded.FolderOpen, label = "Selecionar ROM", onClick = onPickRom)
        }
    }
}

/**
 * "Esse jogo existe mas não foi reconhecido?": search by name across Steam (and SteamGridDB
 * with a key) and apply the chosen game's cover, logo and icon in one tap.
 */
@Composable
private fun GameLookupField(
    query: String,
    onQueryChange: (String) -> Unit,
    onSearch: () -> Unit,
    busy: Boolean,
    searched: Boolean,
    results: List<GameMatch>,
    onPick: (GameMatch) -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .prismGlass(RoundedCornerShape(16.dp), Color(0x0FFFFFFF))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text(
            "Não foi reconhecido? Diga qual jogo é",
            color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 14.sp
        )
        Text(
            "Ex.: o recomp de Silksong → \"Hollow Knight Silksong\". Capa, logo e ícone vêm como de um jogo da loja.",
            color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp
        )
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PrismTextField(
                value = query,
                onValueChange = onQueryChange,
                label = null,
                placeholder = "Nome do jogo",
                leadingIcon = MIcons.Rounded.Search,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                modifier = Modifier.weight(1f)
            )
            GlassActionButton(
                icon = MIcons.Rounded.Search,
                label = if (busy) "Buscando…" else "Procurar",
                onClick = { if (!busy) onSearch() },
                selected = true
            )
        }
        if (searched && results.isEmpty() && !busy) {
            Text("Nada encontrado. Tente o nome em inglês, como na Steam.", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
        }
        results.forEach { m -> GameMatchRow(m, onClick = { onPick(m) }) }
    }
}

/** A result row that is still loading: same size as the real one, glass blocks with the reflection on. */
@Composable
private fun MatchRowSkeleton() {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .prismGlass(RoundedCornerShape(14.dp), Color(0x0FFFFFFF))
            .padding(6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        PrismSkeleton(Modifier.size(width = 92.dp, height = 35.dp), RoundedCornerShape(8.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            PrismSkeleton(Modifier.fillMaxWidth(0.6f).height(11.dp), CircleShape)
            PrismSkeleton(Modifier.fillMaxWidth(0.3f).height(8.dp), CircleShape)
        }
        PrismSkeleton(Modifier.size(width = 64.dp, height = 32.dp), CircleShape)
    }
}

@Composable
private fun GameMatchRow(match: GameMatch, applying: Boolean = false, dimmed: Boolean = false, onClick: () -> Unit) {
    val thumb by produceState<ImageBitmap?>(null, match.thumbUrl) {
        value = match.thumbUrl?.let { OnlineArtworkFetcher.loadThumb(it) }?.asImageBitmap()
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer { alpha = if (dimmed) 0.45f else 1f }
            .prismButton(onClick = { if (!applying && !dimmed) onClick() }, shape = RoundedCornerShape(14.dp), focusedScale = 1.02f)
            .prismShimmer(active = applying, highlight = Color(0x33FFFFFF))
            .padding(6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Box(
            modifier = Modifier
                .size(width = 92.dp, height = 35.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(PrismColors.SurfaceElevated)
                .prismShimmer(active = thumb == null && match.thumbUrl != null, highlight = Color(0x24FFFFFF)),
            contentAlignment = Alignment.Center
        ) {
            val t = thumb
            if (t != null) Image(t, null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            else Icon(MIcons.Rounded.SportsEsports, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(16.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(match.name, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            com.prismhub.app.ui.theme.PrismTagRow(
                listOfNotNull(
                    match.year?.toString(),
                    "Steam".takeIf { match.steamAppId != null },
                    "SteamGridDB".takeIf { match.steamGridDbId != null }
                ),
                modifier = Modifier.padding(top = 3.dp),
                fontSize = 8.sp
            )
        }
        UseButton(applying = applying, enabled = !dimmed, onClick = onClick)
    }
}

/**
 * "Usar" as a real button: solid white glass pill with an icon, a press squeeze, and while the
 * art downloads it turns into "Baixando" with live sparkles and a reflection sweeping across.
 */
@Composable
private fun UseButton(applying: Boolean, enabled: Boolean, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .height(34.dp)
            .prismButton(onClick = { if (enabled && !applying) onClick() }, shape = CircleShape, selected = true, focusedScale = 1.06f)
            .prismShimmer(active = applying, highlight = Color(0x66FFFFFF))
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        if (applying) {
            PrismSparkles(active = true, size = 14.dp, tint = PrismColors.PureBlack)
        } else {
            Icon(MIcons.Rounded.Download, null, tint = PrismColors.PureBlack, modifier = Modifier.size(16.dp))
        }
        Text(
            if (applying) "Baixando" else "Usar",
            color = PrismColors.PureBlack,
            fontFamily = PrismFonts.Outfit,
            fontWeight = FontWeight.Bold,
            fontSize = 13.sp,
            maxLines = 1
        )
    }
}

@Composable
private fun ModalFooter(
    canDelete: Boolean,
    onDelete: () -> Unit,
    onCancel: () -> Unit,
    onSave: () -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (canDelete) {
            // Two-step remove (works the same with touch and controller): first press arms, second confirms.
            var armed by remember { mutableStateOf(false) }
            LaunchedEffect(armed) {
                if (armed) {
                    delay(3500L)
                    armed = false
                }
            }
            Row(
                modifier = Modifier
                    .height(40.dp)
                    .prismButton(onClick = { if (armed) onDelete() else armed = true }, shape = CircleShape)
                    .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(MIcons.Rounded.DeleteOutline, null, tint = PrismColors.DangerRed, modifier = Modifier.size(16.dp))
                Text(
                    if (armed) "Confirmar remoção" else "Remover",
                    color = PrismColors.DangerRed,
                    fontFamily = PrismFonts.Inter,
                    fontWeight = if (armed) FontWeight.Bold else FontWeight.Medium,
                    fontSize = 12.sp
                )
            }
        }
        Spacer(Modifier.weight(1f))
        Box(
            modifier = Modifier
                .height(40.dp)
                .prismButton(onClick = onCancel, shape = CircleShape)
                .padding(horizontal = 18.dp),
            contentAlignment = Alignment.Center
        ) {
            Text("Cancelar", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 13.sp)
        }
        Box(
            modifier = Modifier
                .height(40.dp)
                .prismButton(onClick = onSave, shape = CircleShape, selected = true)
                .padding(horizontal = 22.dp),
            contentAlignment = Alignment.Center
        ) {
            Text("Salvar no PrismHub", color = PrismColors.PureBlack, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 13.sp)
        }
    }
}

@Composable
private fun ModalSectionLabel(text: String) {
    Text(
        text = text,
        color = PrismColors.MutedZinc,
        fontFamily = PrismFonts.JetBrainsMono,
        fontSize = 10.sp,
        letterSpacing = 0.8.sp
    )
}

/** Compact glass text field (44dp) without outline; focus shows the glass glow like buttons. */
@Composable
private fun PrismTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String?,
    placeholder: String,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    /** Shows a clear (x) button while there is text. */
    onClear: (() -> Unit)? = null
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(12.dp)
    // A clear ring while focused: "you are typing here", visible from across the room
    val ring by animateColorAsState(
        if (focused) Color(0xB3FFFFFF) else Color.Transparent,
        PrismGlass.invertTween(),
        label = "FieldRing"
    )
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (label != null) ModalSectionLabel(label.uppercase())
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = true,
            interactionSource = interaction,
            keyboardOptions = keyboardOptions,
            keyboardActions = keyboardActions,
            textStyle = TextStyle(color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp),
            cursorBrush = SolidColor(PrismColors.PureWhite),
            modifier = Modifier
                .fillMaxWidth()
                .height(44.dp)
                .then(
                    if (focused) {
                        Modifier.shadow(PrismGlass.FocusGlow, shape, clip = false, ambientColor = Color.White, spotColor = Color.White)
                    } else {
                        Modifier
                    }
                )
                .prismGlass(shape, if (focused) PrismGlass.Focused else PrismGlass.Idle)
                .border(1.5.dp, ring, shape),
            decorationBox = { inner ->
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(horizontal = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    if (leadingIcon != null) {
                        Icon(leadingIcon, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(16.dp))
                    }
                    Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                        if (value.isEmpty()) {
                            Text(placeholder, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        inner()
                    }
                    if (onClear != null && value.isNotEmpty()) {
                        Box(
                            modifier = Modifier
                                .size(24.dp)
                                .clip(CircleShape)
                                .background(Color(0x26FFFFFF))
                                .clickable(onClick = onClear),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(MIcons.Rounded.Close, "Limpar", tint = PrismColors.PureWhite, modifier = Modifier.size(14.dp))
                        }
                    }
                }
            }
        )
    }
}

@Composable
private fun GlassActionButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false
) {
    Row(
        modifier = modifier
            .height(44.dp)
            .prismButton(onClick = onClick, shape = RoundedCornerShape(12.dp), selected = selected, focusedScale = 1.04f, invertOnFocus = true)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(7.dp, Alignment.CenterHorizontally)
    ) {
        Icon(icon, null, tint = PrismGlass.contentColor(selected), modifier = Modifier.size(16.dp))
        Text(
            text = label,
            color = PrismGlass.contentColor(selected),
            fontFamily = PrismFonts.Inter,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
private fun SourceTile(
    icon: ImageVector,
    title: String,
    subtitle: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    Column(
        modifier = modifier
            .prismButton(onClick = onClick, shape = RoundedCornerShape(16.dp), focusedScale = 1.03f)
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Box(
            modifier = Modifier
                .size(36.dp)
                .clip(RoundedCornerShape(10.dp))
                .background(PrismColors.PureWhite),
            contentAlignment = Alignment.Center
        ) {
            Icon(icon, null, tint = PrismColors.PureBlack, modifier = Modifier.size(20.dp))
        }
        Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
        Text(subtitle, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp, maxLines = 2)
    }
}

@Composable
private fun ArtworkSlotButton(
    title: String,
    hint: String,
    thumbnail: ImageBitmap?,
    fit: Boolean,
    hasValue: Boolean,
    onPick: () -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier
) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(84.dp)
                .prismButton(onClick = onPick, shape = RoundedCornerShape(14.dp), focusedScale = 1.04f)
                .then(if (fit && thumbnail != null) Modifier.background(Color(0xCC1A1A1F)) else Modifier),
            contentAlignment = Alignment.Center
        ) {
            if (thumbnail != null) {
                Image(
                    bitmap = thumbnail,
                    contentDescription = title,
                    contentScale = if (fit) ContentScale.Fit else ContentScale.Crop,
                    modifier = Modifier.fillMaxSize().padding(if (fit) 8.dp else 0.dp)
                )
            } else {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Icon(MIcons.Rounded.Image, null, tint = PrismColors.PureWhite, modifier = Modifier.size(20.dp))
                    Text(hint, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp, maxLines = 1)
                }
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 11.sp, fontWeight = FontWeight.Medium)
            Box(
                modifier = Modifier
                    .height(26.dp)
                    .prismButton(onClick = if (hasValue) onClear else onPick, shape = CircleShape, focusedScale = 1.04f)
                    .padding(horizontal = 10.dp),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = if (hasValue) "Limpar" else "Escolher",
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 10.sp
                )
            }
        }
    }
}

@Composable
private fun SelectableChipPill(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    accent: Color? = null,
    leading: (@Composable () -> Unit)? = null
) {
    // Platform chips use the platform's own colour when selected (Switch red, PlayStation blue…);
    // the rest use the white "selected" glass.
    val whiteSelected = selected && accent == null
    Row(
        modifier = Modifier
            .height(34.dp)
            .prismButton(onClick = onClick, shape = CircleShape, selected = whiteSelected)
            .then(if (selected && accent != null) Modifier.background(accent.copy(alpha = 0.45f)) else Modifier)
            .padding(start = if (leading != null) 6.dp else 14.dp, end = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        leading?.invoke()
        Text(
            text = label,
            color = PrismGlass.contentColor(whiteSelected),
            fontFamily = PrismFonts.Inter,
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1
        )
    }
}
