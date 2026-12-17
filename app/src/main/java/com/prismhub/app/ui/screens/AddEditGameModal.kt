package com.prismhub.app.ui.screens

import android.content.Intent
import android.view.KeyEvent as AndroidKeyEvent
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import com.prismhub.app.input.ControllerNavigationMath
import androidx.compose.runtime.CompositionLocalProvider
import com.prismhub.app.ui.components.ArtworkHooks
import com.prismhub.app.ui.components.LocalArtworkHooks
import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.theme.PrismGlass
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismGlass
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Android
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.ApkArchiveInspector
import com.prismhub.app.data.ArtworkStorage
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.data.HubRepository
import com.prismhub.app.data.LaunchableAppCandidate
import com.prismhub.app.data.OnlineArtworkFetcher
import com.prismhub.app.data.PrismArtworkCache
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.components.PrismGameCard
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.frostedChrome
import androidx.compose.foundation.background
import androidx.compose.ui.draw.clip
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.UUID

@Composable
fun AddEditGameModal(
    initialEntry: HubEntry?,
    defaultSection: HubSection,
    defaultConsole: ConsolePlatform?,
    installedEmulators: List<HubEntry>,
    isLandscape: Boolean,
    controllerActive: Boolean,
    onDismiss: () -> Unit,
    onSave: (HubEntry) -> Unit,
    onDelete: ((HubEntry) -> Unit)? = null,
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
            initialEntry?.section ?: if (defaultSection == HubSection.CONSOLES) HubSection.CONSOLES else HubSection.GAMES
        )
    }
    var sourceOrigin by remember(initialEntry) {
        mutableStateOf(
            initialEntry?.sourceOrigin
                ?: if (defaultConsole != null) SourceOrigin.CONSOLE_GAME else SourceOrigin.RECOMP_PORT_APK
        )
    }
    var consolePlatform by remember(initialEntry) { mutableStateOf(initialEntry?.consolePlatform ?: defaultConsole) }
    var targetEmulatorPkg by remember(initialEntry) { mutableStateOf(initialEntry?.targetEmulatorPackage ?: "") }
    var customBgPath by remember(initialEntry) { mutableStateOf(initialEntry?.customBackgroundPath) }
    var customLogoPath by remember(initialEntry) { mutableStateOf(initialEntry?.customLogoPath) }
    var customIconPath by remember(initialEntry) { mutableStateOf(initialEntry?.customIconPath) }
    var logoScale by remember(initialEntry) { mutableFloatStateOf(initialEntry?.logoScale ?: 1.0f) }
    var isFavorite by remember(initialEntry) { mutableStateOf(initialEntry?.isFavorite ?: false) }
    var isInstalled by remember(initialEntry) { mutableStateOf(initialEntry?.isInstalled ?: false) }
    var previewMode by remember { mutableStateOf(HubLayoutMode.CAROUSEL) }
    // Editing usually starts from "Arte Steam" (X); adding starts from picking the APK / installed app.
    var activeTab by remember(initialEntry) { mutableStateOf(if (isEditing) ModalTab.ART else ModalTab.SOURCE) }
    var statusNote by remember { mutableStateOf<String?>(null) }
    var fetchingArt by remember { mutableStateOf(false) }
    // Files written by this editor session (picked or downloaded); unused ones are discarded on close.
    val createdFiles = remember { mutableListOf<String>() }
    fun track(path: String?): String? = path?.also { if (it !in createdFiles) createdFiles += it }

    var showInstalledPicker by remember { mutableStateOf(false) }
    var installedCandidates by remember { mutableStateOf<List<LaunchableAppCandidate>>(emptyList()) }
    var candidateFilter by remember { mutableStateOf("") }

    LaunchedEffect(showInstalledPicker) {
        if (showInstalledPicker && installedCandidates.isEmpty()) {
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
                "APK reconhecido (${res.packageName}) · Já instalado"
            } else {
                "APK reconhecido (${res.packageName}) · Pronto para instalar"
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
                OnlineArtworkFetcher.fetchForEntry(ctx, draftForFetch, forceRefresh = true)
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
        consolePlatform, customBgPath, customLogoPath, customIconPath, logoScale, isFavorite, isInstalled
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
            isDemoSeed = false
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
            }
            forward != null
        }
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth(if (isLandscape) 0.96f else 1f)
                .widthIn(max = 1180.dp)
                .fillMaxHeight(if (isLandscape) 0.96f else 0.94f)
                .frostedChrome(shape = RoundedCornerShape(24.dp), elevation = 24.dp, borderColor = Color.Transparent)
                .padding(horizontal = 18.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            ModalHeader(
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
                    ModalTabSelector(active = activeTab, onSelect = { activeTab = it }, activeFocus = tabFocus)
                    Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
                        when (activeTab) {
                            ModalTab.SOURCE -> SourceTab(
                                apkPathOrUri = apkPathOrUri,
                                onApkPathChange = { apkPathOrUri = it },
                                onPickApk = pickApk,
                                onInspectPath = { inspectApkPath(apkPathOrUri) },
                                packageName = packageName,
                                isInstalled = isInstalled,
                                statusNote = statusNote,
                                showInstalledPicker = showInstalledPicker,
                                onToggleInstalledPicker = { showInstalledPicker = !showInstalledPicker },
                                installedCandidates = installedCandidates,
                                candidateFilter = candidateFilter,
                                onCandidateFilterChange = { candidateFilter = it },
                                onSelectCandidate = { cand ->
                                    packageName = cand.packageName
                                    if (title.isBlank()) title = cand.label
                                    isInstalled = true
                                    sourceOrigin = if (cand.isOfficialStore) SourceOrigin.OFFICIAL_STORE else SourceOrigin.RECOMP_PORT_APK
                                    showInstalledPicker = false
                                    statusNote = "App vinculado: ${cand.label}"
                                }
                            )
                            ModalTab.GAME -> GameTab(
                                title = title,
                                onTitleChange = { title = it },
                                section = section,
                                onSectionChange = { section = it },
                                consolePlatform = consolePlatform,
                                onConsoleChange = { consolePlatform = it },
                                installedEmulators = installedEmulators,
                                targetEmulatorPkg = targetEmulatorPkg,
                                onEmulatorChange = { targetEmulatorPkg = it },
                                romOrLaunchUri = romOrLaunchUri,
                                onRomUriChange = { romOrLaunchUri = it },
                                onPickRom = { romPicker.launch(arrayOf("*/*")) }
                            )
                            ModalTab.ART -> ArtTab(
                                title = title,
                                onTitleChange = { title = it },
                                customBgPath = customBgPath,
                                customLogoPath = customLogoPath,
                                customIconPath = customIconPath,
                                onPickBg = pickBg,
                                onClearBg = { customBgPath = null },
                                onPickLogo = pickLogo,
                                onClearLogo = { customLogoPath = null },
                                onPickIcon = pickIcon,
                                onClearIcon = { customIconPath = null },
                                onFetchOnlineArtwork = ::fetchOnlineArtworkForDraft,
                                statusNote = statusNote
                            )
                        }
                    }
                }
            }

            if (isLandscape) {
                Row(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(18.dp)
                ) {
                    previewRail(Modifier.weight(0.34f).fillMaxHeight())
                    editorPane(Modifier.weight(0.66f).fillMaxHeight())
                }
            } else {
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    previewRail(Modifier.fillMaxWidth().weight(0.38f))
                    editorPane(Modifier.fillMaxWidth().weight(0.62f))
                }
            }

            ModalFooter(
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
}

