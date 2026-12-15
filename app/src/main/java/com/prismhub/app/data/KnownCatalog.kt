package com.prismhub.app.data

import com.prismhub.app.model.ConsolePlatform

data class EmulatorCatalogSpec(
    val packageTokens: List<String>,
    val labelPrefixes: List<String> = emptyList(),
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
        // Retro & Handhelds
        EmulatorCatalogSpec(
            packageTokens = listOf(
                "org.dolphinemu", "org.ppsspp", "org.vita3k", "org.citra", "org.azahar",
                "io.github.lime3ds", "com.github.stenzek.duckstation", "me.magnum.melonds",
                "com.dsemu.drastic", "info.cemu", "com.retroarch",
                // N64, SNES/NES, Game Boy, Sega, Dreamcast, Saturn, arcade
                "org.mupen64plusae", "com.m64.fx.plus.emulate", "com.explusalpha.", "com.fastemulator.gba",
                "it.dbtecno.pizzaboy", "io.mgba", "com.github.mgba", "com.flycast.emulator", "com.reicast.emulator",
                "org.uoyabause", "com.seleuco.mame4", "com.epsxe.", "com.emulator.fpse", "com.lemuroid",
                "com.swordfish.lemuroid", "org.citra.emu", "skyline.emu", "com.nesoid", "com.snes9x"
            ),
            labelPrefixes = listOf(
                "dolphin", "ppsspp", "vita3k", "azahar", "citra", "duckstation", "melonds", "drastic", "retroarch",
                "mupen64", "m64plus", "snes9x", "my boy", "my oldboy", "pizza boy", "mgba", "flycast", "reicast",
                "yaba sanshiro", "uoyabause", "mame4", "epsxe", "fpse", "lemuroid", "md.emu", "nes.emu", "snes9x ex",
                "gba.emu", "gbc.emu", "saturn.emu", "neo.emu", "lime3ds"
            ),
            consolePlatform = ConsolePlatform.RETRO,
            displayHint = "Portáteis & Retro"
        )
    )

    val RECOMP_PORT_PACKAGE_PREFIXES: List<String> = listOf(
        "org.nx2a.", "dev.ankanative.", "com.zelda64recomp", "io.github.zelda64recomp",
        "com.shipofharkinian", "com.twoship2harkinian", "com.sm64", "org.openmw",
        "in.celest.xash3d", "com.opentouchgaming.", "com.beloko.", "org.libsdl."
    )
}
