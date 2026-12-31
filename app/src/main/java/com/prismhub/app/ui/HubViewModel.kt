package com.prismhub.app.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.prismhub.app.data.ArtworkStorage
import com.prismhub.app.data.ArtworkTable
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.data.HubRepository
import com.prismhub.app.data.OnlineArtworkFetcher
import com.prismhub.app.data.PrismArtworkCache
import com.prismhub.app.launcher.GameLauncher
import com.prismhub.app.launcher.LaunchOutcome
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit

enum class GamesSubFilter(val label: String) {
    ALL("Todos"),
    STORE("Loja"),
    RECOMP_PORTS("Ports & APKs"),
    FAVORITES("Favoritos")
}

/** One-shot toast: the id makes the same text shown twice still re-trigger the pill. */
data class HubToast(val id: Long, val text: String)

class HubViewModel(application: Application) : AndroidViewModel(application) {
    private val appCtx = application.applicationContext
    /** Guards every read-modify-write of the library (memory + disk): scans, edits, enrichment, launches. */
    private val entryUpdateMutex = Mutex()
    private val artworkLoadsInFlight = HashSet<String>()
    private val artworkLoadPermits = Semaphore(3)

    /** Fires once a game really opened: the activity then finishes itself to free memory. */
    private val _gameLaunched = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    val gameLaunched: SharedFlow<Unit> = _gameLaunched.asSharedFlow()

    private val _entries = MutableStateFlow<List<HubEntry>>(emptyList())
    val entries: StateFlow<List<HubEntry>> = _entries.asStateFlow()

    private val _section = MutableStateFlow(HubSection.GAMES)
    val section: StateFlow<HubSection> = _section.asStateFlow()

    private val _selectedConsole = MutableStateFlow<ConsolePlatform?>(null)
    val selectedConsole: StateFlow<ConsolePlatform?> = _selectedConsole.asStateFlow()

    private val _gamesFilter = MutableStateFlow(GamesSubFilter.ALL)
    val gamesFilter: StateFlow<GamesSubFilter> = _gamesFilter.asStateFlow()

    private val _searchQuery = MutableStateFlow("")
    val searchQuery: StateFlow<String> = _searchQuery.asStateFlow()

    private val _selectedIndex = MutableStateFlow(0)
    val selectedIndex: StateFlow<Int> = _selectedIndex.asStateFlow()

    /** Decoded art of what is (or was just) on screen; see [PrismArtworkCache] for how much of it stays. */
    val artworks = ArtworkTable()

    /** Shows [bundle], and lets go of the art that had to leave memory to make room for it. */
    private fun publish(id: String, bundle: EntryArtworkBundle) {
        if (artworks[id] !== bundle) artworks[id] = bundle
        dropEvicted()
    }

    private fun dropEvicted() = PrismArtworkCache.drainEvicted().forEach { artworks[it] = null }

    /** The app left the screen and the system wants memory: only the art in view stays decoded. */
    fun trimArtwork() {
        PrismArtworkCache.trimToScreen()
        com.prismhub.app.data.GridCoverCache.clear()
        dropEvicted()
    }

    /** Entry ids whose online artwork search is running (cards show a loading state instead of a bare title). */
    private val _artworkFetching = MutableStateFlow<Set<String>>(emptySet())
    val artworkFetching: StateFlow<Set<String>> = _artworkFetching.asStateFlow()
    /** Entries whose last online cover download failed (network / server), as opposed to simply having none. */
    private val _artworkFailed = MutableStateFlow<Set<String>>(emptySet())
    val artworkFailed: StateFlow<Set<String>> = _artworkFailed.asStateFlow()

    private val _toastMessage = MutableStateFlow<HubToast?>(null)
    val toastMessage: StateFlow<HubToast?> = _toastMessage.asStateFlow()
    private var toastSeq = 0L

    private fun toast(text: String) {
        _toastMessage.value = HubToast(++toastSeq, text)
    }

    private var refreshJob: Job? = null
    private var enrichJob: Job? = null

