package com.prismhub.app.launcher

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.core.content.FileProvider
import com.prismhub.app.model.HubEntry
import java.io.File

sealed interface LaunchOutcome {
    data class Launched(val label: String) : LaunchOutcome
    data class InstallRequested(val label: String) : LaunchOutcome
    data class Error(val message: String) : LaunchOutcome
}

object GameLauncher {

    fun launch(context: Context, entry: HubEntry): LaunchOutcome {
        val pm = context.packageManager
        val romUri = entry.romOrLaunchUri?.trim()?.takeIf { it.isNotEmpty() }
            ?.let { runCatching { Uri.parse(it) }.getOrNull() }

        // 1. Console game / ROM: hand the file to the target emulator with ACTION_VIEW.
        //    (Setting data on the MAIN/LAUNCHER intent is ignored by emulators.)
        if (romUri != null) {
            val emulatorPkg = entry.targetEmulatorPackage?.takeIf { it.isNotBlank() } ?: entry.packageName
            if (!emulatorPkg.isNullOrBlank() && isInstalled(context, emulatorPkg)) {
                val view = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(romUri, context.contentResolver.getType(romUri) ?: "*/*")
                    setPackage(emulatorPkg)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                if (view.resolveActivity(pm) != null) {
                    runCatching { context.startActivity(view) }
                        .onSuccess { return LaunchOutcome.Launched(entry.title) }
                }
                // Emulator does not accept files: open it so the user picks the game inside.
                pm.getLaunchIntentForPackage(emulatorPkg)?.let { launcher ->
                    launcher.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    return runCatching {
                        context.startActivity(launcher)
                        LaunchOutcome.Launched(entry.title)
                    }.getOrElse {
                        LaunchOutcome.Error("Falha ao abrir o emulador de ${entry.title}")
                    }
                }
            }
        }

        // 2. Installed package (store game, installed port, emulator, hub)
        val directPkg = entry.packageName?.takeIf { it.isNotBlank() }
            ?: entry.targetEmulatorPackage?.takeIf { it.isNotBlank() }
        if (directPkg != null) {
            pm.getLaunchIntentForPackage(directPkg)?.let { launchIntent ->
                launchIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                return runCatching {
                    context.startActivity(launchIntent)
                    LaunchOutcome.Launched(entry.title)
                }.getOrElse {
                    LaunchOutcome.Error("Não foi possível abrir ${entry.title}: ${it.localizedMessage ?: "erro desconhecido"}")
                }
            }
        }

        // 3. Not installed but an APK is linked -> Android package installer
        if (!entry.apkPathOrUri.isNullOrBlank()) {
            return requestApkInstall(context, entry.title, entry.apkPathOrUri)
        }

        if (entry.isDemoSeed) {
            return LaunchOutcome.Error("Item de demonstração · vincule um app ou APK real em Personalizar.")
        }
        if (!entry.targetEmulatorPackage.isNullOrBlank()) {
            return LaunchOutcome.Error("Emulador de ${entry.title} não está instalado.")
        }
        return LaunchOutcome.Error("${entry.title} não está instalado e não tem APK vinculado.")
    }

    private fun isInstalled(context: Context, pkg: String): Boolean = runCatching {
        context.packageManager.getPackageInfo(pkg, PackageManager.PackageInfoFlags.of(0L))
        true
    }.getOrDefault(false)

    fun requestApkInstall(context: Context, label: String, pathOrUri: String): LaunchOutcome {
        val trimmed = pathOrUri.trim()
        val uri: Uri = when {
            trimmed.startsWith("content://") -> Uri.parse(trimmed)
            trimmed.startsWith("file://") -> {
                val f = File(Uri.parse(trimmed).path ?: trimmed)
                if (!f.exists()) return LaunchOutcome.Error("APK não encontrado em: $trimmed")
                FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", f)
            }
            else -> {
                val f = File(trimmed)
                if (!f.exists()) return LaunchOutcome.Error("APK não encontrado: ${f.name}. Selecione o arquivo pelo seletor em Personalizar.")
                if (!f.canRead()) return LaunchOutcome.Error("Sem acesso a ${f.name}. Selecione o APK pelo seletor de arquivos.")
                FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", f)
            }
        }

        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        return runCatching {
            context.startActivity(intent)
            LaunchOutcome.InstallRequested(label)
        }.getOrElse {
            LaunchOutcome.Error("Não foi possível iniciar o instalador para $label.")
        }
    }
}
