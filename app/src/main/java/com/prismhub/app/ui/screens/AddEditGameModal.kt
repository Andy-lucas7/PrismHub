package com.prismhub.app.ui.screens

import com.prismhub.app.ui.components.PrismDialog
import com.prismhub.app.ui.theme.prismClickable
import com.prismhub.app.ui.theme.prismFocusHighlight
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester

import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.ViewCarousel
import androidx.compose.runtime.collectAsState
import com.prismhub.app.data.GameMatch
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.material.icons.rounded.SportsEsports
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Android
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.foundation.Image
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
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
import com.prismhub.app.ui.components.InstalledAppPickerDialog
import com.prismhub.app.ui.components.AppIcon
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.components.accent
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.frostedChrome
import kotlinx.coroutines.Dispatchers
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
    controllerActive: Boolean = false,
    onDismiss: () -> Unit,
    onSave: (HubEntry) -> Unit,
    onDelete: ((HubEntry) -> Unit)? = null,
    libraryPackages: Set<String> = emptySet()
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
    var targetEmulatorPkg by remember(initialEntry) { mutableStateOf(initialEntry?.targetEmulatorPackage ?: "") }
    var customBgPath by remember(initialEntry) { mutableStateOf(initialEntry?.customBackgroundPath) }
    var customLogoPath by remember(initialEntry) { mutableStateOf(initialEntry?.customLogoPath) }
    var customIconPath by remember(initialEntry) { mutableStateOf(initialEntry?.customIconPath) }
    var logoScale by remember(initialEntry) { mutableFloatStateOf(initialEntry?.logoScale ?: 1.0f) }
    var isFavorite by remember(initialEntry) { mutableStateOf(initialEntry?.isFavorite ?: false) }
    var isInstalled by remember(initialEntry) { mutableStateOf(initialEntry?.isInstalled ?: false) }
    var previewMode by remember { mutableStateOf(HubLayoutMode.CAROUSEL) }
    var statusNote by remember { mutableStateOf<String?>(null) }

    // "Which game is this?" lookup
    val sgdbKey by HubRepository.steamGridDbKeyFlow(ctx).collectAsState(initial = "")
    var lookupQuery by remember(initialEntry) { mutableStateOf("") }
    var lookupResults by remember { mutableStateOf<List<GameMatch>>(emptyList()) }
    var lookupBusy by remember { mutableStateOf(false) }
    var lookupSearched by remember { mutableStateOf(false) }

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
                val savedIcon = ArtworkStorage.saveExtractedIconBitmap(ctx, draftId, res.iconBitmap)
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
        scope.launch {
            statusNote = "Buscando capa e logo PNG na Steam / Play Store..."
            val draftForFetch = HubEntry(
                id = draftId,
                title = cleanTitle,
                packageName = packageName.ifBlank { null },
                section = section,
                sourceOrigin = sourceOrigin,
                consolePlatform = consolePlatform
            )
            val fetched = OnlineArtworkFetcher.fetchForEntry(ctx, draftForFetch, forceRefresh = true, steamGridDbKey = sgdbKey)
            if (!fetched.backgroundPath.isNullOrBlank()) customBgPath = fetched.backgroundPath
            if (!fetched.logoPath.isNullOrBlank()) customLogoPath = fetched.logoPath
            statusNote = when {
                !fetched.backgroundPath.isNullOrBlank() && !fetched.logoPath.isNullOrBlank() ->
                    "Capa Hero e Logo transparente baixados!"
                !fetched.backgroundPath.isNullOrBlank() ->
                    "Capa Hero baixada! Adicione uma Logo PNG se desejar."
                !fetched.logoPath.isNullOrBlank() ->
                    "Logo transparente baixada!"
                else ->
                    "Nenhuma capa encontrada automaticamente para \"$cleanTitle\"."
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
        scope.launch {
            statusNote = "Baixando capa, logo e ícone de ${match.name}…"
            lookupResults = emptyList()
            lookupSearched = false
            title = match.name
            val applied = OnlineArtworkFetcher.applyGameMatch(ctx, draftId, match, sgdbKey)
            applied.backgroundPath?.let { customBgPath = it }
            applied.logoPath?.let { customLogoPath = it }
            applied.iconPath?.let { customIconPath = it }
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
                val saved = ArtworkStorage.saveBackgroundFromUri(ctx, draftId, uri)
                if (saved != null) customBgPath = saved
            }
        }
    }

    val logoPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val saved = ArtworkStorage.saveLogoFromUri(ctx, draftId, uri)
                if (saved != null) customLogoPath = saved
            }
        }
    }

    val iconPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val saved = ArtworkStorage.saveIconFromUri(ctx, draftId, uri)
                if (saved != null) customIconPath = saved
            }
        }
    }

    val previewEntry = remember(
        draftId, title, packageName, apkPathOrUri, romOrLaunchUri, targetEmulatorPkg, section, sourceOrigin,
        consolePlatform, customBgPath, customLogoPath, customIconPath, logoScale, isFavorite, isInstalled
    ) {
        HubEntry(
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
            logoVerticalBias = initialEntry?.logoVerticalBias ?: 0.78f,
            isInstalled = isInstalled,
            isFavorite = isFavorite,
            isDemoSeed = false,
            lastPlayedEpochMs = initialEntry?.lastPlayedEpochMs ?: 0L,
            launchCount = initialEntry?.launchCount ?: 0
        )
    }

    var previewArtwork by remember { mutableStateOf<EntryArtworkBundle?>(null) }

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

    @Composable
    fun FormFields() {
        ModalFormFields(
            title = title,
            onTitleChange = { title = it },
            packageName = packageName,
            isInstalled = isInstalled,
            sourceOrigin = sourceOrigin,
            apkPathOrUri = apkPathOrUri,
            onApkPathChange = { apkPathOrUri = it },
            onPickApk = { apkPicker.launch(arrayOf("application/vnd.android.package-archive", "*/*")) },
            onInspectPath = { inspectApkPath(apkPathOrUri) },
            onOpenInstalledPicker = { showInstalledPicker = true },
            onUnlinkApp = {
                packageName = ""
                isInstalled = false
            },
            section = section,
            onSectionChange = { section = it },
            consolePlatform = consolePlatform,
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
            artwork = previewArtwork,
            customBgPath = customBgPath,
            customLogoPath = customLogoPath,
            customIconPath = customIconPath,
            onPickBg = { bgPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            onClearBg = { customBgPath = null },
            onPickLogo = { logoPicker.launch(arrayOf("image/png", "image/webp", "image/*")) },
            onClearLogo = { customLogoPath = null },
            onPickIcon = { iconPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            onClearIcon = { customIconPath = null },
            onFetchOnlineArtwork = ::fetchOnlineArtworkForDraft,
            statusNote = statusNote,
            identify = {
                GameLookupField(
                    query = lookupQuery,
                    onQueryChange = { lookupQuery = it },
                    onSearch = ::runLookup,
                    busy = lookupBusy,
                    searched = lookupSearched,
                    results = lookupResults,
                    onPick = ::pickMatch
                )
            },
            artExtra = {
                if (isLandscape && !customLogoPath.isNullOrBlank()) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text("Tamanho da logo", color = PrismColors.MutedZinc, fontSize = 11.sp)
                        Slider(
                            value = logoScale,
                            onValueChange = { logoScale = it },
                            valueRange = 0.6f..1.5f,
                            colors = SliderDefaults.colors(
                                thumbColor = PrismColors.PureWhite,
                                activeTrackColor = PrismColors.PureWhite,
                                inactiveTrackColor = PrismColors.TrackZinc
                            ),
                            modifier = Modifier.weight(1f)
                        )
                        Text("${(logoScale * 100).toInt()}%", color = PrismColors.PureWhite, fontFamily = PrismFonts.JetBrainsMono, fontSize = 11.sp)
                    }
                }
            }
        )
    }
    LaunchedEffect(previewEntry) {
        previewArtwork = PrismArtworkCache.loadOrGenerate(ctx, previewEntry)
    }

    val closeFocus = remember { FocusRequester() }
    PrismDialog(onDismiss = onDismiss, controllerActive = controllerActive, initialFocus = closeFocus) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = if (isLandscape) 16.dp else 12.dp, vertical = 8.dp),
            contentAlignment = Alignment.Center
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth(if (isLandscape) 0.97f else 1f)
                    .fillMaxHeight(if (isLandscape) 0.98f else 0.95f)
                    .frostedChrome(shape = PrismShapes.Card, dense = true, elevation = 24.dp, borderColor = Color.Transparent)
                    .padding(horizontal = 20.dp, vertical = 14.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                // Header
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column {
                        Text(
                            text = if (isEditing) "Editar jogo" else "Adicionar jogo",
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = 18.sp
                        )
                        Text(
                            text = "Identifique o jogo, ajuste a arte e diga como ele abre",
                            color = PrismColors.MutedZinc,
                            fontFamily = PrismFonts.Inter,
                            fontSize = 11.sp
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier
                                .size(34.dp)
                                .prismClickable(shape = CircleShape) { isFavorite = !isFavorite }
                                .background(Color(0x22FFFFFF)),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(
                                imageVector = if (isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                                contentDescription = "Favorito",
                                tint = PrismColors.PureWhite,
                                modifier = Modifier.size(18.dp)
                            )
                        }
                        Box(
                            modifier = Modifier
                                .size(34.dp)
                                .focusRequester(closeFocus)
                                .prismClickable(shape = CircleShape, onClick = onDismiss)
                                .background(Color(0x22FFFFFF)),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(MIcons.Rounded.Close, "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
                        }
                    }
                }

                // Body (2 columns in landscape, single scrollable column in portrait)
                if (isLandscape) {
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(16.dp)
                    ) {
                        Column(
                            modifier = Modifier
                                .weight(0.42f)
                                .fillMaxHeight(),
                            verticalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            SteamLivePreviewPanel(
                                entry = previewEntry,
                                artwork = previewArtwork,
                                previewMode = previewMode,
                                onTogglePreviewMode = {
                                    previewMode = if (previewMode == HubLayoutMode.GRID) HubLayoutMode.CAROUSEL else HubLayoutMode.GRID
                                },
                                logoScale = logoScale,
                                onLogoScaleChange = { logoScale = it },
                                hasLogo = !customLogoPath.isNullOrBlank(),
                                fillHeight = true
                            )
                        }
                        Column(
                            modifier = Modifier
                                .weight(0.58f)
                                .fillMaxHeight()
                                .verticalScroll(rememberScrollState()),
                            verticalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            FormFields()
                        }
                    }
                } else {
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth()
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        SteamLivePreviewPanel(
                            entry = previewEntry,
                            artwork = previewArtwork,
                            previewMode = previewMode,
                            onTogglePreviewMode = {
                                previewMode = if (previewMode == HubLayoutMode.GRID) HubLayoutMode.CAROUSEL else HubLayoutMode.GRID
                            },
                            logoScale = logoScale,
                            onLogoScaleChange = { logoScale = it },
                            hasLogo = !customLogoPath.isNullOrBlank()
                        )
                        FormFields()
                    }
                }

                // Footer Actions
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    if (initialEntry != null && onDelete != null) {
                        val delInter = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
                        TextButton(
                            onClick = { onDelete(initialEntry) },
                            interactionSource = delInter,
                            modifier = Modifier.prismFocusHighlight(delInter, CircleShape)
                        ) {
                            Icon(MIcons.Rounded.DeleteOutline, null, tint = PrismColors.DangerRed, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Remover", color = PrismColors.DangerRed, fontSize = 12.sp)
                        }
                    } else {
                        Spacer(Modifier.width(1.dp))
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        val cancelInter = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
                        TextButton(
                            onClick = onDismiss,
                            interactionSource = cancelInter,
                            modifier = Modifier.prismFocusHighlight(cancelInter, CircleShape)
                        ) {
                            Text("Cancelar", color = PrismColors.MutedZinc, fontSize = 13.sp)
                        }
                        val saveInter = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
                        Button(
                            onClick = { onSave(previewEntry) },
                            interactionSource = saveInter,
                            modifier = Modifier.prismFocusHighlight(saveInter, CircleShape),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = PrismColors.PureWhite,
                                contentColor = PrismColors.PureBlack
                            ),
                            shape = CircleShape,
                            contentPadding = PaddingValues(horizontal = 20.dp, vertical = 10.dp)
                        ) {
                            Text("Salvar no PrismHub", fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 13.sp)
                        }
                    }
                }
            }
        }
    }

    if (showInstalledPicker) {
        InstalledAppPickerDialog(
            candidates = installedCandidates,
            alreadyInLibrary = libraryPackages,
            onPick = ::linkInstalledApp,
            onDismiss = { showInstalledPicker = false }
        )
    }
}

