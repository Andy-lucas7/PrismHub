package com.prismhub.app.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubSection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import kotlin.math.abs

data class FetchedArtworkResult(
    val backgroundPath: String?,
    val logoPath: String?
)

/**
 * Resolves real game cover artwork and transparent game logos automatically using:
 * 1. Steam public StoreSearch + Steam CDN (hero + transparent PNG logo)
 * 2. Google Play Store official 1024x500 feature graphic (by packageName or title search)
 * 3. Wikimedia Commons transparent PNG/SVG logos (with dark-logo auto-inversion for dark cards)
 */
object OnlineArtworkFetcher {

    private const val DESKTOP_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36"
    private const val API_UA = "PrismHub/1.0 (https://github.com/Andy-lucas7/PrismHub)"

    private fun artworkDir(context: Context): File =
        File(context.filesDir, "prism_artwork").apply { mkdirs() }

    private fun sanitizeId(raw: String): String =
        raw.replace(Regex("[^A-Za-z0-9_-]"), "_").take(44)

    fun hasStamp(context: Context, entryId: String): Boolean {
        val stamp = File(artworkDir(context), "auto_checked_${sanitizeId(entryId)}.stamp")
        return stamp.exists()
    }

    suspend fun fetchForEntry(
        context: Context,
        entry: HubEntry,
        forceRefresh: Boolean = false
    ): FetchedArtworkResult = withContext(Dispatchers.IO) {
        val needBg = forceRefresh || entry.customBackgroundPath.isNullOrBlank() || !File(entry.customBackgroundPath).exists()
        val needLogo = forceRefresh || (entry.section == HubSection.GAMES &&
            (entry.customLogoPath.isNullOrBlank() || !File(entry.customLogoPath).exists()))

        if (!needBg && !needLogo) {
            return@withContext FetchedArtworkResult(entry.customBackgroundPath, entry.customLogoPath)
        }

        val dir = artworkDir(context)
        val sid = sanitizeId(entry.id)
        val stampFile = File(dir, "auto_v2_$sid.stamp")
        if (!forceRefresh && stampFile.exists()) {
            val existingBg = File(dir, "auto_bg_$sid.webp").takeIf { it.exists() }?.absolutePath
            val existingLogo = File(dir, "auto_logo_$sid.png").takeIf { it.exists() }?.absolutePath
            return@withContext FetchedArtworkResult(
                backgroundPath = entry.customBackgroundPath ?: existingBg,
                logoPath = entry.customLogoPath ?: existingLogo
            )
        }

        // Remove stale v1 auto artwork for emulators/hubs so false search hits (e.g. nx2android -> YouTube) are purged
        val oldV1Stamp = File(dir, "auto_checked_$sid.stamp")
        if (oldV1Stamp.exists() && (entry.section == HubSection.EMULATORS || entry.section == HubSection.HUBS)) {
            oldV1Stamp.delete()
            File(dir, "auto_bg_$sid.webp").delete()
        }

        var resolvedBg: String? = entry.customBackgroundPath.takeUnless {
            (entry.section == HubSection.EMULATORS || entry.section == HubSection.HUBS) &&
                it?.contains("auto_bg_") == true && !stampFile.exists()
        }
        var resolvedLogo: String? = entry.customLogoPath
        var anyNetworkSuccess = false

        val queryCandidates = buildTitleQueries(entry.title)

        // 1. Steam CDN (best for PC/Console/Recomp/Indie games: provides crisp cover + transparent logo.png)
        if (entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES) {
            for (q in queryCandidates) {
                val appId = findSteamAppId(q)
                if (appId != null) {
                    anyNetworkSuccess = true
                    if (needLogo && resolvedLogo.isNullOrBlank()) {
                        val logoUrl = "https://cdn.cloudflare.steamstatic.com/steam/apps/$appId/logo.png"
                        downloadBitmap(logoUrl)?.let { bmp ->
                            if (transparencyRatio(bmp) >= 0.12f) {
                                val out = File(dir, "auto_logo_$sid.png")
                                if (savePng(bmp, out)) resolvedLogo = out.absolutePath
                            }
                            if (!bmp.isRecycled) bmp.recycle()
                        }
                    }
                    if (needBg && resolvedBg.isNullOrBlank()) {
                        val heroUrls = listOf(
                            "https://cdn.cloudflare.steamstatic.com/steam/apps/$appId/library_600x900_2x.jpg",
                            "https://cdn.cloudflare.steamstatic.com/steam/apps/$appId/library_hero.jpg",
                            "https://cdn.cloudflare.steamstatic.com/steam/apps/$appId/header.jpg"
                        )
                        for (hu in heroUrls) {
                            val bmp = downloadBitmap(hu)
                            if (bmp != null && bmp.width >= 300) {
                                val out = File(dir, "auto_bg_$sid.webp")
                                if (saveWebp(bmp, out)) resolvedBg = out.absolutePath
                                if (!bmp.isRecycled) bmp.recycle()
                                break
                            }
                            bmp?.recycle()
                        }
                    }
                    if (!resolvedBg.isNullOrBlank() && !resolvedLogo.isNullOrBlank()) break
                }
            }
        }

        // 2. Google Play Store 1024x500 Feature Graphic
        //    Title search fallback is ONLY used for GAMES/CONSOLES (never for emulators/hubs, which would match unrelated apps).
        if (needBg && resolvedBg.isNullOrBlank()) {
            val allowTitleSearch = (entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES)
            val playUrl = findPlayStoreHeroUrl(entry.packageName, entry.title, allowTitleSearch)
            if (playUrl != null) {
                anyNetworkSuccess = true
                downloadBitmap(playUrl)?.let { bmp ->
                    if (bmp.width >= 360) {
                        val out = File(dir, "auto_bg_$sid.webp")
                        if (saveWebp(bmp, out)) resolvedBg = out.absolutePath
                    }
                    if (!bmp.isRecycled) bmp.recycle()
                }
            }
        }

        // 3. Wikimedia Commons Transparent Game Logo fallback (for mobile/console exclusives like Fortnite, Genshin, Minecraft)
        if (needLogo && resolvedLogo.isNullOrBlank() && entry.section == HubSection.GAMES) {
            val wikiLogoUrl = findWikimediaLogoUrl(entry.title)
            if (wikiLogoUrl != null) {
                anyNetworkSuccess = true
                downloadBitmap(wikiLogoUrl, userAgent = API_UA)?.let { bmp ->
                    if (transparencyRatio(bmp) >= 0.22f) {
                        val fixed = invertIfDarkMonochrome(bmp)
                        val out = File(dir, "auto_logo_$sid.png")
                        if (savePng(fixed, out)) resolvedLogo = out.absolutePath
                        if (fixed !== bmp && !fixed.isRecycled) fixed.recycle()
                    }
                    if (!bmp.isRecycled) bmp.recycle()
                }
            }
        }

        if (anyNetworkSuccess || !resolvedBg.isNullOrBlank() || !resolvedLogo.isNullOrBlank()) {
            runCatching { stampFile.writeText("1") }
        }

        FetchedArtworkResult(
            backgroundPath = resolvedBg,
            logoPath = resolvedLogo
        )
    }