    val layoutMode: StateFlow<HubLayoutMode> = HubRepository.layoutModeFlow(appCtx)
        .stateIn(viewModelScope, SharingStarted.Eagerly, HubLayoutMode.PS5)

    val steamGridDbKey: StateFlow<String> = HubRepository.steamGridDbKeyFlow(appCtx)
        .stateIn(viewModelScope, SharingStarted.Eagerly, "")

    /** Validates the key with SteamGridDB, saves it and re-fetches every automatic cover with it. */
    fun saveSteamGridDbKey(key: String, onResult: (Boolean) -> Unit) {
        viewModelScope.launch {
            val clean = key.trim()
            if (clean.isEmpty()) {
                HubRepository.setSteamGridDbKey(appCtx, "")
                toast("Chave do SteamGridDB removida")
                onResult(true)
                return@launch
            }
            val ok = OnlineArtworkFetcher.validateSteamGridDbKey(clean)
            if (ok) {
                HubRepository.setSteamGridDbKey(appCtx, clean)
                toast("SteamGridDB conectado, buscando capas sem logo")
                refreshLibrary(forceArtworkRefresh = true)
            } else {
                toast("Chave recusada pelo SteamGridDB")
            }
            onResult(ok)
        }
    }

    val showDemoEntries: StateFlow<Boolean> = HubRepository.showDemoFlow(appCtx)
        .stateIn(viewModelScope, SharingStarted.Eagerly, false)

    val visibleSectionItems: StateFlow<List<HubEntry>> = combine(
        _entries, _section, _gamesFilter, _searchQuery
    ) { all, sec, filter, query ->
        val q = query.trim()
        all.filter { item ->
            if (item.isHidden) return@filter false
            val matchesSec = when (sec) {
                HubSection.GAMES -> item.section == HubSection.GAMES || item.section == HubSection.CONSOLES
                HubSection.EMULATORS -> item.section == HubSection.EMULATORS
                HubSection.HUBS -> item.section == HubSection.HUBS
                HubSection.CONSOLES -> false
            }
            if (!matchesSec) return@filter false
            val matchesFilter = when {
                sec != HubSection.GAMES -> true
                filter == GamesSubFilter.ALL -> true
                filter == GamesSubFilter.STORE -> item.sourceOrigin == SourceOrigin.OFFICIAL_STORE
                filter == GamesSubFilter.RECOMP_PORTS -> item.sourceOrigin == SourceOrigin.RECOMP_PORT_APK
                filter == GamesSubFilter.FAVORITES -> item.isFavorite
                else -> true
            }
            val matchesQuery = q.isEmpty() ||
                item.title.contains(q, ignoreCase = true) ||
                (item.consolePlatform?.displayName?.contains(q, ignoreCase = true) == true) ||
                (item.packageName?.contains(q, ignoreCase = true) == true)
            matchesFilter && matchesQuery
        }
    }.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    val soundTheme: StateFlow<com.prismhub.app.audio.SoundTheme> = HubRepository.soundThemeFlow(appCtx)
        .stateIn(viewModelScope, SharingStarted.Eagerly, com.prismhub.app.audio.SoundTheme.MODERN)

    fun setSoundTheme(theme: com.prismhub.app.audio.SoundTheme) {
        com.prismhub.app.audio.PrismSounds.setTheme(theme)
        com.prismhub.app.audio.PrismSounds.preview(theme)
        viewModelScope.launch { HubRepository.setSoundTheme(appCtx, theme) }
    }

