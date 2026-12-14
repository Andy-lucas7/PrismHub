package com.prismhub.app.launcher

import android.content.Context
import android.content.Intent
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

        // 1. Direct installed package launch (Store game, installed Recomp APK, Emulator, Hub)
        if (!entry.packageName.isNullOrBlank()) {
            val launchIntent = pm.getLaunchIntentForPackage(entry.packageName)
            if (launchIntent != null) {
                launchIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                // If user attached a ROM/game URI to an emulator entry or console game, pass it along cleanly
                if (!entry.romOrLaunchUri.isNullOrBlank()) {
                    val uri = runCatching { Uri.parse(entry.romOrLaunchUri) }.getOrNull()
                    if (uri != null) {
                        launchIntent.data = uri
                        launchIntent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                }
                return runCatching {
                    context.startActivity(launchIntent)
                    LaunchOutcome.Launched(entry.title)
                }.getOrElse {
                    LaunchOutcome.Error("Não foi possível abrir ${entry.title}: ${it.localizedMessage ?: "erro desconhecido"}")
                }
            }
        }

        // 2. Console game targeting a specific installed emulator
        if (!entry.targetEmulatorPackage.isNullOrBlank()) {
            val emuIntent = pm.getLaunchIntentForPackage(entry.targetEmulatorPackage)
            if (emuIntent != null) {
                emuIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (!entry.romOrLaunchUri.isNullOrBlank()) {
                    val uri = runCatching { Uri.parse(entry.romOrLaunchUri) }.getOrNull()
                    if (uri != null) {
                        emuIntent.data = uri
                        emuIntent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                }
                return runCatching {
                    context.startActivity(emuIntent)
                    LaunchOutcome.Launched(entry.title)
                }.getOrElse {
                    LaunchOutcome.Error("Falha ao abrir emulador para ${entry.title}")
                }
            }
        }

        // 3. External APK file path or SAF URI -> trigger Android package installer
        if (!entry.apkPathOrUri.isNullOrBlank()) {
            return requestApkInstall(context, entry.title, entry.apkPathOrUri)
        }

        if (entry.isDemoSeed) {
            return LaunchOutcome.Error("Item de demonstração. Adicione o APK ou app real em Arte Steam.")
        }

        return LaunchOutcome.Error("Nenhum pacote instalado ou APK vinculado a ${entry.title}.")
    }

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
                if (!f.exists()) return LaunchOutcome.Error("Arquivo APK não encontrado: $trimmed")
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