private enum class ModalTab(val label: String) {
    SOURCE("APK / App"),
    GAME("Jogo"),
    ART("Arte Steam")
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
                text = "APK ou app instalado · dados do jogo · arte estilo Steam",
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
                        focusedScale = 1.03f
                    ),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = tab.label,
                    color = PrismGlass.contentColor(selected),
                    fontFamily = PrismFonts.Inter,
                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                    fontSize = 12.sp,
                    maxLines = 1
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
    val previewHooks = remember(entry.id, fetchingArt) {
        ArtworkHooks(request = {}, fetchingIds = if (fetchingArt) setOf(entry.id) else emptySet())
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
            ModalSectionLabel("PRÉVIA")
            Box(
                modifier = Modifier
                    .height(28.dp)
                    .prismButton(onClick = onTogglePreviewMode, shape = CircleShape)
                    .padding(horizontal = 12.dp),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = if (previewMode == HubLayoutMode.GRID) "Grade · ver Carrossel" else "Carrossel · ver Grade",
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Medium
                )
            }
        }

        // Square card that always fits the rail (limited by height on short landscape screens)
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
                    isFocused = true,
                    cornerDp = 8.dp,
                    modifier = Modifier.aspectRatio(1f, matchHeightConstraintsFirst = true)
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

@Composable
private fun SourceTab(
    apkPathOrUri: String,
    onApkPathChange: (String) -> Unit,
    onPickApk: () -> Unit,
    onInspectPath: () -> Unit,
    packageName: String,
    isInstalled: Boolean,
    statusNote: String?,
    showInstalledPicker: Boolean,
    onToggleInstalledPicker: () -> Unit,
    installedCandidates: List<LaunchableAppCandidate>,
    candidateFilter: String,
    onCandidateFilterChange: (String) -> Unit,
    onSelectCandidate: (LaunchableAppCandidate) -> Unit
) {
    Column(
        modifier = Modifier.fillMaxSize(),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.Bottom
        ) {
            PrismTextField(
                value = apkPathOrUri,
                onValueChange = onApkPathChange,
                label = "Caminho do APK (recomp / port)",
                placeholder = "/storage/emulated/0/Games/port.apk ou content://...",
                modifier = Modifier.weight(1f)
            )
            GlassActionButton(icon = MIcons.Rounded.Search, label = "Ler", onClick = onInspectPath)
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            GlassActionButton(
                icon = MIcons.Rounded.FolderOpen,
                label = "Selecionar .APK",
                onClick = onPickApk,
                modifier = Modifier.weight(1f)
            )
            GlassActionButton(
                icon = MIcons.Rounded.Android,
                label = if (showInstalledPicker) "Fechar lista de apps" else "Usar app instalado",
                onClick = onToggleInstalledPicker,
                selected = showInstalledPicker,
                modifier = Modifier.weight(1f)
            )
        }

        val linked = when {
            !statusNote.isNullOrBlank() -> statusNote
            packageName.isNotBlank() -> "Vinculado: $packageName" + if (isInstalled) " · instalado" else " · não instalado"
            else -> null
        }
        if (linked != null) {
            Text(
                text = linked,
                color = PrismColors.SubtleLight,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 10.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis
            )
        }

        if (showInstalledPicker) {
            PrismTextField(
                value = candidateFilter,
                onValueChange = onCandidateFilterChange,
                label = null,
                placeholder = "Filtrar apps / ports instalados..."
            )
            val filtered = remember(installedCandidates, candidateFilter) {
                installedCandidates.filter {
                    candidateFilter.isBlank() ||
                        it.label.contains(candidateFilter, ignoreCase = true) ||
                        it.packageName.contains(candidateFilter, ignoreCase = true)
                }
            }
            if (installedCandidates.isEmpty()) {
                Text("Carregando apps instalados...", color = PrismColors.MutedZinc, fontSize = 11.sp)
            }
            LazyVerticalGrid(
                columns = GridCells.Adaptive(minSize = 220.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
            ) {
                items(filtered, key = { it.packageName }) { cand ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .prismButton(onClick = { onSelectCandidate(cand) }, shape = RoundedCornerShape(12.dp), focusedScale = 1.03f)
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(cand.label, color = PrismColors.PureWhite, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(cand.packageName, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Text(
                            text = if (cand.isOfficialStore) "LOJA" else "SIDELOAD",
                            color = PrismColors.SubtleLight,
                            fontFamily = PrismFonts.JetBrainsMono,
                            fontSize = 9.sp
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun GameTab(
    title: String,
    onTitleChange: (String) -> Unit,
    section: HubSection,
    onSectionChange: (HubSection) -> Unit,
    consolePlatform: ConsolePlatform?,
    onConsoleChange: (ConsolePlatform?) -> Unit,
    installedEmulators: List<HubEntry>,
    targetEmulatorPkg: String,
    onEmulatorChange: (String) -> Unit,
    romOrLaunchUri: String,
    onRomUriChange: (String) -> Unit,
    onPickRom: () -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        PrismTextField(
            value = title,
            onValueChange = onTitleChange,
            label = "Nome do jogo / app",
            placeholder = "Ex: Zelda 64 Recompiled"
        )

        ModalSectionLabel("SEÇÃO DO HUB")
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            HubSection.entries.forEach { sec ->
                SelectableChipPill(label = sec.label, selected = section == sec, onClick = { onSectionChange(sec) })
            }
        }

        ModalSectionLabel("CONSOLE")
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            SelectableChipPill(label = "Nenhum", selected = consolePlatform == null, onClick = { onConsoleChange(null) })
            ConsolePlatform.entries.forEach { plat ->
                SelectableChipPill(label = plat.shortCode, selected = consolePlatform == plat, onClick = { onConsoleChange(plat) })
            }
        }

        if (consolePlatform != null) {
            val matchingEmus = installedEmulators.filter { it.consolePlatform == consolePlatform && !it.packageName.isNullOrBlank() }
            if (matchingEmus.isNotEmpty()) {
                ModalSectionLabel("EMULADOR VINCULADO")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    matchingEmus.forEach { emu ->
                        val pkg = emu.packageName ?: ""
                        SelectableChipPill(
                            label = emu.title,
                            selected = targetEmulatorPkg == pkg,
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
                    label = "ROM / atalho URI (opcional)",
                    placeholder = "Selecione a ROM (recomendado) ou cole um URI",
                    modifier = Modifier.weight(1f)
                )
                GlassActionButton(icon = MIcons.Rounded.FolderOpen, label = "Selecionar ROM", onClick = onPickRom)
            }
        }
    }
}

@Composable
private fun ArtTab(
    title: String,
    onTitleChange: (String) -> Unit,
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
    statusNote: String?
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)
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
                modifier = Modifier.weight(1f)
            )
            GlassActionButton(
                icon = MIcons.Rounded.AutoAwesome,
                label = "Buscar capa & logo",
                onClick = onFetchOnlineArtwork,
                selected = true
            )
        }
        if (!statusNote.isNullOrBlank()) {
            Text(
                text = statusNote,
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Inter,
                fontSize = 12.sp,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(Color(0x1FFFFFFF))
                    .padding(horizontal = 12.dp, vertical = 8.dp)
            )
        }

        ModalSectionLabel("ARTE MANUAL")
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            ArtworkSlot("Fundo Hero", "Imagem larga", !customBgPath.isNullOrBlank(), onPickBg, onClearBg, Modifier.weight(1f))
            ArtworkSlot("Logo PNG", "Fundo transparente", !customLogoPath.isNullOrBlank(), onPickLogo, onClearLogo, Modifier.weight(1f))
            ArtworkSlot("Ícone", "Usado na grade", !customIconPath.isNullOrBlank(), onPickIcon, onClearIcon, Modifier.weight(1f))
        }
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
        fontSize = 10.sp
    )
}

/** Compact glass text field (44dp) without outline; focus shows the glass glow like buttons. */
@Composable
private fun PrismTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String?,
    placeholder: String,
    modifier: Modifier = Modifier
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(12.dp)
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (label != null) ModalSectionLabel(label.uppercase())
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = true,
            interactionSource = interaction,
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
                .prismGlass(shape, if (focused) PrismGlass.Focused else PrismGlass.Idle),
            decorationBox = { inner ->
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(horizontal = 14.dp),
                    contentAlignment = Alignment.CenterStart
                ) {
                    if (value.isEmpty()) {
                        Text(placeholder, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    inner()
                }
            }
        )
    }
}

