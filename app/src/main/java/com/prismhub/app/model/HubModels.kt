package com.prismhub.app.model

import kotlinx.serialization.Serializable

@Serializable
enum class HubSection(val label: String) {
    GAMES("Jogos"),
    EMULATORS("Emuladores"),
    HUBS("Hubs"),
    CONSOLES("Consoles")
}

@Serializable
enum class HubLayoutMode(val label: String) {
    CAROUSEL("Carrossel"),
    PS5("Destaque"),
    GRID("Grade"),
    SHELF("Estante"),
    ORBIT("Órbita")
}

@Serializable
enum class SourceOrigin(val badgeLabel: String) {
    OFFICIAL_STORE("LOJA"),
    RECOMP_PORT_APK("PORT APK"),
    CONSOLE_GAME("CONSOLE"),
    SYSTEM_DETECTED("SISTEMA")
}

@Serializable
enum class ConsolePlatform(
    val displayName: String,
    val shortCode: String,
    val subtitle: String,
    val accentPrimary: Long,
    val accentSecondary: Long
) {
    SWITCH_1(
        displayName = "Nintendo Switch",
        shortCode = "NSW",
        subtitle = "Handheld & Docked · Horizon",
        accentPrimary = 0xFFE60012,
        accentSecondary = 0xFF00B4D8
    ),
    SWITCH_2(
        displayName = "Nintendo Switch 2",
        shortCode = "NSW 2",
        subtitle = "Next-Gen Hybrid · Switch 2",
        accentPrimary = 0xFFFF3B30,
        accentSecondary = 0xFF38BDF8
    ),
    PC(
        displayName = "PC Windows",
        shortCode = "PC",
        subtitle = "x86_64 Translation · Winlator & Proton",
        accentPrimary = 0xFF38BDF8,
        accentSecondary = 0xFF818CF8
    ),
    PS3(
        displayName = "PlayStation 3",
        shortCode = "PS3",
        subtitle = "Cell Broadband · RPCSX / APS3E",
        accentPrimary = 0xFF2563EB,
        accentSecondary = 0xFF1E40AF
    ),
    PS4(
        displayName = "PlayStation 4",
        shortCode = "PS4",
        subtitle = "Orbis x86 · ShadPS4 & Remote",
        accentPrimary = 0xFF3B82F6,
        accentSecondary = 0xFF6366F1
    ),
    PS2(
        displayName = "PlayStation 2",
        shortCode = "PS2",
        subtitle = "Emotion Engine · NetherSX2",
        accentPrimary = 0xFF1D4ED8,
        accentSecondary = 0xFF0EA5E9
    ),
    RETRO(
        displayName = "Portáteis & Retro",
        shortCode = "RETRO",
        subtitle = "PSP, Vita, DS, 3DS, GameCube, Wii, Wii U, PS1, N64, SNES, NES, Game Boy, GBA, Mega Drive, Saturn, Dreamcast, Neo Geo, Arcade",
        accentPrimary = 0xFFA855F7,
        accentSecondary = 0xFFEC4899
    )
}

@Serializable
data class HubEntry(
    val id: String,
    val title: String,
    val packageName: String? = null,
    val apkPathOrUri: String? = null,
    val romOrLaunchUri: String? = null,
    val targetEmulatorPackage: String? = null,
    val section: HubSection = HubSection.GAMES,
    val sourceOrigin: SourceOrigin = SourceOrigin.RECOMP_PORT_APK,
    val consolePlatform: ConsolePlatform? = null,
    val customBackgroundPath: String? = null,
    val customLogoPath: String? = null,
    val customIconPath: String? = null,
    val logoScale: Float = 1.0f,
    val logoVerticalBias: Float = 0.78f,
    val primaryColorArgb: Int = 0xFF18181F.toInt(),
    val secondaryColorArgb: Int = 0xFF272732.toInt(),
    val isInstalled: Boolean = true,
    val isFavorite: Boolean = false,
    val isHidden: Boolean = false,
    val isDemoSeed: Boolean = false,
    val lastPlayedEpochMs: Long = 0L,
    val launchCount: Int = 0,
    /** The user marked this as a port (shows the PORT / APK tags); never set automatically. */
    val showPortTag: Boolean = false,
    /** Logo over the grid cover: null = automatic (only when the cover has no logo printed on it). */
    val gridLogoOverlay: Boolean? = null
)

/**
 * Enforces the visual display rule:
 * - GRID shows Background + Logo/Name + Icon badge.
 * - CAROUSEL and PS5 show ONLY Background + Logo/Name (never an app icon).
 */
object CardDisplayPolicy {
    fun shouldShowIconOnCard(layoutMode: HubLayoutMode): Boolean = layoutMode == HubLayoutMode.GRID
}
