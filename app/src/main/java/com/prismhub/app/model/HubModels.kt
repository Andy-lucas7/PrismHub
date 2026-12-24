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
        subtitle = "Portátil e TV",
        accentPrimary = 0xFFE60012,
        accentSecondary = 0xFF00B4D8
    ),
    SWITCH_2(
        displayName = "Nintendo Switch 2",
        shortCode = "NSW 2",
        subtitle = "A nova geração",
        accentPrimary = 0xFFFF3B30,
        accentSecondary = 0xFF38BDF8
    ),
    PC(
        displayName = "PC Windows",
        shortCode = "PC",
        subtitle = "Winlator e Proton",
        accentPrimary = 0xFF38BDF8,
        accentSecondary = 0xFF818CF8
    ),
    PS3(
        displayName = "PlayStation 3",
        shortCode = "PS3",
        subtitle = "RPCSX e APS3E",
        accentPrimary = 0xFF2563EB,
        accentSecondary = 0xFF1E40AF
    ),
    PS4(
        displayName = "PlayStation 4",
        shortCode = "PS4",
        subtitle = "ShadPS4 e Remote Play",
        accentPrimary = 0xFF3B82F6,
        accentSecondary = 0xFF6366F1
    ),
    PS2(
        displayName = "PlayStation 2",
        shortCode = "PS2",
        subtitle = "NetherSX2",
        accentPrimary = 0xFF1D4ED8,
        accentSecondary = 0xFF0EA5E9
    ),
    /** Old catch-all category, kept so saved games still load; new picks use the consoles below. */
    RETRO(
        displayName = "Portáteis & Retro",
        shortCode = "RETRO",
        subtitle = "Vários consoles antigos",
        accentPrimary = 0xFFA855F7,
        accentSecondary = 0xFFEC4899
    ),
    WII_U(
        displayName = "Wii U",
        shortCode = "WII U",
        subtitle = "Tablet e TV",
        accentPrimary = 0xFF009AC7,
        accentSecondary = 0xFF2B2B2B
    ),
    WII(
        displayName = "Wii",
        shortCode = "WII",
        subtitle = "Controle de movimento",
        accentPrimary = 0xFF8FA3B8,
        accentSecondary = 0xFF38BDF8
    ),
    GAMECUBE(
        displayName = "GameCube",
        shortCode = "GC",
        subtitle = "Mesa da sala, 2001",
        accentPrimary = 0xFF6A5ACD,
        accentSecondary = 0xFF4338CA
    ),
    N64(
        displayName = "Nintendo 64",
        shortCode = "N64",
        subtitle = "Três pontas e 3D",
        accentPrimary = 0xFF16A34A,
        accentSecondary = 0xFFDC2626
    ),
    SNES(
        displayName = "Super Nintendo",
        shortCode = "SNES",
        subtitle = "16 bits",
        accentPrimary = 0xFF7C3AED,
        accentSecondary = 0xFF9CA3AF
    ),
    NES(
        displayName = "Nintendo",
        shortCode = "NES",
        subtitle = "8 bits",
        accentPrimary = 0xFFDC2626,
        accentSecondary = 0xFF6B7280
    ),
    N3DS(
        displayName = "Nintendo 3DS",
        shortCode = "3DS",
        subtitle = "Duas telas, 3D",
        accentPrimary = 0xFFE11D48,
        accentSecondary = 0xFF0EA5E9
    ),
    NDS(
        displayName = "Nintendo DS",
        shortCode = "DS",
        subtitle = "Duas telas",
        accentPrimary = 0xFF64748B,
        accentSecondary = 0xFF94A3B8
    ),
    GBA(
        displayName = "Game Boy Advance",
        shortCode = "GBA",
        subtitle = "Portátil 32 bits",
        accentPrimary = 0xFF4F46E5,
        accentSecondary = 0xFF7C3AED
    ),
    GBC(
        displayName = "Game Boy Color",
        shortCode = "GBC",
        subtitle = "Portátil colorido",
        accentPrimary = 0xFFF59E0B,
        accentSecondary = 0xFF10B981
    ),
    GB(
        displayName = "Game Boy",
        shortCode = "GB",
        subtitle = "O portátil clássico",
        accentPrimary = 0xFF65A30D,
        accentSecondary = 0xFF4D7C0F
    ),
    PS1(
        displayName = "PlayStation",
        shortCode = "PS1",
        subtitle = "A primeira PlayStation",
        accentPrimary = 0xFF6B7280,
        accentSecondary = 0xFF2563EB
    ),
    VITA(
        displayName = "PS Vita",
        shortCode = "VITA",
        subtitle = "Portátil da Sony",
        accentPrimary = 0xFF1E3A8A,
        accentSecondary = 0xFF0EA5E9
    ),
    PSP(
        displayName = "PSP",
        shortCode = "PSP",
        subtitle = "PlayStation Portable",
        accentPrimary = 0xFF111827,
        accentSecondary = 0xFF3B82F6
    ),
    DREAMCAST(
        displayName = "Dreamcast",
        shortCode = "DC",
        subtitle = "O último da Sega",
        accentPrimary = 0xFFEA580C,
        accentSecondary = 0xFF2563EB
    ),
    SATURN(
        displayName = "Saturn",
        shortCode = "SAT",
        subtitle = "32 bits da Sega",
        accentPrimary = 0xFF1F2937,
        accentSecondary = 0xFF6366F1
    ),
    MEGA_DRIVE(
        displayName = "Mega Drive",
        shortCode = "MD",
        subtitle = "Genesis, 16 bits",
        accentPrimary = 0xFF111111,
        accentSecondary = 0xFFDC2626
    ),
    MASTER_SYSTEM(
        displayName = "Master System",
        shortCode = "SMS",
        subtitle = "8 bits da Sega",
        accentPrimary = 0xFF991B1B,
        accentSecondary = 0xFF1F2937
    ),
    NEO_GEO(
        displayName = "Neo Geo",
        shortCode = "NEO",
        subtitle = "Arcade em casa",
        accentPrimary = 0xFFCA8A04,
        accentSecondary = 0xFF1F2937
    ),
    ARCADE(
        displayName = "Arcade",
        shortCode = "ARC",
        subtitle = "Fliperama e MAME",
        accentPrimary = 0xFFDB2777,
        accentSecondary = 0xFF7C3AED
    ),
    ATARI_2600(
        displayName = "Atari 2600",
        shortCode = "2600",
        subtitle = "O pioneiro",
        accentPrimary = 0xFFB45309,
        accentSecondary = 0xFF57534E
    );

    /** Maker, for grouping in the Consoles tab and the editor. */
    val brand: String
        get() = when (this) {
            SWITCH_1, SWITCH_2, WII_U, WII, GAMECUBE, N64, SNES, NES, N3DS, NDS, GBA, GBC, GB -> "Nintendo"
            PS4, PS3, PS2, PS1, VITA, PSP -> "Sony"
            DREAMCAST, SATURN, MEGA_DRIVE, MASTER_SYSTEM -> "Sega"
            PC -> "PC"
            NEO_GEO, ARCADE, ATARI_2600, RETRO -> "Outros"
        }

    companion object {
        /** Consoles offered in the app, grouped by maker (the old catch-all is left out). */
        val ordered: List<ConsolePlatform> = listOf(
            SWITCH_2, SWITCH_1, WII_U, WII, GAMECUBE, N64, SNES, NES, N3DS, NDS, GBA, GBC, GB,
            PS4, PS3, PS2, PS1, VITA, PSP,
            PC,
            DREAMCAST, SATURN, MEGA_DRIVE, MASTER_SYSTEM,
            NEO_GEO, ARCADE, ATARI_2600
        )
    }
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
    val primaryColorArgb: Int = 0xFF18181F.toInt(),
    val secondaryColorArgb: Int = 0xFF272732.toInt(),
    val isInstalled: Boolean = true,
    val isFavorite: Boolean = false,
    val isHidden: Boolean = false,
    val isDemoSeed: Boolean = false,
    /** Set when the user saved this entry in the editor: rescans keep its title/section instead of the app label. */
    val isUserCustomized: Boolean = false,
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
