package com.prismhub.app.data

import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin

data class AppClassificationInput(
    val packageName: String,
    val appLabel: String,
    val isCategoryGame: Boolean,
    val installerPackage: String?
)

data class AppClassificationResult(
    val section: HubSection,
    val sourceOrigin: SourceOrigin,
    val consolePlatform: ConsolePlatform? = null
)

object CategoryClassifier {

    fun classify(input: AppClassificationInput): AppClassificationResult? {
        val pkgLower = input.packageName.lowercase()
        val labelLower = input.appLabel.lowercase()

        // 1. Check external game hubs (GameHub, GameNative, Steam Link, etc.)
        if (matchesHub(pkgLower, labelLower)) {
            return AppClassificationResult(
                section = HubSection.HUBS,
                sourceOrigin = SourceOrigin.SYSTEM_DETECTED
            )
        }

        // 2. Check emulators and map directly to their ConsolePlatform
        val emulatorConsole = matchEmulatorConsole(pkgLower, labelLower)
        if (emulatorConsole != null) {
            return AppClassificationResult(
                section = HubSection.EMULATORS,
                sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
                consolePlatform = emulatorConsole
            )
        }

        // 3. Check games & recomp/port APKs
        val isRecompPort = matchesRecompPort(pkgLower, labelLower)
        if (!input.isCategoryGame && !isRecompPort) {
            return null
        }

        val isFromStore = !input.installerPackage.isNullOrBlank() &&
            input.installerPackage.lowercase() in KnownCatalog.OFFICIAL_STORE_INSTALLERS

        val origin = if (isFromStore && !isRecompPort) {
            SourceOrigin.OFFICIAL_STORE
        } else {
            SourceOrigin.RECOMP_PORT_APK
        }

        return AppClassificationResult(
            section = HubSection.GAMES,
            sourceOrigin = origin
        )
    }

    fun matchesHub(pkgLower: String, labelLower: String): Boolean {
        return KnownCatalog.EXTERNAL_HUB_SPECS.any { spec ->
            spec.packageTokens.any { token ->
                pkgLower.contains(token) || (token.length >= 6 && labelLower.contains(token))
            }
        }
    }

    fun matchEmulatorConsole(pkgLower: String, labelLower: String): ConsolePlatform? {
        for (spec in KnownCatalog.EMULATOR_SPECS) {
            val hit = spec.packageTokens.any { token ->
                pkgLower.contains(token) || (token.length >= 5 && labelLower.contains(token))
            }
            if (hit) return spec.consolePlatform
        }
        return null
    }

    fun matchesRecompPort(pkgLower: String, labelLower: String): Boolean {
        return KnownCatalog.RECOMP_PORT_TOKENS.any { token ->
            pkgLower.contains(token) || (token.length >= 5 && labelLower.contains(token))
        }
    }
}
