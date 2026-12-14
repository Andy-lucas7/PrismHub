package com.prismhub.app.data

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Build
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File

private val Context.prismDataStore by preferencesDataStore(name = "prismhub_prefs")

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
        prettyPrint = true
        encodeDefaults = true
    }

    fun layoutModeFlow(context: Context): Flow<HubLayoutMode> =
        context.prismDataStore.data.map { prefs ->
            val raw = prefs[KEY_LAYOUT]
            HubLayoutMode.entries.firstOrNull { it.name == raw } ?: HubLayoutMode.PS5
        }

    suspend fun setLayoutMode(context: Context, mode: HubLayoutMode) {
        context.prismDataStore.edit { it[KEY_LAYOUT] = mode.name }
    }

    private val KEY_SOUNDS = booleanPreferencesKey("ui_sounds")

    private val KEY_SOUND_THEME = stringPreferencesKey("ui_sound_theme")

    /** Moderno by default; someone who had turned the old sounds off keeps them off. */
    fun soundThemeFlow(context: Context): Flow<com.prismhub.app.audio.SoundTheme> =
        context.prismDataStore.data.map { prefs ->
            val raw = prefs[KEY_SOUND_THEME]
            com.prismhub.app.audio.SoundTheme.entries.firstOrNull { it.name == raw }
                ?: if (prefs[KEY_SOUNDS] == false) com.prismhub.app.audio.SoundTheme.OFF
                else com.prismhub.app.audio.SoundTheme.MODERN
        }

    suspend fun setSoundTheme(context: Context, theme: com.prismhub.app.audio.SoundTheme) {
        context.prismDataStore.edit { it[KEY_SOUND_THEME] = theme.name }
    }

    private val KEY_SGDB = stringPreferencesKey("steamgriddb_api_key")

    /** The user's own SteamGridDB API key (stored only in this app's private DataStore). */
    fun steamGridDbKeyFlow(context: Context): Flow<String> =
        context.prismDataStore.data.map { prefs -> prefs[KEY_SGDB].orEmpty() }

    suspend fun setSteamGridDbKey(context: Context, key: String) {
        context.prismDataStore.edit { if (key.isBlank()) it.remove(KEY_SGDB) else it[KEY_SGDB] = key.trim() }
    }

    fun showDemoFlow(context: Context): Flow<Boolean> =
        context.prismDataStore.data.map { prefs -> prefs[KEY_SHOW_DEMO] ?: false }

    suspend fun setShowDemo(context: Context, show: Boolean) {
        context.prismDataStore.edit { it[KEY_SHOW_DEMO] = show }
    }

    private fun libraryFile(context: Context): File =
        File(context.filesDir, "prism_library.json")

    suspend fun loadSavedLibrary(context: Context): List<HubEntry> = withContext(Dispatchers.IO) {
        val file = libraryFile(context)
        if (!file.exists()) return@withContext emptyList()
        runCatching {
            json.decodeFromString<List<HubEntry>>(file.readText())
        }.getOrDefault(emptyList())
    }

    suspend fun saveLibrary(context: Context, entries: List<HubEntry>) = withContext(Dispatchers.IO) {
        runCatching {
            val file = libraryFile(context)
            val tmp = File(context.filesDir, "prism_library.json.tmp")
            tmp.writeText(json.encodeToString(entries))
            // renameTo replaces atomically on Android's filesystems; deleting first could lose
            // the whole library if the process died between the two calls.
            if (!tmp.renameTo(file)) {
                file.writeText(tmp.readText())
                tmp.delete()
            }
        }
    }

    suspend fun scanAndMergeLibrary(context: Context): List<HubEntry> = withContext(Dispatchers.IO) {
        val saved = loadSavedLibrary(context)
        val savedById = saved.associateBy { it.id }
        // When a package has both an auto-scanned ("pkg:") and a user-created entry, the user's
        // entry wins; otherwise the package showed up twice in the library.
        val savedByPkg = saved
            .filter { !it.packageName.isNullOrBlank() && !it.isDemoSeed }
            .sortedBy { if (it.id.startsWith("pkg:")) 1 else 0 }
            .reversed()
            .associateBy { it.packageName!! }
        val customPkgs = saved.filter { !it.id.startsWith("pkg:") && !it.isDemoSeed }
            .mapNotNull { it.packageName }.toSet()

        val pm = context.packageManager
        val selfPkg = context.packageName
        val launcherIntent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        val resolveInfos = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            pm.queryIntentActivities(launcherIntent, PackageManager.ResolveInfoFlags.of(0L))
        } else {
            @Suppress("DEPRECATION")
            pm.queryIntentActivities(launcherIntent, 0)
        }

        val installedPackages = HashSet<String>()
        val merged = LinkedHashMap<String, HubEntry>()

        for (ri in resolveInfos) {
            val pkg = ri.activityInfo?.packageName ?: continue
            if (pkg == selfPkg || !installedPackages.add(pkg)) continue

            val appInfo = ri.activityInfo.applicationInfo
            val label = runCatching { ri.loadLabel(pm).toString() }
                .getOrNull()
                ?.takeIf { it.isNotBlank() }
                ?: pkg

            val isGame = (appInfo.category == ApplicationInfo.CATEGORY_GAME) ||
                @Suppress("DEPRECATION")
                ((appInfo.flags and ApplicationInfo.FLAG_IS_GAME) != 0)

            val installer = resolveInstallerPackage(pm, pkg)
            val classified = CategoryClassifier.classify(
                AppClassificationInput(
                    packageName = pkg,
                    appLabel = label,
                    isCategoryGame = isGame,
                    installerPackage = installer
                )
            )

            val existing = savedByPkg[pkg]
            if (existing != null) {
                if (existing.id.startsWith("pkg:") && pkg !in customPkgs) {
                    // Auto-scanned entries always follow fresh classification so false positives get purged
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
                    // User-created custom entries keep user-chosen section & metadata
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
            if (item.isDemoSeed || item.id.startsWith("pkg:")) continue
            if (!merged.containsKey(item.id)) {
                val installed = item.packageName?.let { it in installedPackages } ?: false
                merged[item.id] = item.copy(isInstalled = installed)
            }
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

        saveLibrary(context, finalResult)
        finalResult.sortedWith(
            compareByDescending<HubEntry> { it.isFavorite }
                .thenByDescending { it.lastPlayedEpochMs }
                .thenBy { it.isDemoSeed }
                .thenBy { it.title.lowercase() }
        )
    }

    suspend fun listAllLaunchableCandidates(context: Context): List<LaunchableAppCandidate> =
        withContext(Dispatchers.IO) {
            val pm = context.packageManager
            val selfPkg = context.packageName
            val launcherIntent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            val resolveInfos = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.queryIntentActivities(launcherIntent, PackageManager.ResolveInfoFlags.of(0L))
            } else {
                @Suppress("DEPRECATION")
                pm.queryIntentActivities(launcherIntent, 0)
            }

            val seen = HashSet<String>()
            val out = ArrayList<LaunchableAppCandidate>()
            for (ri in resolveInfos) {
                val pkg = ri.activityInfo?.packageName ?: continue
                if (pkg == selfPkg || !seen.add(pkg)) continue
                val appInfo = ri.activityInfo.applicationInfo
                val label = runCatching { ri.loadLabel(pm).toString() }.getOrNull().orEmpty().ifBlank { pkg }
                val isGame = (appInfo.category == ApplicationInfo.CATEGORY_GAME) ||
                    @Suppress("DEPRECATION")
                    ((appInfo.flags and ApplicationInfo.FLAG_IS_GAME) != 0)
                val installer = resolveInstallerPackage(pm, pkg)
                val isStore = !installer.isNullOrBlank() && installer.lowercase() in KnownCatalog.OFFICIAL_STORE_INSTALLERS
                out.add(LaunchableAppCandidate(pkg, label, isStore, isGame))
            }
            // Games first, then everything else alphabetically
            out.sortedWith(
                compareByDescending<LaunchableAppCandidate> { it.isCategoryGame }
                    .thenBy { it.label.lowercase() }
            )
        }

    private fun resolveInstallerPackage(pm: PackageManager, pkg: String): String? {
        return runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                pm.getInstallSourceInfo(pkg).installingPackageName
            } else {
                @Suppress("DEPRECATION")
                pm.getInstallerPackageName(pkg)
            }
        }.getOrNull()
    }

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