    private fun buildTitleQueries(rawTitle: String): List<String> {
        val clean = rawTitle
            .replace(Regex("[:\\-–—]+"), " ")
            .replace(Regex("\\s+"), " ")
            .trim()
        if (clean.isBlank()) return emptyList()
        val strippedRoman = clean.replace(Regex("\\s+(II|III|IV|V|HD|Remastered|Optimized|Recompiled)$", RegexOption.IGNORE_CASE), "").trim()
        return listOf(clean, strippedRoman).filter { it.length >= 2 }.distinct()
    }

    private fun normalizeAlphaNum(text: String): String =
        text.lowercase().replace(Regex("[^a-z0-9]"), "")

    private fun findSteamAppId(query: String): Int? {
        val encoded = URLEncoder.encode(query, "UTF-8")
        val body = httpGetString("https://store.steampowered.com/api/storesearch/?term=$encoded&l=english&cc=US", API_UA)
            ?: return null
        return runCatching {
            val root = JSONObject(body)
            val items = root.optJSONArray("items") ?: return@runCatching null
            val targetNorm = normalizeAlphaNum(query)
            if (targetNorm.length < 3) return@runCatching null

            var fallbackId: Int? = null
            for (i in 0 until items.length()) {
                val obj = items.optJSONObject(i) ?: continue
                val name = obj.optString("name", "")
                val nameLow = name.lowercase()
                if ("soundtrack" in nameLow || "ost" in nameLow || "demo" in nameLow || "dlc" in nameLow) continue
                val norm = normalizeAlphaNum(name)
                val id = obj.optInt("id", 0)
                if (id <= 0) continue
                if (norm == targetNorm) return@runCatching id
                if (fallbackId == null && (norm.startsWith(targetNorm) || targetNorm.startsWith(norm))) {
                    fallbackId = id
                }
            }
            fallbackId
        }.getOrNull()
    }