@Composable
private fun SteamLivePreviewPanel(
    entry: HubEntry,
    artwork: EntryArtworkBundle?,
    previewMode: HubLayoutMode,
    onTogglePreviewMode: () -> Unit,
    logoScale: Float,
    onLogoScaleChange: (Float) -> Unit,
    hasLogo: Boolean,
    fillHeight: Boolean = false
) {
    Column(
        modifier = if (fillHeight) Modifier.fillMaxSize() else Modifier,
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        if (!fillHeight) Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = if (previewMode == HubLayoutMode.GRID) "PRÉVIA · GRADE" else "PRÉVIA · CARROSSEL",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 10.sp
            )
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(Color(0x26FFFFFF))
                    .clickable(onClick = onTogglePreviewMode)
                    .padding(horizontal = 10.dp, vertical = 4.dp)
            ) {
                Text(
                    text = if (previewMode == HubLayoutMode.GRID) "Ver Carrossel" else "Ver Grade",
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Medium
                )
            }
        }

        // Same proportions as the real hub: carousel card 4:5, grid tile 1:1
        val ratio = if (previewMode == HubLayoutMode.GRID) 1f else 0.8f
        Box(
            modifier = if (fillHeight) Modifier.fillMaxWidth().weight(1f) else Modifier.fillMaxWidth(),
            contentAlignment = Alignment.Center
        ) {
            PrismGameCard(
                entry = entry,
                artwork = artwork,
                layoutMode = previewMode,
                isFocused = false,
                cornerDp = if (previewMode == HubLayoutMode.GRID) PrismShapes.TileRadius else PrismShapes.CardRadius,
                // Landscape: as tall as the space allows, never spilling over the header or slider
                modifier = if (fillHeight) Modifier.fillMaxHeight().aspectRatio(ratio, matchHeightConstraintsFirst = true)
                else Modifier
                    .fillMaxWidth(if (previewMode == HubLayoutMode.GRID) 0.58f else 0.62f)
                    .aspectRatio(ratio)
            )
            if (fillHeight) {
                Box(
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .size(32.dp)
                        .clip(CircleShape)
                        .background(Color(0x33FFFFFF))
                        .clickable(onClick = onTogglePreviewMode),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        if (previewMode == HubLayoutMode.GRID) MIcons.Rounded.ViewCarousel else MIcons.Rounded.GridView,
                        contentDescription = if (previewMode == HubLayoutMode.GRID) "Ver prévia em carrossel" else "Ver prévia em grade",
                        tint = PrismColors.PureWhite, modifier = Modifier.size(16.dp)
                    )
                }
            }
        }

        if (hasLogo && !fillHeight) {
            Column {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text("Escala da Logo", color = PrismColors.MutedZinc, fontSize = 11.sp)
                    Text("${(logoScale * 100).toInt()}%", color = PrismColors.PureWhite, fontFamily = PrismFonts.JetBrainsMono, fontSize = 11.sp)
                }
                Slider(
                    value = logoScale,
                    onValueChange = onLogoScaleChange,
                    valueRange = 0.6f..1.5f,
                    colors = SliderDefaults.colors(
                        thumbColor = PrismColors.PureWhite,
                        activeTrackColor = PrismColors.PureWhite,
                        inactiveTrackColor = PrismColors.TrackZinc
                    )
                )
            }
        }
    }
}

