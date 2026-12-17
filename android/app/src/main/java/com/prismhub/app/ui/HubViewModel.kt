package com.prismhub.app.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.prismhub.app.data.ArtworkStorage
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
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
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

/** Toast payload; the id makes two identical messages in a row still show twice. */
data class HubToast(val message: String, val id: Long = System.nanoTime())

class HubViewModel(application: Application) : AndroidViewModel(application) {
    private val appCtx = application.applicationContext

    /** Guards every read-modify-write of the library (memory + disk): scans, edits, enrichment, launches. */
    private val libraryMutex = Mutex()
    private var refreshJob: Job? = null
    private var enrichJob: Job? = null
    private val artworkLoadsInFlight = HashSet<String>()
    private val artworkLoadPermits = Semaphore(3)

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

    /** Bounded view of [PrismArtworkCache]: only recently visible entries keep decoded bitmaps. */
    private val _artworks = MutableStateFlow<Map<String, EntryArtworkBundle>>(emptyMap())
    val artworks: StateFlow<Map<String, EntryArtworkBundle>> = _artworks.asStateFlow()

    /** Entry ids whose online artwork search is running (cards show a loading state instead of a bare title). */
    private val _artworkFetching = MutableStateFlow<Set<String>>(emptySet())
    val artworkFetching: StateFlow<Set<String>> = _artworkFetching.asStateFlow()

    private val _toast = MutableStateFlow<HubToast?>(null)
    val toast: StateFlow<HubToast?> = _toast.asStateFlow()

    val layoutMode: StateFlow<HubLayoutMode> = HubRepository.layoutModeFlow(appCtx)
        .stateIn(viewModelScope, SharingStarted.Eagerly, HubLayoutMode.CAROUSEL)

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

    init {
        viewModelScope.launch {
            // Paint the saved library immediately, then reconcile with installed apps.
            libraryMutex.withLock {
                _entries.value = HubRepository.loadSavedLibrary(appCtx).sortedWith(HubRepository.librarySortOrder)
            }
            refreshLibrary()
        }
    }

    /**
     * Rescans installed apps. Calls collapse: a newer refresh cancels a pending/running one, and
     * [debounceMs] coalesces bursts such as several package broadcasts during an update.
     */
    fun refreshLibrary(forceArtworkRefresh: Boolean = false, debounceMs: Long = 0L) {
        refreshJob?.cancel()
        refreshJob = viewModelScope.launch {
            if (debounceMs > 0) delay(debounceMs)
            val merged = libraryMutex.withLock {
                val scanned = HubRepository.scanAndMergeLibrary(appCtx, _entries.value)
                _entries.value = scanned
                HubRepository.saveLibrary(appCtx, scanned)
                scanned
            }
            enrichMissingOnlineArtworks(merged, forceRefresh = forceArtworkRefresh)
        }
    }

    fun onPackagesChanged() = refreshLibrary(debounceMs = PACKAGE_EVENT_DEBOUNCE_MS)

    /**
     * Called by visible cards. Decodes artwork off the main thread at most once per signature;
     * evicted entries are simply requested again when they scroll back into view.
     */
    fun ensureArtwork(entry: HubEntry) {
        val current = _artworks.value[entry.id]
        if (!artworkLoadsInFlight.add(entry.id)) return
        viewModelScope.launch {
            try {
                artworkLoadPermits.withPermit {
                    val bundle = PrismArtworkCache.loadOrGenerate(appCtx, entry)
                    if (bundle !== current) publishArtworkCache()
                }
            } finally {
                artworkLoadsInFlight.remove(entry.id)
            }
        }
    }

    private fun publishArtworkCache() {
        _artworks.value = PrismArtworkCache.snapshot()
    }