    private fun findPlayStoreHeroUrl(packageName: String?, title: String, allowTitleSearch: Boolean): String? {
        val fgPattern = Regex("""500\s*,\s*1024\][^\]]*?,\s*"(https://play-lh\.googleusercontent\.com/[^"]+)"""")
        val ssPattern = Regex("""data-screenshot-index="0"[^>]*><img[^>]+src="(https://play-lh\.googleusercontent\.com/[^"=]+)""")

        if (!packageName.isNullOrBlank()) {
            val html = httpGetString(
                "https://play.google.com/store/apps/details?id=${URLEncoder.encode(packageName, "UTF-8")}&hl=en&gl=US",
                DESKTOP_UA
            )
            if (html != null) {
                val fg = fgPattern.find(html)?.groupValues?.getOrNull(1)
                if (!fg.isNullOrBlank()) return normalizePlayLhUrl(fg, 1280)
                val ss = ssPattern.find(html)?.groupValues?.getOrNull(1)
                if (!ss.isNullOrBlank()) return normalizePlayLhUrl(ss, 1280)
            }
        }

        if (allowTitleSearch && title.isNotBlank()) {
            val searchUrl = "https://play.google.com/store/search?q=${URLEncoder.encode(title, "UTF-8")}&c=apps&hl=en&gl=US"
            val sHtml = httpGetString(searchUrl, DESKTOP_UA)
            if (sHtml != null) {
                val fg = fgPattern.find(sHtml)?.groupValues?.getOrNull(1)
                if (!fg.isNullOrBlank()) return normalizePlayLhUrl(fg, 1280)
            }
        }
        return null
    }

    private fun normalizePlayLhUrl(raw: String, width: Int): String {
        val base = raw.substringBefore("=")
        return "$base=w$width"
    }

    private fun findWikimediaLogoUrl(title: String): String? {
        val clean = title.trim()
        if (clean.length < 3) return null
        val firstWord = clean.split(Regex("\\s+")).firstOrNull()?.lowercase()?.takeIf { it.length >= 3 } ?: return null
        val q = URLEncoder.encode("$clean logo filetype:bitmap|drawing", "UTF-8")
        val url = "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch=$q&gsrnamespace=6&gsrlimit=6&prop=imageinfo&iiprop=url|mime&iiurlwidth=800&format=json"
        val body = httpGetString(url, API_UA) ?: return null

        return runCatching {
            val pages = JSONObject(body).optJSONObject("query")?.optJSONObject("pages") ?: return@runCatching null
            val keys = pages.keys()
            var bestUrl: String? = null
            while (keys.hasNext()) {
                val key = keys.next()
                val page = pages.optJSONObject(key) ?: continue
                val fileTitle = page.optString("title", "").lowercase()
                if (!fileTitle.contains(firstWord)) continue
                if ("booth" in fileTitle || "festival" in fileTitle || "icon" in fileTitle || "cosplay" in fileTitle) continue
                if (!fileTitle.contains("logo") && !fileTitle.contains("wordmark")) continue

                val ii = page.optJSONArray("imageinfo")?.optJSONObject(0) ?: continue
                val mime = ii.optString("mime", "")
                if (mime != "image/png" && mime != "image/svg+xml") continue
                val candidate = ii.optString("thumburl", "").ifBlank { ii.optString("url", "") }
                if (candidate.isNotBlank()) {
                    bestUrl = candidate
                    if ("wordmark" in fileTitle || fileTitle.endsWith("logo.png") || fileTitle.endsWith("logo.svg")) {
                        return@runCatching candidate
                    }
                }
            }
            bestUrl
        }.getOrNull()
    }

    private fun httpGetString(urlStr: String, userAgent: String): String? {
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
                connectTimeout = 5500
                readTimeout = 6500
                instanceFollowRedirects = true
                setRequestProperty("User-Agent", userAgent)
                setRequestProperty("Accept-Language", "en-US,en;q=0.9")
            }
            if (conn.responseCode !in 200..299) return null
            conn.inputStream.bufferedReader().use { it.readText() }
        } catch (_: Throwable) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    private fun downloadBitmap(urlStr: String, userAgent: String = DESKTOP_UA): Bitmap? {
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
                connectTimeout = 6000
                readTimeout = 8000
                instanceFollowRedirects = true
                setRequestProperty("User-Agent", userAgent)
            }
            if (conn.responseCode !in 200..299) return null
            val bytes = conn.inputStream.use { it.readBytes() }
            if (bytes.size < 512) return null
            val opts = BitmapFactory.Options().apply {
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
        } catch (_: Throwable) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    private fun transparencyRatio(bmp: Bitmap): Float {
        if (!bmp.hasAlpha()) return 0f
        val sample = Bitmap.createScaledBitmap(bmp, 32, 32, true)
        val pixels = IntArray(32 * 32)
        sample.getPixels(pixels, 0, 32, 0, 0, 32, 32)
        if (sample !== bmp && !sample.isRecycled) sample.recycle()
        var transparentCount = 0
        for (c in pixels) {
            if (((c ushr 24) and 0xFF) < 25) transparentCount++
        }
        return transparentCount.toFloat() / pixels.size.toFloat()
    }

