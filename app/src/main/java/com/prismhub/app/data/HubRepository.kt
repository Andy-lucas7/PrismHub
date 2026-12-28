package com.prismhub.app.data

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.pm.ResolveInfo
import android.util.AtomicFile
import android.util.Log
import androidx.datastore.core.handlers.ReplaceFileCorruptionHandler
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.io.IOException

/** An unreadable preferences file starts over with the defaults instead of crashing the app on every launch. */
private val Context.prismDataStore by preferencesDataStore(
    name = "prismhub_prefs",
    corruptionHandler = ReplaceFileCorruptionHandler { emptyPreferences() }
)

/** The saved preferences; a failed read (storage full or busy) gives the defaults. */
private val Context.prefs: Flow<Preferences>
    get() = prismDataStore.data.catch { if (it is IOException) emit(emptyPreferences()) else throw it }

/** Writes a preference; when storage refuses it, the choice only lasts for this session. */
private suspend fun Context.savePref(change: (MutablePreferences) -> Unit) {
    try {
        prismDataStore.edit { change(it) }
    } catch (e: IOException) {
        Log.w("PrismHub", "preferences not saved", e)
    }
}

data class LaunchableAppCandidate(
    val packageName: String,
    val label: String,
    val isOfficialStore: Boolean,
    val isCategoryGame: Boolean
)

object HubRepository {
    private val KEY_LAYOUT = stringPreferencesKey("hub_layout_mode")
    private val KEY_SHOW_DEMO = booleanPreferencesKey("show_demo_entries")

    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    val librarySortOrder: Comparator<HubEntry> =
        compareByDescending<HubEntry> { it.isFavorite }
            .thenByDescending { it.lastPlayedEpochMs }
            .thenBy { it.isDemoSeed }
            .thenBy { it.title.lowercase() }

    fun layoutModeFlow(context: Context): Flow<HubLayoutMode> =
        context.prefs.map { prefs ->
            val raw = prefs[KEY_LAYOUT]
            HubLayoutMode.entries.firstOrNull { it.name == raw } ?: HubLayoutMode.PS5
        }

    suspend fun setLayoutMode(context: Context, mode: HubLayoutMode) {
        context.savePref { it[KEY_LAYOUT] = mode.name }
    }

    private val KEY_SOUNDS = booleanPreferencesKey("ui_sounds")

    private val KEY_SOUND_THEME = stringPreferencesKey("ui_sound_theme")

    /** Moderno by default; someone who had turned the old sounds off keeps them off. */
    fun soundThemeFlow(context: Context): Flow<com.prismhub.app.audio.SoundTheme> =
        context.prefs.map { prefs ->
            val raw = prefs[KEY_SOUND_THEME]
            com.prismhub.app.audio.SoundTheme.entries.firstOrNull { it.name == raw }
                ?: if (prefs[KEY_SOUNDS] == false) com.prismhub.app.audio.SoundTheme.OFF
                else com.prismhub.app.audio.SoundTheme.MODERN
        }

    suspend fun setSoundTheme(context: Context, theme: com.prismhub.app.audio.SoundTheme) {
        context.savePref { it[KEY_SOUND_THEME] = theme.name }
    }

    private val KEY_SGDB = stringPreferencesKey("steamgriddb_api_key")

    /** The user's own SteamGridDB API key (stored only in this app's private DataStore). */
    fun steamGridDbKeyFlow(context: Context): Flow<String> =
        context.prefs.map { prefs -> prefs[KEY_SGDB].orEmpty() }

    suspend fun setSteamGridDbKey(context: Context, key: String) {
        context.savePref { if (key.isBlank()) it.remove(KEY_SGDB) else it[KEY_SGDB] = key.trim() }
    }

    fun showDemoFlow(context: Context): Flow<Boolean> =
        context.prefs.map { prefs -> prefs[KEY_SHOW_DEMO] ?: false }

    suspend fun setShowDemo(context: Context, show: Boolean) {
        context.savePref { it[KEY_SHOW_DEMO] = show }
    }

    private fun libraryFile(context: Context): AtomicFile =
        AtomicFile(File(context.filesDir, "prism_library.json"))

    /**
     * Reads the saved library. A file that cannot be decoded is moved aside (never overwritten),
     * so a corrupt write or an incompatible schema can be recovered by hand instead of silently wiping the library.
     */
    suspend fun loadSavedLibrary(context: Context): List<HubEntry> = withContext(Dispatchers.IO) {
        val file = libraryFile(context)
        if (!file.baseFile.exists()) return@withContext emptyList()
        runCatching {
            json.decodeFromString<List<HubEntry>>(file.readFully().decodeToString())
        }.getOrElse {
            val backup = File(context.filesDir, "prism_library.corrupt-${System.currentTimeMillis()}.json")
            file.baseFile.renameTo(backup)
            emptyList()
        }
    }

