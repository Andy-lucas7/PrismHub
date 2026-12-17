package com.prismhub.app.launcher

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import com.prismhub.app.model.HubEntry
import java.io.File

sealed interface LaunchOutcome {
    data class Launched(val label: String) : LaunchOutcome
    data class InstallRequested(val label: String) : LaunchOutcome
    data class Error(val message: String) : LaunchOutcome
}

object GameLauncher {

    /** True when [launch] would open an installed app right away (no installer, no error). */
    fun canLaunchDirectly(context: Context, entry: HubEntry): Boolean {
        val pm = context.packageManager
        return listOfNotNull(entry.packageName, entry.targetEmulatorPackage)
            .any { it.isNotBlank() && pm.getLaunchIntentForPackage(it) != null }
    }

    fun launch(context: Context, entry: HubEntry): LaunchOutcome {
        val pm = context.packageManager
        val romUri = entry.romOrLaunchUri?.takeIf { it.isNotBlank() }?.let { runCatching { Uri.parse(it) }.getOrNull() }

        // 1. Installed package (store game, installed recomp APK, emulator, hub), optionally opening a ROM with it.
        // 2. Console game targeting a specific installed emulator.
        val targetPackage = listOfNotNull(entry.packageName, entry.targetEmulatorPackage)
            .firstOrNull { it.isNotBlank() && pm.getLaunchIntentForPackage(it) != null }
        if (targetPackage != null) {
            val intent = romUri?.let { buildRomIntent(context, targetPackage, it) }
                ?: pm.getLaunchIntentForPackage(targetPackage)!!.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            return startOrError(context, intent, entry.title) { LaunchOutcome.Launched(entry.title) }
        }

        // 3. External APK (SAF URI or file path) -> Android package installer
        if (!entry.apkPathOrUri.isNullOrBlank()) {
            return requestApkInstall(context, entry.title, entry.apkPathOrUri)
        }

        if (entry.isDemoSeed) {
            return LaunchOutcome.Error("Item de demonstração. Vincule um APK ou app instalado no editor.")
        }
        return LaunchOutcome.Error("Nenhum pacote instalado ou APK vinculado a ${entry.title}.")
    }

    /**
     * Opens [rom] in [emulatorPackage] the way emulators expect it: ACTION_VIEW on the content URI, scoped to that
     * package, with a read grant (PrismHub holds a persisted permission from the picker). Null when the emulator
     * declares no matching VIEW handler, so the caller falls back to a plain launch.
     */
    private fun buildRomIntent(context: Context, emulatorPackage: String, rom: Uri): Intent? {
        val mime = runCatching { context.contentResolver.getType(rom) }.getOrNull() ?: "*/*"
        val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(rom, mime)
            .setPackage(emulatorPackage)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return intent.takeIf { it.resolveActivity(context.packageManager) != null }
    }

    fun requestApkInstall(context: Context, label: String, pathOrUri: String): LaunchOutcome {
        if (!context.packageManager.canRequestPackageInstalls()) {
            // Send the user straight to "Install unknown apps" for PrismHub instead of a dead-end installer prompt.
            val settings = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            return startOrError(context, settings, label) {
                LaunchOutcome.Error("Permita \"Instalar apps desconhecidos\" para o PrismHub e tente de novo.")
            }
        }

        val trimmed = pathOrUri.trim()
        val uri: Uri = try {
            if (trimmed.startsWith("content://")) {
                Uri.parse(trimmed)
            } else {
                val f = File(if (trimmed.startsWith("file://")) Uri.parse(trimmed).path.orEmpty() else trimmed)
                if (!f.isFile || !f.canRead()) {
                    return LaunchOutcome.Error("APK inacessível em: $trimmed. Selecione o arquivo pelo editor (Selecionar .APK).")
                }
                FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", f)
            }
        } catch (_: IllegalArgumentException) {
            return LaunchOutcome.Error("Caminho de APK não suportado: $trimmed. Selecione o arquivo pelo editor.")
        }

        val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return startOrError(context, intent, label) { LaunchOutcome.InstallRequested(label) }
    }

    private inline fun startOrError(
        context: Context,
        intent: Intent,
        label: String,
        onStarted: () -> LaunchOutcome
    ): LaunchOutcome = try {
        context.startActivity(intent)
        onStarted()
    } catch (_: ActivityNotFoundException) {
        LaunchOutcome.Error("Nenhum app consegue abrir $label.")
    } catch (_: SecurityException) {
        LaunchOutcome.Error("Sem permissão para abrir $label. Selecione o arquivo de novo no editor.")
    }
}