    private fun invertIfDarkMonochrome(bmp: Bitmap): Bitmap {
        val w = bmp.width
        val h = bmp.height
        val pixels = IntArray(w * h)
        bmp.getPixels(pixels, 0, w, 0, 0, w, h)

        var opaqueCount = 0
        var lumSum = 0.0
        var satSum = 0.0
        for (c in pixels) {
            val a = (c ushr 24) and 0xFF
            if (a < 80) continue
            val r = (c ushr 16) and 0xFF
            val g = (c ushr 8) and 0xFF
            val b = c and 0xFF
            val maxC = maxOf(r, g, b)
            val minC = minOf(r, g, b)
            val sat = if (maxC == 0) 0.0 else (maxC - minC).toDouble() / maxC.toDouble()
            lumSum += 0.299 * r + 0.587 * g + 0.114 * b
            satSum += sat
            opaqueCount++
        }
        if (opaqueCount == 0) return bmp
        val avgLum = lumSum / opaqueCount
        val avgSat = satSum / opaqueCount
        if (avgLum >= 60.0 || avgSat >= 0.22) return bmp

        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        for (i in pixels.indices) {
            val c = pixels[i]
            val a = (c ushr 24) and 0xFF
            if (a == 0) continue
            val r = 255 - ((c ushr 16) and 0xFF)
            val g = 255 - ((c ushr 8) and 0xFF)
            val b = 255 - (c and 0xFF)
            pixels[i] = (a shl 24) or (r shl 16) or (g shl 8) or b
        }
        out.setPixels(pixels, 0, w, 0, 0, w, h)
        return out
    }

    private fun savePng(bmp: Bitmap, out: File): Boolean = runCatching {
        FileOutputStream(out).use { fos -> bmp.compress(Bitmap.CompressFormat.PNG, 100, fos) }
        true
    }.getOrDefault(false)

    private fun saveWebp(bmp: Bitmap, out: File): Boolean = runCatching {
        val fmt = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Bitmap.CompressFormat.WEBP_LOSSY
        } else {
            @Suppress("DEPRECATION")
            Bitmap.CompressFormat.WEBP
        }
        FileOutputStream(out).use { fos -> bmp.compress(fmt, 88, fos) }
        true
    }.getOrDefault(false)
}
