package com.prismhub.app.data

import com.prismhub.app.model.ConsolePlatform

data class EmulatorCatalogSpec(
    val packageTokens: List<String>,
    val labelPrefixes: List<String> = emptyList(),
    val consolePlatform: ConsolePlatform,
    val displayHint: String,
    /** Other consoles the same emulator also runs (multi-system emulators). */
    val alsoRuns: List<ConsolePlatform> = emptyList()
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

    val RECOMP_PORT_INSTALLERS: Set<String> = setOf(
        "io.github.kalasyan.recompa"
    )

    val EXCLUDED_NON_GAME_PREFIXES: List<String> = listOf(
        "com.facebook.", "com.instagram.", "com.whatsapp", "com.discord",
        "com.spotify.", "com.netflix.", "com.disney.", "tv.twitch.",
        "com.amazon.mshop", "com.amazon.dee", "com.google.android.",
        "com.samsung.android.app.", "com.samsung.android.bixby", "com.samsung.android.oneconnect",
        "com.samsung.android.spay", "com.samsung.android.goodlock", "com.samsung.systemui.",
        "com.samsung.android.themedesigner", "com.samsung.android.pentastic", "com.samsung.android.qstuner",
        "com.samsung.android.soundassistant", "com.samsung.android.memoryguardian", "com.samsung.android.thermalguardian",
        "com.samsung.android.appbooster", "com.samsung.android.scan3d", "com.android.samsung.",
        "com.sec.android.", "com.sec.penup", "org.kustom.", "com.example.prismlock",
        "moe.shizuku.", "ru.zdevs.", "com.openai.", "com.anthropic.", "com.linkedin.",
        "com.ubercab", "com.mercadolibre", "com.mercadopago", "com.shopee.", "com.alibaba.",
        "br.com.", "br.gov.", "com.picpay", "com.itau", "com.nu.production", "com.canva.",
        "com.adobe.", "jp.ne.ibis.", "jp.co.celsys.", "com.utorrent.", "com.github.android"
    )

    val EXTERNAL_HUB_SPECS: List<HubCatalogSpec> = listOf(
        HubCatalogSpec(listOf("com.epicgames.portal"), "Epic Games"),
        HubCatalogSpec(listOf("io.github.kalasyan.recompa"), "Recompa"),
        HubCatalogSpec(listOf("com.valvesoftware.android.steam.community"), "Steam"),
        HubCatalogSpec(listOf("com.valvesoftware.steamlink"), "Steam Link"),
        HubCatalogSpec(listOf("com.samsung.android.game.gamehome"), "Gaming Hub"),
        HubCatalogSpec(listOf("com.xiaoji.egggame", "com.xiaoji.gamehub", "com.gamesir.gamehub"), "GameHub"),
        HubCatalogSpec(listOf("app.gamenative", "com.gamenative"), "GameNative"),
        HubCatalogSpec(listOf("com.limelight", "com.moonlight", "artemis"), "Moonlight / Artemis"),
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
        EmulatorCatalogSpec(
            packageTokens = listOf("unknown.none.nx2android", "nx2android", "switch2", "yuzu2", "sudachi2", "citron2"),
            labelPrefixes = listOf("nx2", "switch 2", "switch2"),
            consolePlatform = ConsolePlatform.SWITCH_2,
            displayHint = "Switch 2"
        ),
        // Switch 1
        EmulatorCatalogSpec(
            packageTokens = listOf(
                "dev.eden.", "org.yuzu.", "org.sudachi.", "org.citron.",
                "skyline.emu", "org.suyu.", "org.uzuy.", "org.ryujinx",
                "dev.kenjinx", "com.xiaoji.eggns"
            ),
            labelPrefixes = listOf("eden", "sudachi", "citron", "yuzu", "skyline", "ryujinx", "suyu", "uzuy"),
            consolePlatform = ConsolePlatform.SWITCH_1,
            displayHint = "Nintendo Switch"
        ),
        // PC / Windows
        EmulatorCatalogSpec(
            packageTokens = listOf(
                "dev.horizonlab.horizon", "horizon.emu", "com.winlator",
                "brunodev85.winlator", "com.micewine", "micewine", "mobox",
                "box64droid", "exagear"
            ),
            labelPrefixes = listOf("winlator", "horizon", "micewine", "mobox"),
            consolePlatform = ConsolePlatform.PC,
            displayHint = "PC / Windows"
        ),
        // PS3
        EmulatorCatalogSpec(
            packageTokens = listOf("net.rpcsx", "org.rpcs3", "aenu.aps3e"),
            labelPrefixes = listOf("rpcsx", "rpcs3", "aps3e"),
            consolePlatform = ConsolePlatform.PS3,
            displayHint = "PlayStation 3"
        ),
        // PS4
        EmulatorCatalogSpec(
            packageTokens = listOf("net.shadps4", "org.shadps4"),
            labelPrefixes = listOf("shadps4"),
            consolePlatform = ConsolePlatform.PS4,
            displayHint = "PlayStation 4"
        ),
        // PS2
        EmulatorCatalogSpec(
            packageTokens = listOf("xyz.aethersx2.android", "nethersx2"),
            labelPrefixes = listOf("nethersx2", "aethersx2"),
            consolePlatform = ConsolePlatform.PS2,
            displayHint = "PlayStation 2"
        ),
        // Classic consoles and handhelds, one spec per emulator family
        EmulatorCatalogSpec(
            packageTokens = listOf("com.retroarch"),
            labelPrefixes = listOf("retroarch"),
            consolePlatform = ConsolePlatform.ARCADE,
            displayHint = "RetroArch",
            alsoRuns = listOf(ConsolePlatform.NES, ConsolePlatform.SNES, ConsolePlatform.N64, ConsolePlatform.GB, ConsolePlatform.GBC, ConsolePlatform.GBA, ConsolePlatform.NDS, ConsolePlatform.PS1, ConsolePlatform.PSP, ConsolePlatform.MASTER_SYSTEM, ConsolePlatform.MEGA_DRIVE, ConsolePlatform.SATURN, ConsolePlatform.DREAMCAST, ConsolePlatform.NEO_GEO, ConsolePlatform.ATARI_2600)
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.swordfish.lemuroid", "com.lemuroid"),
            labelPrefixes = listOf("lemuroid"),
            consolePlatform = ConsolePlatform.NES,
            displayHint = "Lemuroid",
            alsoRuns = listOf(ConsolePlatform.SNES, ConsolePlatform.N64, ConsolePlatform.GB, ConsolePlatform.GBC, ConsolePlatform.GBA, ConsolePlatform.NDS, ConsolePlatform.PS1, ConsolePlatform.PSP, ConsolePlatform.MASTER_SYSTEM, ConsolePlatform.MEGA_DRIVE, ConsolePlatform.ARCADE, ConsolePlatform.ATARI_2600, ConsolePlatform.NEO_GEO)
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("org.dolphinemu"),
            labelPrefixes = listOf("dolphin"),
            consolePlatform = ConsolePlatform.GAMECUBE,
            displayHint = "Dolphin",
            alsoRuns = listOf(ConsolePlatform.WII)
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("info.cemu"),
            labelPrefixes = listOf("cemu"),
            consolePlatform = ConsolePlatform.WII_U,
            displayHint = "Cemu"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("org.citra", "org.citra.emu", "org.azahar", "io.github.lime3ds"),
            labelPrefixes = listOf("azahar", "citra", "lime3ds"),
            consolePlatform = ConsolePlatform.N3DS,
            displayHint = "3DS"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("me.magnum.melonds", "com.dsemu.drastic"),
            labelPrefixes = listOf("melonds", "drastic"),
            consolePlatform = ConsolePlatform.NDS,
            displayHint = "DS"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("org.mupen64plusae", "com.m64.fx.plus.emulate"),
            labelPrefixes = listOf("mupen64", "m64plus"),
            consolePlatform = ConsolePlatform.N64,
            displayHint = "Nintendo 64"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.snes9x"),
            labelPrefixes = listOf("snes9x"),
            consolePlatform = ConsolePlatform.SNES,
            displayHint = "Super Nintendo"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.nesoid"),
            labelPrefixes = listOf("nesoid", "nes.emu"),
            consolePlatform = ConsolePlatform.NES,
            displayHint = "Nintendo"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.fastemulator.gba", "io.mgba", "com.github.mgba"),
            labelPrefixes = listOf("my boy", "mgba", "gba.emu"),
            consolePlatform = ConsolePlatform.GBA,
            displayHint = "Game Boy Advance",
            alsoRuns = listOf(ConsolePlatform.GB, ConsolePlatform.GBC)
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("it.dbtecno.pizzaboy"),
            labelPrefixes = listOf("pizza boy", "my oldboy", "gbc.emu"),
            consolePlatform = ConsolePlatform.GBC,
            displayHint = "Game Boy Color",
            alsoRuns = listOf(ConsolePlatform.GB)
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.github.stenzek.duckstation", "com.epsxe.", "com.emulator.fpse"),
            labelPrefixes = listOf("duckstation", "epsxe", "fpse"),
            consolePlatform = ConsolePlatform.PS1,
            displayHint = "PlayStation"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("org.ppsspp"),
            labelPrefixes = listOf("ppsspp"),
            consolePlatform = ConsolePlatform.PSP,
            displayHint = "PSP"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("org.vita3k"),
            labelPrefixes = listOf("vita3k"),
            consolePlatform = ConsolePlatform.VITA,
            displayHint = "PS Vita"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.flycast.emulator", "com.reicast.emulator"),
            labelPrefixes = listOf("flycast", "reicast"),
            consolePlatform = ConsolePlatform.DREAMCAST,
            displayHint = "Dreamcast"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("org.uoyabause"),
            labelPrefixes = listOf("yaba sanshiro", "uoyabause", "saturn.emu"),
            consolePlatform = ConsolePlatform.SATURN,
            displayHint = "Saturn"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf(),
            labelPrefixes = listOf("md.emu"),
            consolePlatform = ConsolePlatform.MEGA_DRIVE,
            displayHint = "Mega Drive",
            alsoRuns = listOf(ConsolePlatform.MASTER_SYSTEM)
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.seleuco.mame4"),
            labelPrefixes = listOf("mame4"),
            consolePlatform = ConsolePlatform.ARCADE,
            displayHint = "Arcade",
            alsoRuns = listOf(ConsolePlatform.NEO_GEO)
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf(),
            labelPrefixes = listOf("neo.emu"),
            consolePlatform = ConsolePlatform.NEO_GEO,
            displayHint = "Neo Geo"
        ),
        EmulatorCatalogSpec(
            packageTokens = listOf("com.explusalpha."),
            labelPrefixes = listOf(),
            consolePlatform = ConsolePlatform.MEGA_DRIVE,
            displayHint = "EX emulators",
            alsoRuns = listOf(ConsolePlatform.NES, ConsolePlatform.SNES, ConsolePlatform.GBA, ConsolePlatform.GBC, ConsolePlatform.GB, ConsolePlatform.NEO_GEO, ConsolePlatform.SATURN, ConsolePlatform.MASTER_SYSTEM, ConsolePlatform.ATARI_2600)
        )
    )

    val RECOMP_PORT_PACKAGE_PREFIXES: List<String> = listOf(
        "org.nx2a.", "dev.ankanative.", "com.zelda64recomp", "io.github.zelda64recomp",
        "com.shipofharkinian", "com.twoship2harkinian", "com.sm64", "org.openmw",
        "in.celest.xash3d", "com.opentouchgaming.", "com.beloko.", "org.libsdl."
    )
}