    private fun enrichMissingOnlineArtworks(items: List<HubEntry>, forceRefresh: Boolean) {
        enrichJob?.cancel()
        enrichJob = viewModelScope.launch {
            val targets = items.filter { item ->
                !item.isHidden && !item.isDemoSeed &&
                    (forceRefresh || item.customBackgroundPath.isNullOrBlank() ||
                        (item.section == HubSection.GAMES && item.customLogoPath.isNullOrBlank()))
            }
            if (targets.isEmpty()) return@launch

            val sem = Semaphore(4)
            var anyChanged = false
            val replacedFiles = ArrayList<String?>()
            targets.map { item ->
                launch {
                    sem.withPermit {
                        _artworkFetching.value = _artworkFetching.value + item.id
                        try {
                            val fetched = OnlineArtworkFetcher.fetchForEntry(appCtx, item, forceRefresh = forceRefresh)
                            libraryMutex.withLock {
                                val list = _entries.value
                                val idx = list.indexOfFirst { it.id == item.id }
                                if (idx < 0) return@withLock
                                val live = list[idx]
                                // Apply onto the LIVE entry, and only fill art the user has not set meanwhile.
                                val newBg = when {
                                    fetched.backgroundPath == null -> live.customBackgroundPath
                                    live.customBackgroundPath == item.customBackgroundPath -> fetched.backgroundPath
                                    else -> live.customBackgroundPath
                                }
                                val newLogo = when {
                                    fetched.logoPath == null -> live.customLogoPath
                                    live.customLogoPath == item.customLogoPath -> fetched.logoPath
                                    else -> live.customLogoPath
                                }
                                if (newBg != live.customBackgroundPath || newLogo != live.customLogoPath) {
                                    anyChanged = true
                                    _entries.value = list.toMutableList().also {
                                        it[idx] = live.copy(customBackgroundPath = newBg, customLogoPath = newLogo)
                                    }
                                    if (newBg != live.customBackgroundPath) replacedFiles += live.customBackgroundPath
                                    if (newLogo != live.customLogoPath) replacedFiles += live.customLogoPath
                                }
                            }
                        } finally {
                            _artworkFetching.value = _artworkFetching.value - item.id
                        }
                    }
                }
            }.forEach { it.join() }

            if (anyChanged) {
                libraryMutex.withLock { HubRepository.saveLibrary(appCtx, _entries.value) }
                replacedFiles.forEach { ArtworkStorage.deleteFileIfInternal(appCtx, it) }
            }
        }
    }

    /** Read-modify-write of the library under the lock, persisted atomically. */
    private suspend fun mutateLibrary(transform: (List<HubEntry>) -> List<HubEntry>): List<HubEntry> =
        libraryMutex.withLock {
            val next = transform(_entries.value)
            _entries.value = next
            HubRepository.saveLibrary(appCtx, next)
            next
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

    /** Saves an entry from the editor. Replaced internal artwork files are deleted. */
    fun saveEntry(entry: HubEntry) {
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
            showToast("${saved.title} salvo no PrismHub")
        }
    }

    fun removeEntry(entry: HubEntry) {
        viewModelScope.launch {
            val hideOnly = entry.packageName != null || entry.isDemoSeed
            mutateLibrary { cur ->
                if (hideOnly) {
                    cur.map { if (it.id == entry.id) it.copy(isHidden = true) else it }
                } else {
                    cur.filterNot { it.id == entry.id }
                }
            }
            if (!hideOnly) {
                ArtworkStorage.deleteFileIfInternal(appCtx, entry.customBackgroundPath)
                ArtworkStorage.deleteFileIfInternal(appCtx, entry.customLogoPath)
                ArtworkStorage.deleteFileIfInternal(appCtx, entry.customIconPath)
            }
            showToast("${entry.title} removido da visualização")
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

    fun unhideAllEntries() {
        viewModelScope.launch {
            mutateLibrary { cur -> cur.map { it.copy(isHidden = false) } }
            showToast("Itens ocultos restaurados")
        }
    }

    fun toggleFavorite(entry: HubEntry) {
        viewModelScope.launch {
            mutateLibrary { cur -> cur.map { if (it.id == entry.id) it.copy(isFavorite = !it.isFavorite) else it } }
        }
    }

    /** True when [launchEntry] would open an app right away (used to play the launch animation only then). */
    fun canLaunchDirectly(entry: HubEntry): Boolean = GameLauncher.canLaunchDirectly(appCtx, entry)

    fun launchEntry(entry: HubEntry) {
        when (val outcome = GameLauncher.launch(appCtx, entry)) {
            is LaunchOutcome.Launched -> viewModelScope.launch {
                val now = System.currentTimeMillis()
                mutateLibrary { cur ->
                    cur.map {
                        if (it.id == entry.id) it.copy(launchCount = it.launchCount + 1, lastPlayedEpochMs = now) else it
                    }
                }
            }
            is LaunchOutcome.InstallRequested -> showToast("Instalando ${outcome.label}...")
            is LaunchOutcome.Error -> showToast(outcome.message)
        }
    }

    private fun showToast(message: String) {
        _toast.value = HubToast(message)
    }

    fun clearToast() {
        _toast.value = null
    }

    private companion object {
        const val PACKAGE_EVENT_DEBOUNCE_MS = 600L
    }
}