    /** Atomic write: readers see either the old or the new file, never a partial one. */
    suspend fun saveLibrary(context: Context, entries: List<HubEntry>) = withContext(Dispatchers.IO) {
        val file = libraryFile(context)
        val bytes = json.encodeToString(entries).encodeToByteArray()
        // Storage full: the previous file stays as it was and the hub goes on with what is in memory
        try {
            val out = file.startWrite()
            try {
                out.write(bytes)
                file.finishWrite(out)
            } catch (e: IOException) {
                file.failWrite(out)
                throw e
            }
        } catch (e: IOException) {
            Log.w("PrismHub", "library not saved", e)
        }
    }

    private fun queryLauncherActivities(pm: PackageManager): List<ResolveInfo> =
        pm.queryIntentActivities(
            Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER),
            PackageManager.ResolveInfoFlags.of(0L)
        )

    private fun isGameApp(appInfo: ApplicationInfo): Boolean =
        appInfo.category == ApplicationInfo.CATEGORY_GAME ||
            @Suppress("DEPRECATION")
            ((appInfo.flags and ApplicationInfo.FLAG_IS_GAME) != 0)

    /**
     * Merges installed launcher apps into [saved] (the in-memory library, the single source of truth).
     * Pure merge: the caller persists the result under its own lock, so a scan can never race a user edit.
     */
    suspend fun scanAndMergeLibrary(context: Context, saved: List<HubEntry>): List<HubEntry> = withContext(Dispatchers.IO) {
        val savedById = saved.associateBy { it.id }
        // A user-created entry wins over an auto-scanned one for the same package (no duplicates).
        val savedByPkg = HashMap<String, HubEntry>()
        for (item in saved) {
            val pkg = item.packageName?.takeIf { it.isNotBlank() } ?: continue
            val current = savedByPkg[pkg]
            if (current == null || (current.id.startsWith("pkg:") && !item.id.startsWith("pkg:"))) {
                savedByPkg[pkg] = item
            }
        }

        val pm = context.packageManager
        val selfPkg = context.packageName
        val installedPackages = HashSet<String>()
        val merged = LinkedHashMap<String, HubEntry>()

        for (ri in queryLauncherActivities(pm)) {
            val pkg = ri.activityInfo?.packageName ?: continue
            if (pkg == selfPkg || !installedPackages.add(pkg)) continue

            val appInfo = ri.activityInfo.applicationInfo
            val label = runCatching { ri.loadLabel(pm).toString() }
                .getOrNull()
                ?.takeIf { it.isNotBlank() }
                ?: pkg

            val classified = CategoryClassifier.classify(
                AppClassificationInput(
                    packageName = pkg,
                    appLabel = label,
                    isCategoryGame = isGameApp(appInfo),
                    installerPackage = resolveInstallerPackage(pm, pkg)
                )
            )

            val existing = savedByPkg[pkg]
            if (existing != null) {
                if (existing.id.startsWith("pkg:") && !existing.isUserCustomized) {
                    // Untouched auto-scanned entries follow fresh classification so false positives get purged
                    if (classified != null) {
                        merged[existing.id] = existing.copy(
                            title = label,
                            section = classified.section,
                            sourceOrigin = classified.sourceOrigin,
                            consolePlatform = existing.consolePlatform ?: classified.consolePlatform,
                            isInstalled = true
                        )
                    }
                } else {
                    // User-created or user-edited entries keep their title, section & metadata
                    merged[existing.id] = existing.copy(isInstalled = true)
                }
            } else if (classified != null) {
                val id = "pkg:$pkg"
                merged[id] = HubEntry(
                    id = id,
                    title = label,
                    packageName = pkg,
                    section = classified.section,
                    sourceOrigin = classified.sourceOrigin,
                    consolePlatform = classified.consolePlatform,
                    isInstalled = true
                )
            }
        }

        // Preserve user-added entries (recomp APKs, console games, custom paths) and update install state
        for (item in saved) {
            if (item.isDemoSeed || merged.containsKey(item.id)) continue
            // Auto entries only live while installed; one shadowed by a custom entry is dropped (no duplicates).
            if (item.id.startsWith("pkg:")) continue
            val pkg = item.packageName
            val installed = pkg != null && pkg in installedPackages
            merged[item.id] = item.copy(isInstalled = installed)
        }

        val showDemos = showDemoFlow(context).first()
        val realCount = merged.values.count { !it.isHidden }
        val finalResult = if (showDemos && realCount == 0) {
            val demos = buildDemoShowcaseEntries().filterNot { demo ->
                val overridden = savedById[demo.id]
                overridden?.isHidden == true || merged.containsKey(demo.id)
            }
            merged.values.toList() + demos.map { demo -> savedById[demo.id] ?: demo }
        } else {
            merged.values.toList()
        }

        finalResult.sortedWith(librarySortOrder)
    }

    suspend fun listAllLaunchableCandidates(context: Context): List<LaunchableAppCandidate> =
        withContext(Dispatchers.IO) {
            val pm = context.packageManager
            val selfPkg = context.packageName
            val seen = HashSet<String>()
            val out = ArrayList<LaunchableAppCandidate>()
            for (ri in queryLauncherActivities(pm)) {
                val pkg = ri.activityInfo?.packageName ?: continue
                if (pkg == selfPkg || !seen.add(pkg)) continue
                val appInfo = ri.activityInfo.applicationInfo
                val label = runCatching { ri.loadLabel(pm).toString() }.getOrNull().orEmpty().ifBlank { pkg }
                val installer = resolveInstallerPackage(pm, pkg)
                val isStore = !installer.isNullOrBlank() && installer.lowercase() in KnownCatalog.OFFICIAL_STORE_INSTALLERS
                out.add(LaunchableAppCandidate(pkg, label, isStore, isGameApp(appInfo)))
            }
            // Games first, then everything else alphabetically
            out.sortedWith(
                compareByDescending<LaunchableAppCandidate> { it.isCategoryGame }
                    .thenBy { it.label.lowercase() }
            )
        }

    private fun resolveInstallerPackage(pm: PackageManager, pkg: String): String? =
        runCatching { pm.getInstallSourceInfo(pkg).installingPackageName }.getOrNull()

    fun buildDemoShowcaseEntries(): List<HubEntry> = listOf(
        HubEntry(
            id = "demo:zelda_recomp",
            title = "Zelda 64: Recompiled",
            apkPathOrUri = "/storage/emulated/0/Games/Ports/Zelda64Recomp-arm64.apk",
            section = HubSection.GAMES,
            sourceOrigin = SourceOrigin.RECOMP_PORT_APK,
            primaryColorArgb = 0xFF2563EB.toInt(),
            secondaryColorArgb = 0xFF0EA5E9.toInt(),
            isInstalled = false,
            isFavorite = true,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:ship_harkinian",
            title = "Ship of Harkinian",
            apkPathOrUri = "/storage/emulated/0/Games/Ports/SoH-Android.apk",
            section = HubSection.GAMES,
            sourceOrigin = SourceOrigin.RECOMP_PORT_APK,
            primaryColorArgb = 0xFF10B981.toInt(),
            secondaryColorArgb = 0xFF047857.toInt(),
            isInstalled = false,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:hub_gamehub",
            title = "GameHub",
            packageName = "com.xiaoji.egggame",
            section = HubSection.HUBS,
            sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
            primaryColorArgb = 0xFF38BDF8.toInt(),
            secondaryColorArgb = 0xFF6366F1.toInt(),
            isInstalled = false,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:hub_gamenative",
            title = "GameNative",
            packageName = "app.gamenative",
            section = HubSection.HUBS,
            sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
            primaryColorArgb = 0xFFA855F7.toInt(),
            secondaryColorArgb = 0xFF3B82F6.toInt(),
            isInstalled = false,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:emu_eden",
            title = "Eden",
            packageName = "dev.eden.eden_emulator",
            section = HubSection.EMULATORS,
            sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
            consolePlatform = ConsolePlatform.SWITCH_1,
            primaryColorArgb = 0xFFE60012.toInt(),
            secondaryColorArgb = 0xFF00B4D8.toInt(),
            isInstalled = false,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:emu_winlator",
            title = "Winlator",
            packageName = "com.winlator",
            section = HubSection.EMULATORS,
            sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
            consolePlatform = ConsolePlatform.PC,
            primaryColorArgb = 0xFF38BDF8.toInt(),
            secondaryColorArgb = 0xFF818CF8.toInt(),
            isInstalled = false,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:emu_rpcsx",
            title = "RPCSX",
            packageName = "net.rpcsx",
            section = HubSection.EMULATORS,
            sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
            consolePlatform = ConsolePlatform.PS3,
            primaryColorArgb = 0xFF2563EB.toInt(),
            secondaryColorArgb = 0xFF1E40AF.toInt(),
            isInstalled = false,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:emu_shadps4",
            title = "ShadPS4",
            packageName = "net.shadps4",
            section = HubSection.EMULATORS,
            sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
            consolePlatform = ConsolePlatform.PS4,
            primaryColorArgb = 0xFF3B82F6.toInt(),
            secondaryColorArgb = 0xFF6366F1.toInt(),
            isInstalled = false,
            isDemoSeed = true
        ),
        HubEntry(
            id = "demo:console_nsw2_game",
            title = "Metroid Prime 4: Beyond",
            section = HubSection.CONSOLES,
            sourceOrigin = SourceOrigin.CONSOLE_GAME,
            consolePlatform = ConsolePlatform.SWITCH_2,
            primaryColorArgb = 0xFFFF3B30.toInt(),
            secondaryColorArgb = 0xFF38BDF8.toInt(),
            isInstalled = false,
            isDemoSeed = true
        )
    )
}
