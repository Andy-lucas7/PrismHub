package com.prismhub.app.launcher

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri

/**
 * How one emulator wants to be told "open this ROM". Values follow the ES-DE / Daijishou launch rules.
 * Each profile yields a list of attempts, tried in order until Android resolves one; the generic ACTION_VIEW
 * scoped to the package is always the last resort.
 */
class EmulatorProfile(
    val label: String,
    val packages: List<String>,
    /** Activity class (relative or absolute); null = only the generic attempts. */
    val activity: String? = null,
    val action: String = Intent.ACTION_VIEW,
    val category: String? = null,
    /** Extra whose String value is the ROM URI (e.g. "bootPath"). */
    val uriExtra: String? = null,
    val clearTask: Boolean = false,
    /** Also send the ROM URI as intent data. */
    val sendData: Boolean = true
)

object EmulatorProfiles {
    private const val NFC = "android.nfc.action.TECH_DISCOVERED"

    val all: List<EmulatorProfile> = listOf(
        // Switch (yuzu family): EmulationActivity takes the ROM as data with the NFC action.
        EmulatorProfile("Eden", listOf("dev.eden.eden_emulator", "dev.legacy.eden_emulator", "dev.eden.eden_emulator.nightly"),
            "org.yuzu.yuzu_emu.activities.EmulationActivity", NFC),
        EmulatorProfile("yuzu", listOf("org.yuzu.yuzu_emu", "org.yuzu.yuzu_emu.ea"),
            "org.yuzu.yuzu_emu.activities.EmulationActivity", NFC),
        EmulatorProfile("Skyline", listOf("skyline.emu"), "emu.skyline.EmulationActivity"),
        EmulatorProfile("Kenji-NX", listOf("org.kenjinx.android"), ".MainActivity", "org.kenjinx.android.LAUNCH_GAME",
            uriExtra = "bootPath", sendData = false),
        // 3DS (Citra family): EmulationActivity with the ROM as data.
        EmulatorProfile("Citra", listOf("org.citra.citra_emu", "org.citra.citra_emu.canary"),
            ".activities.EmulationActivity", clearTask = true),
        EmulatorProfile("Azahar", listOf("org.azahar_emu.azahar"),
            "org.citra.citra_emu.activities.EmulationActivity", clearTask = true),
        EmulatorProfile("Lime3DS", listOf("io.github.lime3ds.android"),
            ".activities.EmulationActivity", clearTask = true),
        // PS2
        EmulatorProfile("NetherSX2 / AetherSX2", listOf("xyz.aethersx2.android"), ".EmulationActivity",
            Intent.ACTION_MAIN, uriExtra = "bootPath", clearTask = true, sendData = false),
        // PS1 / PSP
        EmulatorProfile("DuckStation", listOf("com.github.stenzek.duckstation"), ".EmulationActivity",
            Intent.ACTION_MAIN, uriExtra = "bootPath", clearTask = true, sendData = false),
        EmulatorProfile("PPSSPP", listOf("org.ppsspp.ppsspp", "org.ppsspp.ppssppgold"),
            "org.ppsspp.ppsspp.PpssppActivity", category = Intent.CATEGORY_DEFAULT),
        // GameCube / Wii
        EmulatorProfile("Dolphin", listOf("org.dolphinemu.dolphinemu", "org.dolphinemu.mmjr", "org.mm.jr"),
            ".ui.main.MainActivity", Intent.ACTION_MAIN, Intent.CATEGORY_LEANBACK_LAUNCHER,
            uriExtra = "AutoStartFile", sendData = false),
        // DS
        EmulatorProfile("melonDS", listOf("me.magnum.melonds", "me.magnum.melonds.nightly"),
            ".ui.emulator.EmulatorActivity", uriExtra = "uri"),
        // Dreamcast
        EmulatorProfile("Redream", listOf("io.recompiled.redream"), ".MainActivity"),
        EmulatorProfile("Flycast", listOf("com.flycast.emulator"), ".MainActivity"),
        // Arcade
        EmulatorProfile("MAME4droid", listOf("com.seleuco.mame4d2024", "com.seleuco.mame4droid"),
            "com.seleuco.mame4droid.MAME4droid")
    )

    fun forPackage(pkg: String?): EmulatorProfile? =
        pkg?.takeIf { it.isNotBlank() }?.let { p -> all.firstOrNull { p in it.packages } }

    private fun absClass(pkg: String, cls: String) = if (cls.startsWith(".")) pkg + cls else cls

    /** Intents to try, most specific first. All carry a read grant for [rom]. */
    fun buildAttempts(context: Context, pkg: String, rom: Uri): List<Intent> {
        val profile = forPackage(pkg)
        val mime = runCatching { context.contentResolver.getType(rom) }.getOrNull() ?: "*/*"
        val grant = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION
        val out = mutableListOf<Intent>()

        fun base(action: String) = Intent(action).addFlags(grant).apply { clipData = android.content.ClipData.newRawUri("rom", rom) }

        if (profile != null) {
            val i = base(profile.action)
            if (profile.sendData) i.setDataAndType(rom, mime)
            profile.category?.let { i.addCategory(it) }
            profile.uriExtra?.let { i.putExtra(it, rom.toString()) }
            if (profile.clearTask) i.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            if (profile.activity != null) {
                out += Intent(i).setComponent(ComponentName(pkg, absClass(pkg, profile.activity)))
            }
            out += Intent(i).setPackage(pkg)
        }
        // Generic fallback understood by most emulators.
        out += base(Intent.ACTION_VIEW).setDataAndType(rom, mime).setPackage(pkg)
        return out
    }

    /** First attempt that Android can actually resolve inside [pkg]. */
    fun resolve(context: Context, pkg: String, rom: Uri): Intent? =
        buildAttempts(context, pkg, rom).firstOrNull { it.resolveActivity(context.packageManager) != null }
}
