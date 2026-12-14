package com.prismhub.app.ui.screens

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
import androidx.compose.foundation.layout.width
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
import com.prismhub.app.ui.theme.PrismColors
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
    onDismiss: () -> Unit,
    onSave: (HubEntry) -> Unit,
    onDelete: ((HubEntry) -> Unit)? = null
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
    var statusNote by remember { mutableStateOf<String?>(null) }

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
            val fetched = OnlineArtworkFetcher.fetchForEntry(ctx, draftForFetch, forceRefresh = true)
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
        draftId, title, packageName, apkPathOrUri, section, sourceOrigin,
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
            isInstalled = isInstalled,
            isFavorite = isFavorite,
            isDemoSeed = false,
            lastPlayedEpochMs = initialEntry?.lastPlayedEpochMs ?: 0L,
            launchCount = initialEntry?.launchCount ?: 0
        )
    }

    var previewArtwork by remember { mutableStateOf<EntryArtworkBundle?>(null) }
    LaunchedEffect(previewEntry) {
        previewArtwork = PrismArtworkCache.loadOrGenerate(ctx, previewEntry)
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color(0xB8000000))
                .statusBarsPadding()
                .padding(horizontal = if (isLandscape) 24.dp else 12.dp, vertical = 12.dp),
            contentAlignment = Alignment.Center
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth(if (isLandscape) 0.94f else 1f)
                    .fillMaxHeight(0.95f)
                    .frostedChrome(shape = RoundedCornerShape(26.dp), dense = true, elevation = 24.dp, borderColor = PrismColors.GlassBorderStrong)
                    .padding(18.dp),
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
                            text = if (isEditing) "Editar Jogo & Arte Steam" else "Adicionar Jogo / APK / Port",
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.Outfit,
                            fontWeight = FontWeight.Bold,
                            fontSize = 18.sp
                        )
                        Text(
                            text = "Configure o caminho do APK, fundo Hero, logo transparente e console",
                            color = PrismColors.MutedZinc,
                            fontFamily = PrismFonts.Inter,
                            fontSize = 11.sp
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier
                                .size(34.dp)
                                .clip(CircleShape)
                                .background(Color(0x22FFFFFF))
                                .clickable { isFavorite = !isFavorite },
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
                                .clip(CircleShape)
                                .background(Color(0x22FFFFFF))
                                .clickable(onClick = onDismiss),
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
                                .weight(0.45f)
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
                                hasLogo = !customLogoPath.isNullOrBlank()
                            )
                        }
                        Column(
                            modifier = Modifier
                                .weight(0.55f)
                                .fillMaxHeight()
                                .verticalScroll(rememberScrollState()),
                            verticalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            ModalFormFields(
                                title = title,
                                onTitleChange = { title = it },
                                apkPathOrUri = apkPathOrUri,
                                onApkPathChange = { apkPathOrUri = it },
                                onPickApk = { apkPicker.launch(arrayOf("application/vnd.android.package-archive", "*/*")) },
                                onInspectPath = { inspectApkPath(apkPathOrUri) },
                                onOpenInstalledPicker = { showInstalledPicker = !showInstalledPicker },
                                showInstalledPicker = showInstalledPicker,
                                installedCandidates = installedCandidates,
                                candidateFilter = candidateFilter,
                                onCandidateFilterChange = { candidateFilter = it },
                                onSelectCandidate = { cand ->
                                    packageName = cand.packageName
                                    if (title.isBlank()) title = cand.label
                                    isInstalled = true
                                    sourceOrigin = if (cand.isOfficialStore) SourceOrigin.OFFICIAL_STORE else SourceOrigin.RECOMP_PORT_APK
                                    showInstalledPicker = false
                                },
                                section = section,
                                onSectionChange = { section = it },
                                consolePlatform = consolePlatform,
                                onConsoleChange = { consolePlatform = it },
                                installedEmulators = installedEmulators,
                                targetEmulatorPkg = targetEmulatorPkg,
                                onEmulatorChange = { targetEmulatorPkg = it },
                                romOrLaunchUri = romOrLaunchUri,
                                onRomUriChange = { romOrLaunchUri = it },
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
                                statusNote = statusNote
                            )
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
                        ModalFormFields(
                            title = title,
                            onTitleChange = { title = it },
                            apkPathOrUri = apkPathOrUri,
                            onApkPathChange = { apkPathOrUri = it },
                            onPickApk = { apkPicker.launch(arrayOf("application/vnd.android.package-archive", "*/*")) },
                            onInspectPath = { inspectApkPath(apkPathOrUri) },
                            onOpenInstalledPicker = { showInstalledPicker = !showInstalledPicker },
                            showInstalledPicker = showInstalledPicker,
                            installedCandidates = installedCandidates,
                            candidateFilter = candidateFilter,
                            onCandidateFilterChange = { candidateFilter = it },
                            onSelectCandidate = { cand ->
                                packageName = cand.packageName
                                if (title.isBlank()) title = cand.label
                                isInstalled = true
                                sourceOrigin = if (cand.isOfficialStore) SourceOrigin.OFFICIAL_STORE else SourceOrigin.RECOMP_PORT_APK
                                showInstalledPicker = false
                            },
                            section = section,
                            onSectionChange = { section = it },
                            consolePlatform = consolePlatform,
                            onConsoleChange = { consolePlatform = it },
                            installedEmulators = installedEmulators,
                            targetEmulatorPkg = targetEmulatorPkg,
                            onEmulatorChange = { targetEmulatorPkg = it },
                            romOrLaunchUri = romOrLaunchUri,
                            onRomUriChange = { romOrLaunchUri = it },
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
                            statusNote = statusNote
                        )
                    }
                }

                // Footer Actions
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    if (initialEntry != null && onDelete != null) {
                        TextButton(onClick = { onDelete(initialEntry) }) {
                            Icon(MIcons.Rounded.DeleteOutline, null, tint = PrismColors.DangerRed, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Remover", color = PrismColors.DangerRed, fontSize = 12.sp)
                        }
                    } else {
                        Spacer(Modifier.width(1.dp))
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(onClick = onDismiss) {
                            Text("Cancelar", color = PrismColors.MutedZinc, fontSize = 13.sp)
                        }
                        Button(
                            onClick = { onSave(previewEntry) },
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
}

@Composable
private fun SteamLivePreviewPanel(
    entry: HubEntry,
    artwork: EntryArtworkBundle?,
    previewMode: HubLayoutMode,
    onTogglePreviewMode: () -> Unit,
    logoScale: Float,
    onLogoScaleChange: (Float) -> Unit,
    hasLogo: Boolean
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = if (previewMode == HubLayoutMode.GRID) "PRÉVIA: GRADE (FUNDO + LOGO + ÍCONE)" else "PRÉVIA: CARROSSEL / PS5 (FUNDO + LOGO)",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 10.sp
            )
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(Color(0x26FFFFFF))
                    .border(1.dp, PrismColors.GlassBorder, CircleShape)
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

        PrismGameCard(
            entry = entry,
            artwork = artwork,
            layoutMode = previewMode,
            isFocused = true,
            cornerDp = 6.dp,
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
        )

        if (hasLogo) {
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
    apkPathOrUri: String,
    onApkPathChange: (String) -> Unit,
    onPickApk: () -> Unit,
    onInspectPath: () -> Unit,
    onOpenInstalledPicker: () -> Unit,
    showInstalledPicker: Boolean,
    installedCandidates: List<LaunchableAppCandidate>,
    candidateFilter: String,
    onCandidateFilterChange: (String) -> Unit,
    onSelectCandidate: (LaunchableAppCandidate) -> Unit,
    section: HubSection,
    onSectionChange: (HubSection) -> Unit,
    consolePlatform: ConsolePlatform?,
    onConsoleChange: (ConsolePlatform?) -> Unit,
    installedEmulators: List<HubEntry>,
    targetEmulatorPkg: String,
    onEmulatorChange: (String) -> Unit,
    romOrLaunchUri: String,
    onRomUriChange: (String) -> Unit,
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
    val fieldColors = OutlinedTextFieldDefaults.colors(
        focusedBorderColor = PrismColors.PureWhite,
        unfocusedBorderColor = PrismColors.GlassBorderStrong,
        focusedTextColor = PrismColors.PureWhite,
        unfocusedTextColor = PrismColors.PureWhite,
        cursorColor = PrismColors.PureWhite,
        focusedContainerColor = Color(0x33000000),
        unfocusedContainerColor = Color(0x26000000)
    )

    // 1. Nome do Jogo
    OutlinedTextField(
        value = title,
        onValueChange = onTitleChange,
        label = { Text("Nome do Jogo / App", color = PrismColors.MutedZinc, fontSize = 11.sp) },
        placeholder = { Text("Ex: Zelda 64 Recompiled", color = PrismColors.MutedZinc, fontSize = 13.sp) },
        singleLine = true,
        colors = fieldColors,
        shape = RoundedCornerShape(14.dp),
        modifier = Modifier.fillMaxWidth()
    )

    // 2. Caminho do APK + Botão Escolher APK / App Instalado
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            text = "CAMINHO DO APK (RECOMP / PORT) OU APP INSTALADO",
            color = PrismColors.MutedZinc,
            fontFamily = PrismFonts.JetBrainsMono,
            fontSize = 10.sp
        )
        OutlinedTextField(
            value = apkPathOrUri,
            onValueChange = onApkPathChange,
            placeholder = { Text("/storage/emulated/0/Games/port.apk ou content://...", color = PrismColors.MutedZinc, fontSize = 12.sp) },
            singleLine = true,
            colors = fieldColors,
            shape = RoundedCornerShape(14.dp),
            modifier = Modifier.fillMaxWidth()
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            SmallGlassActionPill(icon = MIcons.Rounded.FolderOpen, label = "Selecionar .APK", onClick = onPickApk)
            SmallGlassActionPill(icon = MIcons.Rounded.Search, label = "Ler APK do caminho", onClick = onInspectPath)
            SmallGlassActionPill(icon = MIcons.Rounded.Android, label = if (showInstalledPicker) "Fechar Apps" else "App/Port Instalado", onClick = onOpenInstalledPicker)
        }
        if (!statusNote.isNullOrBlank()) {
            Text(
                text = statusNote,
                color = Color(0xCCFFFFFF),
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 10.sp
            )
        }
    }

    if (showInstalledPicker) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(14.dp))
                .background(Color(0x55000000))
                .border(1.dp, PrismColors.GlassBorder, RoundedCornerShape(14.dp))
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            OutlinedTextField(
                value = candidateFilter,
                onValueChange = onCandidateFilterChange,
                placeholder = { Text("Filtrar apps/ports instalados...", color = PrismColors.MutedZinc, fontSize = 12.sp) },
                singleLine = true,
                colors = fieldColors,
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.fillMaxWidth()
            )
            val filtered = installedCandidates.filter {
                candidateFilter.isBlank() ||
                    it.label.contains(candidateFilter, ignoreCase = true) ||
                    it.packageName.contains(candidateFilter, ignoreCase = true)
            }.take(16)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 170.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                filtered.forEach { cand ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(Color(0x22FFFFFF))
                            .clickable { onSelectCandidate(cand) }
                            .padding(horizontal = 10.dp, vertical = 7.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(cand.label, color = PrismColors.PureWhite, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(cand.packageName, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Text(
                            text = if (cand.isOfficialStore) "LOJA" else "SIDELOAD",
                            color = PrismColors.PureWhite,
                            fontFamily = PrismFonts.JetBrainsMono,
                            fontSize = 9.sp
                        )
                    }
                }
            }
        }
    }

    // 3. Arte Steam (Fundo + Logo PNG + Ícone)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "ARTE STEAM (FUNDO HERO + LOGO TRANSPARENTE)",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 10.sp
            )
            SmallGlassActionPill(
                icon = MIcons.Rounded.AutoAwesome,
                label = "Buscar Capa & Logo Online",
                onClick = onFetchOnlineArtwork
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            ArtworkSlotButton(
                title = "Fundo Hero",
                hasValue = !customBgPath.isNullOrBlank(),
                onPick = onPickBg,
                onClear = onClearBg,
                modifier = Modifier.weight(1f)
            )
            ArtworkSlotButton(
                title = "Logo (PNG)",
                hasValue = !customLogoPath.isNullOrBlank(),
                onPick = onPickLogo,
                onClear = onClearLogo,
                modifier = Modifier.weight(1f)
            )
            ArtworkSlotButton(
                title = "Ícone (Grade)",
                hasValue = !customIconPath.isNullOrBlank(),
                onPick = onPickIcon,
                onClear = onClearIcon,
                modifier = Modifier.weight(1f)
            )
        }
    }

    // 4. Categoria / Aba + Console
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("SEÇÃO DO HUB", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp)
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            HubSection.entries.forEach { sec ->
                SelectableChipPill(
                    label = sec.label,
                    selected = section == sec,
                    onClick = { onSectionChange(sec) }
                )
            }
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("CONSOLE (SWITCH 1/2, PC, PS3, PS4...)", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp)
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            SelectableChipPill(
                label = "Nenhum",
                selected = consolePlatform == null,
                onClick = { onConsoleChange(null) }
            )
            ConsolePlatform.entries.forEach { plat ->
                SelectableChipPill(
                    label = plat.shortCode,
                    selected = consolePlatform == plat,
                    onClick = { onConsoleChange(plat) }
                )
            }
        }
    }

    if (consolePlatform != null) {
        val matchingEmus = installedEmulators.filter { it.consolePlatform == consolePlatform && !it.packageName.isNullOrBlank() }
        if (matchingEmus.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("EMULADOR VINCULADO", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp)
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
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
        }
        OutlinedTextField(
            value = romOrLaunchUri,
            onValueChange = onRomUriChange,
            label = { Text("ROM / Atalho URI (opcional)", color = PrismColors.MutedZinc, fontSize = 11.sp) },
            singleLine = true,
            colors = fieldColors,
            shape = RoundedCornerShape(14.dp),
            modifier = Modifier.fillMaxWidth()
        )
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
            .clip(CircleShape)
            .background(Color(0x28FFFFFF))
            .border(1.dp, PrismColors.GlassBorderStrong, CircleShape)
            .clickable(onClick = onClick)
            .padding(horizontal = 11.dp, vertical = 7.dp),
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
    hasValue: Boolean,
    onPick: () -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .background(if (hasValue) Color(0x33FFFFFF) else Color(0x18FFFFFF))
            .border(1.dp, if (hasValue) PrismColors.PureWhite else PrismColors.GlassBorder, RoundedCornerShape(14.dp))
            .clickable(onClick = onPick)
            .padding(horizontal = 10.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Icon(
            imageVector = if (hasValue) MIcons.Rounded.Layers else MIcons.Rounded.Image,
            contentDescription = null,
            tint = PrismColors.PureWhite,
            modifier = Modifier.size(18.dp)
        )
        Text(title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 11.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        if (hasValue) {
            Text(
                text = "Limpar",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 9.sp,
                modifier = Modifier.clickable(onClick = onClear)
            )
        } else {
            Text("Escolher", color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 9.sp)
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
            .clip(CircleShape)
            .background(if (selected) PrismColors.PureWhite else Color(0x1EFFFFFF))
            .border(1.dp, if (selected) PrismColors.PureWhite else PrismColors.GlassBorder, CircleShape)
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 6.dp)
    ) {
        Text(
            text = label,
            color = if (selected) PrismColors.PureBlack else PrismColors.MutedZinc,
            fontFamily = PrismFonts.Inter,
            fontSize = 11.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium
        )
    }
}