    init {
        com.prismhub.app.audio.PrismSounds.init(appCtx)
        PrismArtworkCache.init(appCtx)
        // The saved theme straight from DataStore (soundTheme's first value is only the default,
        // and the intro waits for the real one before playing its sound)
        viewModelScope.launch { HubRepository.soundThemeFlow(appCtx).collect { com.prismhub.app.audio.PrismSounds.setTheme(it) } }
        viewModelScope.launch {
            // Show the saved library at once (one small JSON read) and start decoding its art,
            // instead of waiting for the full scan of installed apps; the scan then updates it.
            val saved = entryUpdateMutex.withLock {
                runCatching { HubRepository.loadSavedLibrary(appCtx) }.getOrDefault(emptyList())
                    .sortedWith(HubRepository.librarySortOrder)
                    .also { if (_entries.value.isEmpty()) _entries.value = it }
            }
            if (saved.isNotEmpty()) initialPreloadJob = launch { preloadArtworks(saved) }
            refreshLibrary()
        }
    }

    private var initialPreloadJob: Job? = null

    /**
     * Rescans installed apps. Package broadcasts, demo toggle and manual rescan can fire together:
     * a newer refresh cancels a pending/running one, and [debounceMs] coalesces bursts such as
     * several package broadcasts during an update.
     */
    fun refreshLibrary(forceArtworkRefresh: Boolean = false, debounceMs: Long = 0L) {
        refreshJob?.cancel()
        refreshJob = viewModelScope.launch {
            if (debounceMs > 0) delay(debounceMs)
            val merged = entryUpdateMutex.withLock {
                // The in-memory library is the source of truth: merge the scan into it and persist.
                val scanned = HubRepository.scanAndMergeLibrary(appCtx, _entries.value)
                _entries.value = scanned
                HubRepository.saveLibrary(appCtx, scanned)
                scanned
            }
            initialPreloadJob?.cancel() // already-decoded art comes back from the memory cache
            preloadArtworks(merged)
            enrichMissingOnlineArtworks(merged, forceRefresh = forceArtworkRefresh)
            if (forceArtworkRefresh) toast("Biblioteca atualizada: ${merged.count { !it.isHidden }} itens")
        }
    }

    fun onPackagesChanged() = refreshLibrary(debounceMs = PACKAGE_EVENT_DEBOUNCE_MS)

    /**
     * Called by visible cards (RequestArtwork): decodes an entry's artwork off the main thread when
     * it is missing or stale; already-current bundles come straight back from the memory cache.
     */
    fun ensureArtwork(entry: HubEntry) {
        if (!artworkLoadsInFlight.add(entry.id)) return
        viewModelScope.launch {
            try {
                artworkLoadPermits.withPermit {
                    publish(entry.id, PrismArtworkCache.loadOrGenerate(appCtx, entry))
                }
            } finally {
                artworkLoadsInFlight.remove(entry.id)
            }
        }
    }

    /** Art of a card about to scroll in (PreloadAround). */
    suspend fun preloadArtwork(entry: HubEntry) {
        if (artworks[entry.id] == null) publish(entry.id, PrismArtworkCache.loadOrGenerate(appCtx, entry))
    }

    private suspend fun preloadArtworks(items: List<HubEntry>) {
        // Decode in parallel (bounded) and publish progressively so visible cards get art quickly.
        // First in the library's order until the memory budget is full; the rest loads as it scrolls in.
        artworks.retain(items.mapTo(HashSet(items.size)) { it.id })
        val sem = Semaphore(4)
        coroutineScope {
            items.filterNot { it.isHidden }.map { item ->
                async {
                    sem.withPermit {
                        if (PrismArtworkCache.hasRoom()) publish(item.id, PrismArtworkCache.loadOrGenerate(appCtx, item))
                    }
                }
            }.awaitAll()
        }
    }

    /** Nothing to compose a wide picture from; judged by its sources when its art is not decoded now. */
    private fun hasNoPicture(entry: HubEntry): Boolean {
        val art = artworks[entry.id]
        return if (art != null) !art.hasRealHeroArt
        else entry.customBackgroundPath.isNullOrBlank() && entry.customIconPath.isNullOrBlank() && entry.packageName.isNullOrBlank()
    }

