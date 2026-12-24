package com.prismhub.app.update

import android.content.Context
import android.content.pm.PackageManager
import android.widget.Toast
import com.prismhub.app.launcher.GameLauncher
import com.prismhub.app.launcher.LaunchOutcome
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/** A published version newer than the installed one, with the APK and the SHA-256 GitHub lists for it. */
data class Release(val version: String, val url: String, val sha256: String, val size: Long)

sealed interface UpdateState {
    data object Idle : UpdateState
    data object Checking : UpdateState
    data object Latest : UpdateState
    data class Available(val release: Release) : UpdateState
    data class Downloading(val release: Release, val percent: Int) : UpdateState
    /** [release] is kept when it was already known, to try again. */
    data class Failed(val why: String, val release: Release?) : UpdateState
}

/**
 * New PrismHub versions from the GitHub releases, same rules as the PC app: look for the latest one,
 * download its APK, check the SHA-256 and hand it to the system installer.
 */
object AppUpdate {
    private const val LATEST = "https://api.github.com/repos/Andy-lucas7/PrismHub/releases/latest"
    private const val DOWNLOADS = "https://github.com/Andy-lucas7/PrismHub/releases/download/"
    private const val EVERY_MS = 6 * 3_600_000L

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val current = MutableStateFlow<UpdateState>(UpdateState.Idle)
    val state: StateFlow<UpdateState> = current.asStateFlow()
    private var checked = 0L
    private var announced: String? = null

    /** Automatic check: the hub is rebuilt after every game, so it asks only now and then. */
    fun checkIfDue(context: Context) {
        if (checked == 0L || System.currentTimeMillis() - checked > EVERY_MS) check(context)
    }

    fun check(context: Context) {
        val app = context.applicationContext
        val before = current.value
        if (before is UpdateState.Checking || before is UpdateState.Downloading) return
        current.value = UpdateState.Checking
        checked = System.currentTimeMillis()
        scope.launch {
            val json = runCatching { open(LATEST).use { it.inputStream.reader().readText() } }.getOrNull()
            if (json == null) {
                current.value = UpdateState.Failed("Sem resposta do GitHub", null)
                return@launch
            }
            val installed = app.packageManager.getPackageInfo(app.packageName, PackageManager.PackageInfoFlags.of(0L)).versionName.orEmpty()
            val found = runCatching { newer(json, installed) }.getOrNull()
            if (found == null) {
                current.value = UpdateState.Latest
                return@launch
            }
            current.value = UpdateState.Available(found)
            if (announced != found.version) {
                announced = found.version
                withContext(Dispatchers.Main) {
                    Toast.makeText(app, "PrismHub ${found.version} disponível em Configurações", Toast.LENGTH_LONG).show()
                }
            }
        }
    }

    fun install(context: Context) {
        val app = context.applicationContext
        val release = when (val s = current.value) {
            is UpdateState.Available -> s.release
            is UpdateState.Failed -> s.release ?: return
            else -> return
        }
        current.value = UpdateState.Downloading(release, 0)
        scope.launch {
            val apk = runCatching { download(app, release) }.getOrNull()
            if (apk == null) {
                current.value = UpdateState.Failed("O download falhou", release)
                return@launch
            }
            withContext(Dispatchers.Main) {
                val outcome = GameLauncher.requestApkInstall(app, "PrismHub ${release.version}", apk.absolutePath)
                current.value = if (outcome is LaunchOutcome.Error) UpdateState.Failed(outcome.message, release)
                else UpdateState.Available(release)
            }
        }
    }

    /** Null when the download does not match what was published. */
    private fun download(context: Context, release: Release): File? {
        val dir = File(context.cacheDir, "update").apply { deleteRecursively(); mkdirs() }
        val out = File(dir, "PrismHub-${release.version}.apk")
        val sha = MessageDigest.getInstance("SHA-256")
        var total = 0L
        open(release.url).use { http ->
            http.inputStream.use { input ->
                out.outputStream().use { file ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        total += n
                        if (total > release.size) return null
                        sha.update(buf, 0, n)
                        file.write(buf, 0, n)
                        current.value = UpdateState.Downloading(release, (total * 100 / release.size).toInt())
                    }
                }
            }
        }
        val digest = sha.digest().joinToString("") { "%02x".format(it) }
        return out.takeIf { total == release.size && digest == release.sha256 }
    }

    private fun open(url: String): HttpURLConnection {
        val http = URL(url).openConnection() as HttpURLConnection
        http.connectTimeout = 8_000
        http.readTimeout = 15_000
        http.setRequestProperty("User-Agent", "PrismHub (android)")
        if (http.responseCode !in 200..299) {
            http.disconnect()
            throw java.io.IOException("HTTP ${http.responseCode}")
        }
        return http
    }

    private inline fun <T> HttpURLConnection.use(block: (HttpURLConnection) -> T): T = try {
        block(this)
    } finally {
        disconnect()
    }

    internal fun version(s: String): List<Int>? {
        val parts = s.removePrefix("v").split('.').map { it.toIntOrNull() ?: return null }
        return parts.takeIf { it.size == 3 }
    }

    private fun isNewer(a: List<Int>, b: List<Int>): Boolean {
        for (i in 0 until 3) if (a[i] != b[i]) return a[i] > b[i]
        return false
    }

    /** The release in [json] when it is newer than [installed] and carries an APK with its SHA-256. */
    internal fun newer(json: String, installed: String): Release? {
        val o = Json.parseToJsonElement(json).jsonObject
        fun JsonObject.text(key: String) = this[key]?.jsonPrimitive?.content.orEmpty()
        val found = version(o.text("tag_name")) ?: return null
        val mine = version(installed) ?: return null
        if (!isNewer(found, mine)) return null
        return o["assets"]?.jsonArray?.map { it.jsonObject }?.firstNotNullOfOrNull { a ->
            val name = a.text("name")
            val url = a.text("browser_download_url")
            val digest = a.text("digest")
            val size = a.text("size").toLongOrNull()
            if (!name.startsWith("PrismHub") || !name.endsWith(".apk") || !url.startsWith(DOWNLOADS) ||
                !digest.startsWith("sha256:") || size == null || size <= 0
            ) null
            else Release(found.joinToString("."), url, digest.removePrefix("sha256:").lowercase(), size)
        }
    }
}
