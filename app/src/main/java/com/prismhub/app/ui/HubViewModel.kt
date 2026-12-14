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
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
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

class HubViewModel(application: Application) : AndroidViewModel(application) {
    private val appCtx = application.applicationContext
    private val entryUpdateMutex = Mutex()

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

    private val _artworks = MutableStateFlow<Map<String, EntryArtworkBundle>>(emptyMap())
    val artworks: StateFlow<Map<String, EntryArtworkBundle>> = _artworks.asStateFlow()

    private val _toastMessage = MutableStateFlow<String?>(null)
    val toastMessage: StateFlow<String?> = _toastMessage.asStateFlow()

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
        refreshLibrary()
    }

    fun refreshLibrary(forceArtworkRefresh: Boolean = false) {
        viewModelScope.launch {
            val merged = HubRepository.scanAndMergeLibrary(appCtx)
            _entries.value = merged
            preloadArtworks(merged)
            enrichMissingOnlineArtworks(merged, forceRefresh = forceArtworkRefresh)
        }
    }

    private suspend fun preloadArtworks(items: List<HubEntry>) {
        val map = HashMap<String, EntryArtworkBundle>(items.size)
        for (item in items) {
            map[item.id] = PrismArtworkCache.loadOrGenerate(appCtx, item)
        }
        _artworks.value = map
    }

    private fun enrichMissingOnlineArtworks(items: List<HubEntry>, forceRefresh: Boolean) {
        viewModelScope.launch {
            val sem = Semaphore(4)
            val targets = items.filter { item ->
                !item.isHidden && !item.isDemoSeed &&
                    (forceRefresh || item.customBackgroundPath.isNullOrBlank() ||
                        (item.section == HubSection.GAMES && item.customLogoPath.isNullOrBlank()))
            }
            if (targets.isEmpty()) return@launch

            var anyChanged = false
            targets.map { item ->
                async {
                    sem.withPermit {
                        val fetched = OnlineArtworkFetcher.fetchForEntry(appCtx, item, forceRefresh = forceRefresh)
                        val newBg = fetched.backgroundPath ?: item.customBackgroundPath
                        val newLogo = fetched.logoPath ?: item.customLogoPath
                        if (newBg != item.customBackgroundPath || newLogo != item.customLogoPath) {
                            anyChanged = true
                            val updated = item.copy(
                                customBackgroundPath = newBg,
                                customLogoPath = newLogo
                            )
                            val bundle = PrismArtworkCache.loadOrGenerate(appCtx, updated)
                            entryUpdateMutex.withLock {
                                val list = _entries.value.toMutableList()
                                val idx = list.indexOfFirst { it.id == updated.id }
                                if (idx >= 0) {
                                    list[idx] = updated
                                    _entries.value = list
                                }
                                _artworks.value = _artworks.value + (updated.id to bundle)
                            }
                        }
                    }
                }
            }.awaitAll()

            if (anyChanged) {
                HubRepository.saveLibrary(appCtx, _entries.value)
            }
        }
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

    fun saveEntry(entry: HubEntry) {
        viewModelScope.launch {
            val cur = _entries.value.toMutableList()
            val idx = cur.indexOfFirst { it.id == entry.id }
            if (idx >= 0) cur[idx] = entry else cur.add(0, entry)
            _entries.value = cur
            HubRepository.saveLibrary(appCtx, cur)
            val bundle = PrismArtworkCache.loadOrGenerate(appCtx, entry)
            _artworks.value = _artworks.value + (entry.id to bundle)
            _toastMessage.value = "${entry.title} salvo no PrismHub"
        }
    }

    fun removeEntry(entry: HubEntry) {
        viewModelScope.launch {
            val cur = _entries.value.toMutableList()
            if (entry.packageName != null || entry.isDemoSeed) {
                val idx = cur.indexOfFirst { it.id == entry.id }
                if (idx >= 0) cur[idx] = entry.copy(isHidden = true)
            } else {
                cur.removeAll { it.id == entry.id }
                ArtworkStorage.deleteFileIfInternal(appCtx, entry.customBackgroundPath)
                ArtworkStorage.deleteFileIfInternal(appCtx, entry.customLogoPath)
                ArtworkStorage.deleteFileIfInternal(appCtx, entry.customIconPath)
            }
            _entries.value = cur
            HubRepository.saveLibrary(appCtx, cur)
            _toastMessage.value = "${entry.title} removido da visualização"
        }
    }

    fun unhideAllEntries() {
        viewModelScope.launch {
            val cur = _entries.value.map { it.copy(isHidden = false) }
            _entries.value = cur
            HubRepository.saveLibrary(appCtx, cur)
            _toastMessage.value = "Itens ocultos restaurados"
        }
    }

    fun toggleFavorite(entry: HubEntry) {
        saveEntry(entry.copy(isFavorite = !entry.isFavorite))
    }

    fun launchEntry(entry: HubEntry) {
        val outcome = GameLauncher.launch(appCtx, entry)
        when (outcome) {
            is LaunchOutcome.Launched -> {
                val updated = entry.copy(
                    launchCount = entry.launchCount + 1,
                    lastPlayedEpochMs = System.currentTimeMillis()
                )
                viewModelScope.launch {
                    val cur = _entries.value.toMutableList()
                    val idx = cur.indexOfFirst { it.id == updated.id }
                    if (idx >= 0) {
                        cur[idx] = updated
                        _entries.value = cur
                        HubRepository.saveLibrary(appCtx, cur)
                    }
                }
            }
            is LaunchOutcome.InstallRequested -> {
                _toastMessage.value = "Instalando ${outcome.label}..."
            }
            is LaunchOutcome.Error -> {
                _toastMessage.value = outcome.message
            }
        }
    }

    fun clearToast() {
        _toastMessage.value = null
    }
}