    /** The card's "tentar de novo": downloads this one entry's art again without cancelling the batch. */
    fun retryArtwork(entry: HubEntry) {
        val current = _entries.value.firstOrNull { it.id == entry.id } ?: return
        if (current.id in _artworkFetching.value) return
        _artworkFailed.update { it - current.id }
        enrichMissingOnlineArtworks(listOf(current), forceRefresh = true, exclusive = false)
    }

    private fun enrichMissingOnlineArtworks(items: List<HubEntry>, forceRefresh: Boolean, exclusive: Boolean = true) {
        if (exclusive) enrichJob?.cancel()
        val job = viewModelScope.launch {
            val sem = Semaphore(4)
            val targets = items.filter { item ->
                !item.isHidden && !item.isDemoSeed &&
                    (forceRefresh || item.customBackgroundPath.isNullOrBlank() ||
                        OnlineArtworkFetcher.needsArtworkUpgrade(appCtx, item) ||
                        (item.section == HubSection.GAMES && item.customLogoPath.isNullOrBlank()))
            }
            // (no early return: the cover pass below still runs)

            var anyChanged = false
            val replacedFiles = ArrayList<String?>()
            val sgdbKey = HubRepository.steamGridDbKeyFlow(appCtx).first()
            targets.map { item ->
                async {
                    sem.withPermit {
                        _artworkFetching.update { it + item.id }
                        try {
                        val fetched = try {
                            OnlineArtworkFetcher.fetchForEntry(appCtx, item, forceRefresh = forceRefresh, steamGridDbKey = sgdbKey)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            _artworkFailed.update { it + item.id }
                            return@withPermit
                        }
                        _artworkFailed.update { it - item.id }
                        if (fetched.backgroundPath == null && fetched.logoPath == null) return@withPermit
                        entryUpdateMutex.withLock {
                            // Merge into the CURRENT entry (the user may have favorited, edited or
                            // removed it while the download ran) instead of the stale snapshot.
                            val list = _entries.value.toMutableList()
                            val idx = list.indexOfFirst { it.id == item.id }
                            if (idx < 0) return@withLock
                            val current = list[idx]
                            // Never replace artwork the user picked manually in the meantime.
                            val userChangedBg = current.customBackgroundPath != item.customBackgroundPath
                            val userChangedLogo = current.customLogoPath != item.customLogoPath
                            val newBg = if (userChangedBg) current.customBackgroundPath
                                else fetched.backgroundPath ?: current.customBackgroundPath
                            val newLogo = if (userChangedLogo) current.customLogoPath
                                else fetched.logoPath ?: current.customLogoPath
                            val pathsChanged = newBg != current.customBackgroundPath || newLogo != current.customLogoPath
                            // Same auto file re-downloaded (e.g. upgraded to logo-free art): only the bitmap changes
                            val fileRefreshed = !userChangedBg && fetched.backgroundPath != null && fetched.backgroundPath == current.customBackgroundPath
                            if (!pathsChanged && !fileRefreshed) return@withLock
                            val updated = current.copy(customBackgroundPath = newBg, customLogoPath = newLogo)
                            if (pathsChanged) {
                                anyChanged = true
                                list[idx] = updated
                                _entries.value = list
                                if (newBg != current.customBackgroundPath) replacedFiles += current.customBackgroundPath
                                if (newLogo != current.customLogoPath) replacedFiles += current.customLogoPath
                            }
                            publish(updated.id, PrismArtworkCache.loadOrGenerate(appCtx, updated))
                        }
                        } finally {
                            _artworkFetching.update { it - item.id }
                        }
                    }
                }
            }.awaitAll()

            // Games still without wide art: their vertical cover becomes the picture
            _entries.value.filter {
                !it.isHidden && it.section == HubSection.GAMES && hasNoPicture(it)
            }.map { item ->
                async {
                    sem.withPermit {
                        val grid = OnlineArtworkFetcher.fetchGridCover(appCtx, item, sgdbKey) ?: return@withPermit
                        if (grid.isNotEmpty()) {
                            publish(item.id, PrismArtworkCache.loadOrGenerate(appCtx, item))
                        }
                    }
                }
            }.awaitAll()

            if (anyChanged) {
                entryUpdateMutex.withLock { HubRepository.saveLibrary(appCtx, _entries.value) }
                // Old automatic files that nothing references any more
                val referenced = _entries.value.flatMapTo(HashSet()) {
                    listOfNotNull(it.customBackgroundPath, it.customLogoPath, it.customIconPath)
                }
                replacedFiles.filterNotNull().filterNot { it in referenced }
                    .forEach { ArtworkStorage.deleteFileIfInternal(appCtx, it) }
            }
        }
        if (exclusive) enrichJob = job
    }