@Composable
private fun ModalFormFields(
    title: String,
    onTitleChange: (String) -> Unit,
    packageName: String,
    isInstalled: Boolean,
    sourceOrigin: SourceOrigin,
    apkPathOrUri: String,
    onApkPathChange: (String) -> Unit,
    onPickApk: () -> Unit,
    onInspectPath: () -> Unit,
    onOpenInstalledPicker: () -> Unit,
    onUnlinkApp: () -> Unit,
    section: HubSection,
    onSectionChange: (HubSection) -> Unit,
    consolePlatform: ConsolePlatform?,
    onConsoleChange: (ConsolePlatform?) -> Unit,
    installedEmulators: List<HubEntry>,
    targetEmulatorPkg: String,
    onEmulatorChange: (String) -> Unit,
    romOrLaunchUri: String,
    onRomUriChange: (String) -> Unit,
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
    statusNote: String?,
    identify: @Composable () -> Unit = {},
    artExtra: @Composable () -> Unit = {}
) {
    val fieldColors = OutlinedTextFieldDefaults.colors(
        focusedBorderColor = PrismColors.PureWhite,
        unfocusedBorderColor = PrismColors.GlassBorder,
        focusedTextColor = PrismColors.PureWhite,
        unfocusedTextColor = PrismColors.PureWhite,
        cursorColor = PrismColors.PureWhite,
        focusedContainerColor = PrismColors.GlassFill,
        unfocusedContainerColor = PrismColors.GlassFill,
        focusedLabelColor = PrismColors.PureWhite,
        unfocusedLabelColor = PrismColors.MutedZinc
    )

    // Status of the last action (lookup, APK read, download) always on top, never buried
    if (!statusNote.isNullOrBlank()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(PrismShapes.Control)
                .background(Color(0x14FFFFFF))
                .padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Icon(MIcons.Rounded.AutoAwesome, null, tint = PrismColors.SubtleLight, modifier = Modifier.size(14.dp))
            Text(text = statusNote, color = PrismColors.SubtleLight, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
        }
    }

    // 1 · Jogo: identify it (fills name + art) and name the card
    FormSection(title = "1 · Jogo") {
        identify()
        OutlinedTextField(
            value = title,
            onValueChange = onTitleChange,
            label = { Text("Nome no card", fontSize = 11.sp) },
            placeholder = { Text("Ex: Zelda 64 Recompiled", color = PrismColors.MutedZinc, fontSize = 13.sp) },
            singleLine = true,
            colors = fieldColors,
            shape = PrismShapes.Control,
            modifier = Modifier.fillMaxWidth()
        )
    }

    // 2 · Arte do card
    FormSection(
        title = "2 · Arte do card",
        action = {
            SmallGlassActionPill(icon = MIcons.Rounded.AutoAwesome, label = "Buscar pelo nome", onClick = onFetchOnlineArtwork)
        }
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            ArtworkSlotButton(
                title = "Fundo",
                thumbnail = if (!customBgPath.isNullOrBlank() && artwork?.hasRealHeroArt == true) artwork.heroBitmap else null,
                fit = false,
                hasValue = !customBgPath.isNullOrBlank(),
                onPick = onPickBg,
                onClear = onClearBg,
                modifier = Modifier.weight(1.4f)
            )
            ArtworkSlotButton(
                title = "Logo",
                thumbnail = artwork?.logoBitmap,
                fit = true,
                hasValue = !customLogoPath.isNullOrBlank(),
                onPick = onPickLogo,
                onClear = onClearLogo,
                modifier = Modifier.weight(1f)
            )
            ArtworkSlotButton(
                title = "Ícone",
                thumbnail = artwork?.iconBitmap,
                fit = false,
                hasValue = !customIconPath.isNullOrBlank(),
                onPick = onPickIcon,
                onClear = onClearIcon,
                modifier = Modifier.weight(1f)
            )
        }
        artExtra()
    }

    // 3 · Como abrir: installed app or APK file
    FormSection(title = "3 · Como abrir") {
        if (packageName.isNotBlank()) {
            // Linked app summary with its real launcher icon
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(PrismShapes.Tile)
                    .background(PrismColors.GlassFill)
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
                    Text(
                        text = when {
                            !isInstalled -> "NÃO INSTALADO"
                            sourceOrigin == SourceOrigin.OFFICIAL_STORE -> "INSTALADO · LOJA"
                            else -> "INSTALADO · SIDELOAD"
                        },
                        color = PrismColors.SubtleLight,
                        fontFamily = PrismFonts.JetBrainsMono,
                        fontSize = 9.sp
                    )
                }
                RoundGlassButton(icon = MIcons.Rounded.SwapHoriz, contentDescription = "Trocar app", onClick = onOpenInstalledPicker)
                RoundGlassButton(icon = MIcons.Rounded.LinkOff, contentDescription = "Desvincular", onClick = onUnlinkApp)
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
            OutlinedTextField(
                value = apkPathOrUri,
                onValueChange = onApkPathChange,
                label = { Text("Caminho do APK (opcional)", fontSize = 11.sp) },
                placeholder = { Text("content://… ou /storage/…/port.apk", color = PrismColors.MutedZinc, fontSize = 12.sp) },
                singleLine = true,
                colors = fieldColors,
                shape = PrismShapes.Control,
                trailingIcon = if (apkPathOrUri.isNotBlank()) {
                    {
                        Icon(
                            MIcons.Rounded.Search,
                            contentDescription = "Ler APK",
                            tint = PrismColors.PureWhite,
                            modifier = Modifier.size(20.dp).clickable(onClick = onInspectPath)
                        )
                    }
                } else null,
                modifier = Modifier.fillMaxWidth()
            )
        }
    }

    // 4 · Onde aparece
    FormSection(title = "4 · Onde aparece") {
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            HubSection.entries.forEach { sec ->
                SelectableChipPill(label = sec.label, selected = section == sec, onClick = { onSectionChange(sec) })
            }
        }
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            SelectableChipPill(label = "Android", selected = consolePlatform == null, onClick = { onConsoleChange(null) })
            ConsolePlatform.entries.forEach { plat ->
                SelectableChipPill(
                    label = plat.shortCode,
                    selected = consolePlatform == plat,
                    accent = plat.accent,
                    leading = { ConsolePlatformBadge(platform = plat, size = 18.dp) },
                    onClick = { onConsoleChange(plat) }
                )
            }
        }
    }

    if (consolePlatform != null) {
        val matchingEmus = installedEmulators.filter { it.consolePlatform == consolePlatform && !it.packageName.isNullOrBlank() }
        FormSection(title = "Emulador e ROM") {
            if (matchingEmus.isEmpty()) {
                Text(
                    text = "Nenhum emulador de ${consolePlatform.displayName} instalado.",
                    color = PrismColors.MutedZinc,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 12.sp
                )
            } else {
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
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
            OutlinedTextField(
                value = romOrLaunchUri,
                onValueChange = onRomUriChange,
                label = { Text("ROM / atalho (opcional)", fontSize = 11.sp) },
                singleLine = true,
                colors = fieldColors,
                shape = PrismShapes.Control,
                modifier = Modifier.fillMaxWidth()
            )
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
            .clip(PrismShapes.Tile)
            .background(Color(0x0FFFFFFF))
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
            Row(
                modifier = Modifier
                    .weight(1f)
                    .clip(PrismShapes.Pill)
                    .background(PrismColors.GlassFill)
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Icon(MIcons.Rounded.Search, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(16.dp))
                Box(Modifier.weight(1f)) {
                    if (query.isEmpty()) Text("Nome do jogo", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 13.sp)
                    BasicTextField(
                        value = query,
                        onValueChange = onQueryChange,
                        singleLine = true,
                        textStyle = TextStyle(color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp),
                        cursorBrush = SolidColor(PrismColors.PureWhite),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            }
            Button(
                onClick = onSearch,
                enabled = !busy,
                colors = ButtonDefaults.buttonColors(containerColor = PrismColors.PureWhite, contentColor = PrismColors.PureBlack),
                shape = CircleShape,
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp)
            ) {
                Text(if (busy) "Buscando…" else "Procurar", fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
            }
        }
        if (searched && results.isEmpty() && !busy) {
            Text("Nada encontrado. Tente o nome em inglês, como na Steam.", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp)
        }
        results.forEach { m -> GameMatchRow(m, onClick = { onPick(m) }) }
    }
}

@Composable
private fun GameMatchRow(match: GameMatch, onClick: () -> Unit) {
    val thumb by produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, match.thumbUrl) {
        value = match.thumbUrl?.let { OnlineArtworkFetcher.loadThumb(it) }?.asImageBitmap()
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(PrismShapes.Control)
            .background(Color(0x0DFFFFFF))
            .clickable(onClick = onClick)
            .padding(6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Box(
            modifier = Modifier
                .size(width = 92.dp, height = 35.dp)
                .clip(RoundedCornerShape(6.dp))
                .background(PrismColors.SurfaceElevated),
            contentAlignment = Alignment.Center
        ) {
            val t = thumb
            if (t != null) Image(t, null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            else Icon(MIcons.Rounded.SportsEsports, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(16.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(match.name, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                listOfNotNull(
                    "Steam".takeIf { match.steamAppId != null },
                    "SteamGridDB".takeIf { match.steamGridDbId != null },
                    match.year?.toString()
                ).joinToString(" · "),
                color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp
            )
        }
        Text("Usar", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 12.sp, modifier = Modifier.padding(end = 8.dp))
    }
}

@Composable
private fun FormSection(
    title: String,
    action: (@Composable () -> Unit)? = null,
    content: @Composable () -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = title.uppercase(),
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 10.sp,
                letterSpacing = 0.8.sp
            )
            action?.invoke()
        }
        content()
    }
}

@Composable
private fun SourceTile(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    subtitle: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    Column(
        modifier = modifier
            .prismClickable(shape = PrismShapes.Tile, onClick = onClick)
            .background(PrismColors.GlassFill)
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Box(
            modifier = Modifier
                .size(36.dp)
                .clip(PrismShapes.Control)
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
private fun RoundGlassButton(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    contentDescription: String,
    onClick: () -> Unit
) {
    Box(
        modifier = Modifier
            .size(36.dp)
            .prismClickable(shape = CircleShape, onClick = onClick)
            .background(PrismColors.GlassFill),
        contentAlignment = Alignment.Center
    ) {
        Icon(icon, contentDescription, tint = PrismColors.PureWhite, modifier = Modifier.size(17.dp))
    }
}

@Composable
private fun SmallGlassActionPill(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    label: String,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .prismClickable(shape = CircleShape, onClick = onClick)
            .background(PrismColors.GlassFill)
            .padding(horizontal = 11.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Icon(icon, null, tint = PrismColors.PureWhite, modifier = Modifier.size(14.dp))
        Text(label, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 11.sp, fontWeight = FontWeight.Medium)
    }
}

@Composable
private fun ArtworkSlotButton(
    title: String,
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
                .height(76.dp)
                .prismClickable(shape = PrismShapes.Control, onClick = onPick)
                .background(if (fit) Color(0xFF1A1A1F) else PrismColors.GlassFill),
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
                Icon(MIcons.Rounded.Image, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(22.dp))
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 11.sp, fontWeight = FontWeight.Medium)
            Text(
                text = if (hasValue) "Limpar" else "Escolher",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.Inter,
                fontSize = 10.sp,
                modifier = Modifier.prismClickable(shape = CircleShape, onClick = if (hasValue) onClear else onPick).padding(horizontal = 6.dp, vertical = 2.dp)
            )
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
    // Platform chips use the platform's own colour when selected (Switch red, PlayStation blue…)
    val bg = when {
        selected && accent != null -> accent.copy(alpha = 0.28f)
        selected -> PrismColors.PureWhite
        else -> PrismColors.GlassFill
    }
    val borderColor = when {
        selected && accent != null -> accent
        selected -> PrismColors.PureWhite
        else -> PrismColors.GlassBorder
    }
    val textColor = when {
        selected && accent == null -> PrismColors.PureBlack
        selected -> PrismColors.PureWhite
        else -> PrismColors.SubtleLight
    }
    Row(
        modifier = Modifier
            .prismClickable(shape = CircleShape, onClick = onClick)
            .background(bg)
            .padding(start = if (leading != null) 6.dp else 12.dp, end = 12.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        leading?.invoke()
        Text(
            text = label,
            color = textColor,
            fontFamily = PrismFonts.Inter,
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1
        )
    }
}
