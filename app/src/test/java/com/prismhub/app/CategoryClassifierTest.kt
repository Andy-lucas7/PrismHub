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
    }

    @Test
    fun sideloadedOrRecompApkClassifiesAsRecompPort() {
        val sideloaded = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "com.custom.mygame",
                appLabel = "My Indie Game",
                isCategoryGame = true,
                installerPackage = "com.google.android.packageinstaller"
            )
        )
        assertNotNull(sideloaded)
        assertEquals(HubSection.GAMES, sideloaded!!.section)
        assertEquals(SourceOrigin.RECOMP_PORT_APK, sideloaded.sourceOrigin)

        val recomp = CategoryClassifier.classify(
            AppClassificationInput(
                packageName = "com.zelda64recomp.android",
                appLabel = "Zelda 64 Recompiled",
                isCategoryGame = false,
                installerPackage = null
            )
        )
        assertNotNull(recomp)
        assertEquals(HubSection.GAMES, recomp!!.section)
        assertEquals(SourceOrigin.RECOMP_PORT_APK, recomp.sourceOrigin)
    }

    @Test
    fun emulatorsMapToExpectedConsolePlatforms() {
        val eden = CategoryClassifier.classify(
            AppClassificationInput("dev.eden.eden_emulator", "Eden", false, null)
        )
        assertEquals(HubSection.EMULATORS, eden?.section)
        assertEquals(ConsolePlatform.SWITCH_1, eden?.consolePlatform)

        val sw2 = CategoryClassifier.classify(
            AppClassificationInput("org.example.switch2emu", "Switch 2 Emu", false, null)
        )
        assertEquals(HubSection.EMULATORS, sw2?.section)
        assertEquals(ConsolePlatform.SWITCH_2, sw2?.consolePlatform)

        val winlator = CategoryClassifier.classify(
            AppClassificationInput("com.winlator.cmod", "Winlator", false, null)
        )
        assertEquals(HubSection.EMULATORS, winlator?.section)
        assertEquals(ConsolePlatform.PC, winlator?.consolePlatform)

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

    @Test
    fun regularUtilityAppIsIgnored() {
        val calc = CategoryClassifier.classify(
            AppClassificationInput("com.google.android.calculator", "Calculator", false, "com.android.vending")
        )
        assertNull(calc)
    }
}