    fun selectSection(sec: HubSection) {
        _section.value = sec
        if (sec != HubSection.CONSOLES) {
            _selectedConsole.value = null
        }
        _selectedIndex.value = 0
    }

    fun selectConsole(console: ConsolePlatform?) {
        _selectedConsole.value = console
        _selectedIndex.value = 0
    }

    fun setLayoutMode(mode: HubLayoutMode) {
        viewModelScope.launch { HubRepository.setLayoutMode(appCtx, mode) }
    }

    fun setShowDemo(show: Boolean) {
        viewModelScope.launch {
            HubRepository.setShowDemo(appCtx, show)
            refreshLibrary()
        }
    }

    fun setGamesFilter(filter: GamesSubFilter) {
        _gamesFilter.value = filter
        _selectedIndex.value = 0
    }

    fun setSearchQuery(q: String) {
        _searchQuery.value = q
        _selectedIndex.value = 0
    }

    fun setSelectedIndex(index: Int) {
        _selectedIndex.value = index.coerceAtLeast(0)
    }

    /** Read-modify-write of the library under the lock, persisted atomically. */
    private suspend fun mutateLibrary(transform: (List<HubEntry>) -> List<HubEntry>): List<HubEntry> =
        entryUpdateMutex.withLock {
            val next = transform(_entries.value)
            _entries.value = next
            HubRepository.saveLibrary(appCtx, next)
            next
        }

    /** Saves an entry from the editor (marked user-customized). Replaced internal artwork files are deleted. */
    fun saveEntry(entry: HubEntry, message: String? = "${entry.title} salvo no PrismHub") {
        viewModelScope.launch {
            val saved = entry.copy(isUserCustomized = true)
            var previous: HubEntry? = null
            mutateLibrary { cur ->
                previous = cur.firstOrNull { it.id == saved.id }
                val out = cur.toMutableList()
                // A custom entry linked to a package supersedes the auto-scanned entry of that package.
                if (!saved.id.startsWith("pkg:") && !saved.packageName.isNullOrBlank()) {
                    out.removeAll { it.id.startsWith("pkg:") && it.packageName == saved.packageName }
                }
                val idx = out.indexOfFirst { it.id == saved.id }
                if (idx >= 0) out[idx] = saved else out.add(0, saved)
                out
            }
            previous?.let { old ->
                if (old.customBackgroundPath != saved.customBackgroundPath) ArtworkStorage.deleteFileIfInternal(appCtx, old.customBackgroundPath)
                if (old.customLogoPath != saved.customLogoPath) ArtworkStorage.deleteFileIfInternal(appCtx, old.customLogoPath)
                if (old.customIconPath != saved.customIconPath) ArtworkStorage.deleteFileIfInternal(appCtx, old.customIconPath)
            }
            publish(saved.id, PrismArtworkCache.loadOrGenerate(appCtx, saved))
            if (message != null) toast(message)
        }
    }

    /** Deletes editor-created artwork files that were never saved (cancelled or replaced drafts). */
    fun discardArtworkFiles(paths: List<String>) {
        viewModelScope.launch {
            val referenced = _entries.value.flatMapTo(HashSet()) {
                listOfNotNull(it.customBackgroundPath, it.customLogoPath, it.customIconPath)
            }
            paths.filterNot { it in referenced }.forEach { ArtworkStorage.deleteFileIfInternal(appCtx, it) }
        }
    }