@Composable
private fun GlassActionButton(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false
) {
    Row(
        modifier = modifier
            .height(44.dp)
            .prismButton(onClick = onClick, shape = RoundedCornerShape(12.dp), selected = selected, focusedScale = 1.04f)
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
private fun ArtworkSlot(
    title: String,
    hint: String,
    hasValue: Boolean,
    onPick: () -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier
) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .height(84.dp)
                .prismButton(onClick = onPick, shape = RoundedCornerShape(14.dp), selected = hasValue, focusedScale = 1.04f)
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Icon(
                imageVector = if (hasValue) MIcons.Rounded.Layers else MIcons.Rounded.Image,
                contentDescription = null,
                tint = PrismGlass.contentColor(hasValue),
                modifier = Modifier.size(20.dp)
            )
            Text(title, color = PrismGlass.contentColor(hasValue), fontFamily = PrismFonts.Inter, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            Text(
                text = if (hasValue) "Definido · trocar" else hint,
                color = if (hasValue) Color(0x99000000) else PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 9.sp,
                maxLines = 1
            )
        }
        if (hasValue) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(30.dp)
                    .prismButton(onClick = onClear, shape = CircleShape, focusedScale = 1.04f),
                contentAlignment = Alignment.Center
            ) {
                Text("Limpar", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
            }
        }
    }
}

@Composable
private fun SelectableChipPill(
    label: String,
    selected: Boolean,
    onClick: () -> Unit
) {
    Box(
        modifier = Modifier
            .height(34.dp)
            .prismButton(onClick = onClick, shape = CircleShape, selected = selected)
            .padding(horizontal = 14.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(
            text = label,
            color = PrismGlass.contentColor(selected),
            fontFamily = PrismFonts.Inter,
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1
        )
    }
}
