package com.prismhub.app.data

import com.prismhub.app.model.ConsolePlatform

data class EmulatorCatalogSpec(
    val packageTokens: List<String>,
    val consolePlatform: ConsolePlatform,
    val displayHint: String
)

data class HubCatalogSpec(
    val packageTokens: List<String>,
    val displayHint: String
)

object KnownCatalog {
    val OFFICIAL_STORE_INSTALLERS: Set<String> = setOf(
        "com.android.vending",
        "com.sec.android.app.samsungapps",
        "com.amazon.venezia",
        "com.epicgames.portal",
        "com.taptap",
        "com.taptap.global",
        "com.huawei.appmarket",
        "com.xiaomi.mipicks"
    )

    val EXTERNAL_HUB_SPECS: List<HubCatalogSpec> = listOf(
        HubCatalogSpec(listOf("com.xiaoji.egggame", "com.xiaoji.gamehub", "com.gamesir.gamehub", "gamehub"), "GameHub"),
        HubCatalogSpec(listOf("app.gamenative", "com.gamenative", "gamenative"), "GameNative"),
        HubCatalogSpec(listOf("com.valvesoftware.steamlink"), "Steam Link"),
        HubCatalogSpec(listOf("com.limelight", "artemis"), "Moonlight / Artemis"),
        HubCatalogSpec(listOf("com.nvidia.geforcenow"), "GeForce NOW"),
        HubCatalogSpec(listOf("com.gamepass", "com.microsoft.xcloud", "betterxcloud"), "Xbox Cloud"),
        HubCatalogSpec(listOf("psplay.grill.com", "com.grill.pxplay", "com.playstation.remoteplay"), "PS Remote / PXPlay"),
        HubCatalogSpec(listOf("tv.parsec.client"), "Parsec"),
        HubCatalogSpec(listOf("com.magneticchen.daijishou"), "Daijisho"),
        HubCatalogSpec(listOf("org.es_de.frontend"), "ES-DE"),
        HubCatalogSpec(listOf("com.pegasus"), "Pegasus")
    )

    val EMULATOR_SPECS: List<EmulatorCatalogSpec> = listOf(
        // Switch 2 (check before Switch 1 tokens)
        EmulatorCatalogSpec(listOf("switch2", "nsw2", "yuzu2", "sudachi2", "citron2"), ConsolePlatform.SWITCH_2, "Switch 2"),
        // Switch 1
        EmulatorCatalogSpec(
            listOf(
                "org.yuzu.yuzu_emu", "org.sudachi.sudachi_emu", "org.citron.citron_emu",
                "dev.eden.eden_emulator", "skyline.emu", "org.suyu.suyu_emu",
                "org.uzuy.uzuy_emu", "org.ryujinx", "dev.kenjinx", "com.xiaoji.eggns",
                "sudachi", "citron", "eden_emulator", "yuzu_emu", "ryujinx", "kenjinx"
            ),
            ConsolePlatform.SWITCH_1,
            "Nintendo Switch"
        ),
        // PC / Windows
        EmulatorCatalogSpec(
            listOf("com.winlator", "brunodev85.winlator", "winlator", "micewine", "com.micewine", "mobox", "horizon.emu", "box64droid", "exagear"),
            ConsolePlatform.PC,
            "PC / Windows"
        ),
        // PS3
        EmulatorCatalogSpec(
            listOf("net.rpcsx", "org.rpcs3", "rpcsx", "rpcs3", "aenu.aps3e", "aps3e"),
            ConsolePlatform.PS3,
            "PlayStation 3"
        ),
        // PS4
        EmulatorCatalogSpec(
            listOf("net.shadps4", "org.shadps4", "shadps4", "ps4emu"),
            ConsolePlatform.PS4,
            "PlayStation 4"
        ),
        // PS2
        EmulatorCatalogSpec(
            listOf("xyz.aethersx2.android", "nethersx2", "aethersx2"),
            ConsolePlatform.PS2,
            "PlayStation 2"
        ),
        // Retro & Handhelds
        EmulatorCatalogSpec(
            listOf(
                "org.dolphinemu", "org.ppsspp", "org.vita3k", "org.citra", "org.azahar",
                "io.github.lime3ds", "com.github.stenzek.duckstation", "me.magnum.melonds",
                "com.dsemu.drastic", "info.cemu", "com.retroarch"
            ),
            ConsolePlatform.RETRO,
            "Portáteis & Retro"
        )
    )

    val RECOMP_PORT_TOKENS: List<String> = listOf(
        "zelda64recomp", "recomp", "shipofharkinian", "2ship2harkinian", "harkinian",
        "sm64", "render96", "openmw", "xash3d", "dhewm3", "gzdoom", "quadtouch",
        "deltatouch", "zetatouch", "hollowknight", "silksong", "cuphead", "celeste",
        "balatro", "undertale", "deltarune", "sonicmania", "am2r", "crosscode",
        "blasphemous", "katana", "rainworld", "fallout", "fo2", "devilutionx",
        "openrct2", "openttd", "scummvm", "omw", "source.engine", "hl2", "portal",
        "ksp", "starfox", "perfectdark", "banjorecomp", "majoras", "oot"
    )
}