    fun removeEntry(entry: HubEntry) {
        viewModelScope.launch {
            val hideOnly = entry.packageName != null || entry.isDemoSeed
            entryUpdateMutex.withLock {
                val cur = _entries.value.toMutableList()
                if (hideOnly) {
                    // Installed apps would come back on the next scan: hide instead of deleting.
                    val idx = cur.indexOfFirst { it.id == entry.id }
                    if (idx >= 0) cur[idx] = cur[idx].copy(isHidden = true)
                } else {
                    cur.removeAll { it.id == entry.id }
                    ArtworkStorage.deleteFileIfInternal(appCtx, entry.customBackgroundPath)
                    ArtworkStorage.deleteFileIfInternal(appCtx, entry.customLogoPath)
                    ArtworkStorage.deleteFileIfInternal(appCtx, entry.customIconPath)
                }
                _entries.value = cur
                HubRepository.saveLibrary(appCtx, cur)
            }
            toast(if (hideOnly) "${entry.title} ocultado, restaure em Opções" else "${entry.title} removido")
        }
    }

    fun unhideAllEntries() {
        viewModelScope.launch {
            entryUpdateMutex.withLock {
                val cur = _entries.value.map { it.copy(isHidden = false) }
                _entries.value = cur
                HubRepository.saveLibrary(appCtx, cur)
            }
            toast("Itens ocultos restaurados")
        }
    }

    fun toggleFavorite(entry: HubEntry) {
        // Read the live copy: the UI may hold a stale entry while a scan/enrichment updated it.
        val live = _entries.value.firstOrNull { it.id == entry.id } ?: entry
        val nowFavorite = !live.isFavorite
        viewModelScope.launch {
            // Not an edit: the entry stays auto-managed (no isUserCustomized)
            mutateLibrary { cur -> cur.map { if (it.id == live.id) it.copy(isFavorite = nowFavorite) else it } }
            toast(if (nowFavorite) "${live.title} adicionado aos favoritos" else "${live.title} removido dos favoritos")
        }
    }

    /** True when [launchEntry] would open an app right away (used to play the launch animation only then). */
    fun canLaunchDirectly(entry: HubEntry): Boolean = GameLauncher.canLaunchDirectly(appCtx, entry)

    override fun onCleared() {
        // Hub closed (e.g. after opening a game): drop decoded art and, after the launch sound
        // had time to play, the sound pool. Opening PrismHub again rebuilds both.
        PrismArtworkCache.clear()
        com.prismhub.app.data.GridCoverCache.clear()
        android.os.Handler(android.os.Looper.getMainLooper())
            .postDelayed({ com.prismhub.app.audio.PrismSounds.release() }, 1500L)
        super.onCleared()
    }

    fun launchEntry(entry: HubEntry) {
        val outcome = GameLauncher.launch(appCtx, entry)
        when (outcome) {
            is LaunchOutcome.Launched -> {
                // NonCancellable: the play count is saved even though the hub closes right after
                viewModelScope.launch(NonCancellable) {
                    entryUpdateMutex.withLock {
                        val cur = _entries.value.toMutableList()
                        val idx = cur.indexOfFirst { it.id == entry.id }
                        if (idx >= 0) {
                            val live = cur[idx]
                            cur[idx] = live.copy(
                                launchCount = live.launchCount + 1,
                                lastPlayedEpochMs = System.currentTimeMillis()
                            )
                            _entries.value = cur
                            HubRepository.saveLibrary(appCtx, cur)
                        }
                    }
                }
                _gameLaunched.tryEmit(Unit)
            }
            is LaunchOutcome.InstallRequested -> {
                toast("Abrindo instalador de ${outcome.label}…")
            }
            is LaunchOutcome.Error -> {
                toast(outcome.message)
            }
        }
    }

    fun clearToast() {
        _toastMessage.value = null
    }

    private companion object {
        const val PACKAGE_EVENT_DEBOUNCE_MS = 600L
    }
}
