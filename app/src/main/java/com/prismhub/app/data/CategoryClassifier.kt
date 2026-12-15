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
        val labelLower = input.appLabel.trim().lowercase()
        val installerLower = input.installerPackage?.lowercase()

        // 1. Explicitly exclude non-game social, system, utility, and store-companion apps
        if (KnownCatalog.EXCLUDED_NON_GAME_PREFIXES.any { pkgLower.startsWith(it) }) {
            return null
        }

        // 2. Check external game hubs & recomp managers (Epic Games, Recompa, GameHub, GameNative, Moonlight, etc.)
        if (matchesHub(pkgLower)) {
            return AppClassificationResult(
                section = HubSection.HUBS,
                sourceOrigin = SourceOrigin.SYSTEM_DETECTED
            )
        }

        // 3. Check emulators (package tokens + label prefixes for benchmark-spoofed packages like "Eden Optimized")
        val emulatorConsole = matchEmulatorConsole(pkgLower, labelLower)
        if (emulatorConsole != null) {
            return AppClassificationResult(
                section = HubSection.EMULATORS,
                sourceOrigin = SourceOrigin.SYSTEM_DETECTED,
                consolePlatform = emulatorConsole
            )
        }

        // 4. Check strict recomp/port indicators (installed by Recompa OR known recomp package prefix)
        val isRecompPort = (installerLower != null && installerLower in KnownCatalog.RECOMP_PORT_INSTALLERS) ||
            KnownCatalog.RECOMP_PORT_PACKAGE_PREFIXES.any { pkgLower.startsWith(it) }

        // 5. Require Android CATEGORY_GAME / FLAG_IS_GAME unless it is a verified recomp/port
        if (!input.isCategoryGame && !isRecompPort) {
            return null
        }

        val isFromStore = installerLower != null && installerLower in KnownCatalog.OFFICIAL_STORE_INSTALLERS
        val origin = if (!isRecompPort && isFromStore) {
            SourceOrigin.OFFICIAL_STORE
        } else {
            SourceOrigin.RECOMP_PORT_APK
        }

        return AppClassificationResult(
            section = HubSection.GAMES,
            sourceOrigin = origin
        )
    }

    fun matchesHub(pkgLower: String): Boolean {
        return KnownCatalog.EXTERNAL_HUB_SPECS.any { spec ->
            spec.packageTokens.any { token ->
                pkgLower == token || pkgLower.startsWith(token)
            }
        }
    }

    /** Every console an emulator runs (its main one first), from the catalog. */
    fun emulatorPlatforms(pkgLower: String, labelLower: String): List<ConsolePlatform> {
        val out = LinkedHashSet<ConsolePlatform>()
        for (spec in KnownCatalog.EMULATOR_SPECS) {
            if (specMatches(spec, pkgLower, labelLower)) {
                out += spec.consolePlatform
                out += spec.alsoRuns
            }
        }
        return out.toList()
    }

    private fun specMatches(spec: EmulatorCatalogSpec, pkgLower: String, labelLower: String): Boolean {
        val pkgHit = spec.packageTokens.any { token ->
            if (token.endsWith(".")) pkgLower.startsWith(token)
            else pkgLower == token || pkgLower.startsWith("$token.") || pkgLower.contains(".$token")
        }
        val labelHit = spec.labelPrefixes.any { prefix ->
            labelLower == prefix || labelLower.startsWith("$prefix ") || labelLower.startsWith("$prefix-")
        }
        return pkgHit || labelHit
    }

    fun matchEmulatorConsole(pkgLower: String, labelLower: String): ConsolePlatform? {
        for (spec in KnownCatalog.EMULATOR_SPECS) {
            val pkgHit = spec.packageTokens.any { token ->
                if (token.endsWith(".")) pkgLower.startsWith(token)
                else pkgLower == token || pkgLower.startsWith("$token.") || pkgLower.contains(".$token")
            }
            val labelHit = spec.labelPrefixes.any { prefix ->
                labelLower == prefix || labelLower.startsWith("$prefix ") || labelLower.startsWith("$prefix-")
            }
            if (pkgHit || labelHit) return spec.consolePlatform
        }
        return null
    }
}
