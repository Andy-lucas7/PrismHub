package com.prismhub.app

import com.prismhub.app.data.AppClassificationInput
import com.prismhub.app.data.CategoryClassifier
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class CategoryClassifierTest {

    @Test
    fun officialStoreGameClassifiesAsOfficialStore() {
        val result = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "com.playdigious.deadcells.mobile",
                appLabel = "Dead Cells",
                isCategoryGame = true,
                installerPackage = "com.android.vending"
            )
        )
        assertNotNull(result)
        assertEquals(HubSection.GAMES, result!!.section)
        assertEquals(SourceOrigin.OFFICIAL_STORE, result.sourceOrigin)

        val genshinSamsung = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "com.miHoYo.GI.samsung",
                appLabel = "Genshin Impact",
                isCategoryGame = true,
                installerPackage = "com.sec.android.app.samsungapps"
            )
        )
        assertEquals(HubSection.GAMES, genshinSamsung?.section)
        assertEquals(SourceOrigin.OFFICIAL_STORE, genshinSamsung?.sourceOrigin)
    }

    @Test
    fun facebookAndNonGameAppsAreNeverClassifiedAsGames() {
        val facebook = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "com.facebook.katana",
                appLabel = "Facebook",
                isCategoryGame = false,
                installerPackage = "com.android.vending"
            )
        )
        assertNull(facebook)

        val calc = CategoryClassifier.classify(
            AppClassificationInput("com.google.android.calculator", "Calculator", false, "com.android.vending")
        )
        assertNull(calc)
    }

    @Test
    fun epicGamesAndRecompaClassifyAsHubsWhileRecompaInstalledAppsClassifyAsRecompPorts() {
        val epicStore = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "com.epicgames.portal",
                appLabel = "Epic Games",
                isCategoryGame = false,
                installerPackage = "com.google.android.packageinstaller"
            )
        )
        assertEquals(HubSection.HUBS, epicStore?.section)

        val recompa = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "io.github.kalasyan.recompa",
                appLabel = "Recompa",
                isCategoryGame = false,
                installerPackage = "com.google.android.packageinstaller"
            )
        )
        assertEquals(HubSection.HUBS, recompa?.section)

        val recompaInstalledPort = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "dev.ankanative.android",
                appLabel = "Anka Port",
                isCategoryGame = false,
                installerPackage = "io.github.kalasyan.recompa"
            )
        )
        assertEquals(HubSection.GAMES, recompaInstalledPort?.section)
        assertEquals(SourceOrigin.RECOMP_PORT_APK, recompaInstalledPort?.sourceOrigin)

        val nx2aPort = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "org.nx2a.t0100a7c01b792000",
                appLabel = "Minecraft Dungeons II",
                isCategoryGame = false,
                installerPackage = null
            )
        )
        assertEquals(HubSection.GAMES, nx2aPort?.section)
        assertEquals(SourceOrigin.RECOMP_PORT_APK, nx2aPort?.sourceOrigin)
    }

    @Test
    fun emulatorsIncludingSpoofedBenchmarkPackagesMapToExpectedConsoles() {
        val edenSx2a = CategoryClassifier.classify(
            AppClassificationInput("dev.eden.nx2", "Eden SX2A", true, "com.google.android.packageinstaller")
        )
        assertEquals(HubSection.EMULATORS, edenSx2a?.section)
        assertEquals(ConsolePlatform.SWITCH_1, edenSx2a?.consolePlatform)

        val edenSpoof = CategoryClassifier.classify(
            AppClassificationInput("com.miHoYo.Yuanshen", "Eden Optimized", true, "com.google.android.packageinstaller")
        )
        assertEquals(HubSection.EMULATORS, edenSpoof?.section)
        assertEquals(ConsolePlatform.SWITCH_1, edenSpoof?.consolePlatform)

        val sw2 = CategoryClassifier.classify(
            AppClassificationInput("unknown.none.nx2android", "NX2", false, "com.google.android.packageinstaller")
        )
        assertEquals(HubSection.EMULATORS, sw2?.section)
        assertEquals(ConsolePlatform.SWITCH_2, sw2?.consolePlatform)

        val horizon = CategoryClassifier.classify(
            AppClassificationInput("dev.horizonlab.horizon", "Horizon", false, "com.google.android.packageinstaller")
        )
        assertEquals(HubSection.EMULATORS, horizon?.section)
        assertEquals(ConsolePlatform.PC, horizon?.consolePlatform)

        val rpcsx = CategoryClassifier.classify(
            AppClassificationInput("net.rpcsx.android", "RPCSX", false, null)
        )
        assertEquals(HubSection.EMULATORS, rpcsx?.section)
        assertEquals(ConsolePlatform.PS3, rpcsx?.consolePlatform)

        val shadps4 = CategoryClassifier.classify(
            AppClassificationInput("net.shadps4.android", "ShadPS4", false, null)
        )
        assertEquals(HubSection.EMULATORS, shadps4?.section)
        assertEquals(ConsolePlatform.PS4, shadps4?.consolePlatform)
    }

    @Test
    fun gameHubAndGameNativeClassifyAsHubs() {
        val gameHub = CategoryClassifier.classify(
            AppClassificationInput("com.xiaoji.egggame", "GameHub", false, "com.android.vending")
        )
        assertEquals(HubSection.HUBS, gameHub?.section)

        val gameNative = CategoryClassifier.classify(
            AppClassificationInput("app.gamenative", "GameNative", false, null)
        )
        assertEquals(HubSection.HUBS, gameNative?.section)
    }
}
