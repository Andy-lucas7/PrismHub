package com.prismhub.app.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.ImageDecoder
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
import java.nio.ByteBuffer

data class FetchedArtworkResult(
    val backgroundPath: String?,
    val logoPath: String?
)

/**
 * Resolves real game cover artwork and transparent game logos automatically using:
 * 1. Steam: app id from the public store search, then the official asset paths from IStoreBrowseService/GetItems
 *    (newer assets live under hashed folders, so URLs are never guessed when the API answers)
 * 2. English Wikipedia article images (official game wordmarks/logos)
 * 3. Wikimedia Commons transparent PNG/SVG search (with dark-monochrome auto-inversion)
 * 4. English Wikipedia article lead image (cover / key art) for titles that are not on Steam
 * 5. Google Play Store official 1024x500 feature graphic (by packageName or title search for games)
 *
 * Downloaded files get a unique name per fetch, so a re-fetch always changes the entry's path (UI caches refresh)
 * and the previous file can be deleted safely by whoever replaces it.
 */
object OnlineArtworkFetcher {

    private const val DESKTOP_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36"
    private const val API_UA = "PrismHub/1.0 (https://github.com/Andy-lucas7/PrismHub)"
    private const val STEAM_ASSET_BASE = "https://shared.akamai.steamstatic.com/store_item_assets/"
    private const val STEAM_LEGACY_BASE = "https://cdn.cloudflare.steamstatic.com/steam/apps/"

    /** After a search that reached the network but found nothing, automatic retries wait this long. */
    private const val MISS_RETRY_MS = 24L * 60 * 60 * 1000
    private const val HERO_MAX_EDGE = 1920
    private const val LOGO_MAX_EDGE = 1024
    private const val MAX_DOWNLOAD_BYTES = 12 * 1024 * 1024

    private val NON_GAME_STEAM_WORDS = Regex("\\b(soundtrack|ost|demo|dlc|artbook|season pass)\\b", RegexOption.IGNORE_CASE)

    private val WIKI_UI_EXCLUSIONS = listOf(
        "commons-logo", "wikidata", "wikibooks", "wikiquote", "wikisource", "wiktionary",
        "ambox", "question_book", "oojs", "symbol_", "lock-", "padlock", "disambig",
        "folder", "steady", "increase", "decrease", "speakerlink", "crystal_clear",
        "nuvola", "edit-clear", "wikimedia", "portal"
    )

    /** Soundtrack / demo / DLC listings, matched as whole words ("Ghost of Tsushima" and "Demon's Souls" are games). */
    internal fun isNonGameSteamListing(name: String): Boolean = NON_GAME_STEAM_WORDS.containsMatchIn(name)

    private fun sanitizeId(raw: String): String =
        raw.replace(Regex("[^A-Za-z0-9_-]"), "_").take(44)

    private fun latestAutoFile(dir: File, prefix: String): String? =
        dir.listFiles { f -> f.isFile && f.name.startsWith(prefix) }
            ?.maxByOrNull { it.lastModified() }
            ?.absolutePath

    private class Probe {
        /** Some HTTP request got an answer (we are online), even if nothing usable was found. */
        var reachedNetwork = false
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

        val dir = ArtworkStorage.artworkDir(context)
        val sid = sanitizeId(entry.id)
        val bgPrefix = "auto_bg_${sid}_"
        val logoPrefix = "auto_logo_${sid}_"
        val stampFile = File(dir, "auto_v4_$sid.stamp")

        if (!forceRefresh && stampFile.exists()) {
            val stamp = runCatching { stampFile.readText() }.getOrDefault("")
            val missAt = stamp.removePrefix("miss:").toLongOrNull()
            val retryDue = missAt != null && System.currentTimeMillis() - missAt > MISS_RETRY_MS
            if (!retryDue) {
                return@withContext FetchedArtworkResult(
                    backgroundPath = entry.customBackgroundPath?.takeIf { File(it).exists() } ?: latestAutoFile(dir, bgPrefix),
                    logoPath = entry.customLogoPath?.takeIf { File(it).exists() } ?: latestAutoFile(dir, logoPrefix)
                )
            }
        }

        // Purge stamps of older fetcher versions (they could mark a failed search as done forever)
        listOf("auto_checked_$sid.stamp", "auto_v2_$sid.stamp", "auto_v3_$sid.stamp").forEach { File(dir, it).delete() }

        val probe = Probe()
        val stampTime = System.currentTimeMillis()
        var downloadedBg: String? = null
        var downloadedLogo: String? = null
        val queryCandidates = buildTitleQueries(entry.title)

        fun saveHero(bmp: Bitmap): Boolean {
            val out = File(dir, "$bgPrefix$stampTime.webp")
            val ok = saveImage(bmp, out, Bitmap.CompressFormat.WEBP_LOSSY, 88)
            if (ok) downloadedBg = out.absolutePath
            return ok
        }

        fun saveLogo(bmp: Bitmap): Boolean {
            val out = File(dir, "$logoPrefix$stampTime.png")
            val ok = saveImage(bmp, out, Bitmap.CompressFormat.PNG, 100)
            if (ok) downloadedLogo = out.absolutePath
            return ok
        }

        // 1. Steam (hero + transparent PNG logo) from official asset paths
        if (entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES) {
            for (q in queryCandidates) {
                val appId = findSteamAppId(q, probe) ?: continue
                val assets = steamAssetUrls(appId, probe)
                if (needLogo && downloadedLogo == null) {
                    for (url in assets.logoUrls) {
                        val bmp = downloadBitmap(url, LOGO_MAX_EDGE, probe = probe) ?: continue
                        val saved = isValidTransparentLogo(bmp) && saveLogo(bmp)
                        bmp.recycle()
                        if (saved) break
                    }
                }
                if (needBg && downloadedBg == null) {
                    for (url in assets.heroUrls) {
                        val bmp = downloadBitmap(url, HERO_MAX_EDGE, probe = probe) ?: continue
                        val saved = bmp.width >= 300 && saveHero(bmp)
                        bmp.recycle()
                        if (saved) break
                    }
                }
                if ((!needBg || downloadedBg != null) && (!needLogo || downloadedLogo != null)) break
            }
        }

        // 2. English Wikipedia Article Infobox Logos (handles Fortnite, Genshin Impact, Minecraft, etc.)
        if (needLogo && downloadedLogo == null && entry.section == HubSection.GAMES) {
            for (q in queryCandidates) {
                val url = findWikipediaArticleLogoUrl(q, probe) ?: continue
                if (downloadAndSaveWikiLogo(url, probe, ::saveLogo)) break
            }
        }

        // 3. Wikimedia Commons Search fallback (without restrictive filetype filter)
        if (needLogo && downloadedLogo == null && entry.section == HubSection.GAMES) {
            for (q in queryCandidates) {
                val url = findWikimediaCommonsLogoUrl(q, probe) ?: continue
                if (downloadAndSaveWikiLogo(url, probe, ::saveLogo)) break
            }
        }

        // 4. Wikipedia article lead image (official cover / key art). Covers are non-free files, hence pilicense=any.
        //    Fills the hero for Android/console titles that are not on Steam.
        if (needBg && downloadedBg == null && (entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES)) {
            for (q in queryCandidates) {
                val url = findWikipediaCoverUrl(q, probe) ?: continue
                val bmp = downloadBitmap(url, HERO_MAX_EDGE, userAgent = API_UA, probe = probe) ?: continue
                val saved = bmp.width >= 200 && saveHero(bmp)
                bmp.recycle()
                if (saved) break
            }
        }

        // 5. Google Play Store 1024x500 Feature Graphic
        //    Title search fallback is ONLY used for GAMES/CONSOLES (never for emulators/hubs).
        if (needBg && downloadedBg == null) {
            val allowTitleSearch = (entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES)
            findPlayStoreHeroUrl(entry.packageName, entry.title, allowTitleSearch, probe)?.let { playUrl ->
                downloadBitmap(playUrl, HERO_MAX_EDGE, probe = probe)?.let { bmp ->
                    if (bmp.width >= 360) saveHero(bmp)
                    bmp.recycle()
                }
            }
        }

        // Stamp only real outcomes: "ok" when something was saved, a timed "miss" when we were online but found
        // nothing (retried later). Offline runs leave no stamp, so the next launch tries again.
        when {
            downloadedBg != null || downloadedLogo != null -> runCatching { stampFile.writeText("ok") }
            probe.reachedNetwork -> runCatching { stampFile.writeText("miss:${System.currentTimeMillis()}") }
        }

        FetchedArtworkResult(
            backgroundPath = downloadedBg ?: entry.customBackgroundPath,
            logoPath = downloadedLogo ?: entry.customLogoPath
        )
    }

    private fun downloadAndSaveWikiLogo(url: String, probe: Probe, save: (Bitmap) -> Boolean): Boolean {
        val bmp = downloadBitmap(url, LOGO_MAX_EDGE, userAgent = API_UA, probe = probe) ?: return false
        var saved = false
        if (isValidTransparentLogo(bmp)) {
            val fixed = invertIfDarkMonochrome(bmp)
            saved = save(fixed)
            if (fixed !== bmp) fixed.recycle()
        }
        bmp.recycle()
        return saved
    }

    private fun buildTitleQueries(rawTitle: String): List<String> {
        val clean = rawTitle
            .replace(Regex("[:\\-–—]+"), " ")
            .replace(Regex("\\s+"), " ")
            .trim()
        if (clean.isBlank()) return emptyList()
        val strippedRoman = clean
            .replace(Regex("\\s+(II|III|IV|V|HD|Remastered|Optimized|Recompiled)$", RegexOption.IGNORE_CASE), "")
            .trim()
        return listOf(clean, strippedRoman).filter { it.length >= 2 }.distinct()
    }

    private fun normalizeAlphaNum(text: String): String =
        text.lowercase().replace(Regex("[^a-z0-9]"), "")

    private fun findSteamAppId(query: String, probe: Probe): Int? {
        val encoded = URLEncoder.encode(query, "UTF-8")
        val body = httpGetString(
            "https://store.steampowered.com/api/storesearch/?term=$encoded&l=english&cc=US",
            API_UA,
            probe
        ) ?: return null
        return runCatching {
            val root = JSONObject(body)
            val items = root.optJSONArray("items") ?: return@runCatching null
            val targetNorm = normalizeAlphaNum(query)
            if (targetNorm.length < 3) return@runCatching null

            var fallbackId: Int? = null
            for (i in 0 until items.length()) {
                val obj = items.optJSONObject(i) ?: continue
                val name = obj.optString("name", "")
                // Whole words only: "Ghost of Tsushima" / "Demon's Souls" are games, not OST/demo listings
                if (isNonGameSteamListing(name)) continue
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

    private class SteamAssetUrls(val heroUrls: List<String>, val logoUrls: List<String>)

    /**
     * Official asset URLs for [appId]. GetItems returns `asset_url_format` (with the hashed folder of newer uploads)
     * plus the file name of each asset; legacy unhashed CDN paths are kept only as a fallback for older apps.
     * Hero order favours wide art for the 21:9 hub (library hero, then header), portrait capsule last.
     */
    private fun steamAssetUrls(appId: Int, probe: Probe): SteamAssetUrls {
        val heroes = ArrayList<String>()
        val logos = ArrayList<String>()
        val input = """{"ids":[{"appid":$appId}],"context":{"language":"english","country_code":"US"},"data_request":{"include_assets":true}}"""
        val body = httpGetString(
            "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=${URLEncoder.encode(input, "UTF-8")}",
            API_UA,
            probe
        )
        runCatching {
            val assets = JSONObject(body ?: return@runCatching)
                .optJSONObject("response")
                ?.optJSONArray("store_items")
                ?.optJSONObject(0)
                ?.optJSONObject("assets")
                ?: return@runCatching
            val format = assets.optString("asset_url_format").takeIf { it.contains("\${FILENAME}") } ?: return@runCatching
            fun url(key: String): String? =
                assets.optString(key).takeIf { it.isNotBlank() }?.let { STEAM_ASSET_BASE + format.replace("\${FILENAME}", it) }
            listOf("library_hero", "header", "library_capsule_2x", "library_capsule").mapNotNullTo(heroes, ::url)
            // The library logo shares the app's asset folder but is not listed by GetItems.
            logos += STEAM_ASSET_BASE + format.replace("\${FILENAME}", "logo.png")
        }
        heroes += listOf("library_hero.jpg", "header.jpg", "library_600x900_2x.jpg").map { "$STEAM_LEGACY_BASE$appId/$it" }
        logos += "$STEAM_LEGACY_BASE$appId/logo.png"
        return SteamAssetUrls(heroes.distinct(), logos.distinct())
    }

    private fun findWikipediaArticleLogoUrl(title: String, probe: Probe): String? {
        val clean = title.trim()
        if (clean.length < 2) return null

        // Direct article lookup, then search "<Title> video game" if needed
        fetchWikiImagesForTitle(clean, clean, probe)?.let { return it }

        val searchJson = httpGetString(
            "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch=${URLEncoder.encode("$clean video game", "UTF-8")}&srlimit=1&format=json",
            API_UA,
            probe
        ) ?: return null
        val matchedArticle = runCatching {
            JSONObject(searchJson).optJSONObject("query")
                ?.optJSONArray("search")
                ?.optJSONObject(0)
                ?.optString("title", "")
        }.getOrNull()?.takeIf { it.isNotBlank() && !it.equals(clean, ignoreCase = true) } ?: return null

        return fetchWikiImagesForTitle(matchedArticle, clean, probe)
    }

    private fun fetchWikiImagesForTitle(articleTitle: String, gameTitle: String, probe: Probe): String? {
        val apiUrl = "https://en.wikipedia.org/w/api.php?action=query&titles=${URLEncoder.encode(articleTitle, "UTF-8")}&redirects=1&generator=images&gimlimit=35&prop=imageinfo&iiprop=url|mime&iiurlwidth=960&format=json"
        val body = httpGetString(apiUrl, API_UA, probe) ?: return null
        return pickBestLogoFromMediaWikiPages(body, gameTitle, requireWordInTitle = false)
    }

    /** Lead image of the game's English Wikipedia article, only when the article title matches the game title. */
    private fun findWikipediaCoverUrl(gameTitle: String, probe: Probe): String? {
        val clean = gameTitle.trim()
        val normGame = normalizeAlphaNum(clean)
        if (normGame.length < 3) return null
        val searchJson = httpGetString(
            "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch=${URLEncoder.encode("$clean video game", "UTF-8")}&srlimit=3&format=json",
            API_UA,
            probe
        ) ?: return null
        val article = runCatching {
            val hits = JSONObject(searchJson).optJSONObject("query")?.optJSONArray("search") ?: return@runCatching null
            (0 until hits.length())
                .mapNotNull { hits.optJSONObject(it)?.optString("title") }
                .firstOrNull { normalizeAlphaNum(it.substringBefore(" (")).let { t -> t == normGame || t.startsWith(normGame) } }
        }.getOrNull() ?: return null
        val body = httpGetString(
            "https://en.wikipedia.org/w/api.php?action=query&titles=${URLEncoder.encode(article, "UTF-8")}&redirects=1&prop=pageimages&piprop=thumbnail&pithumbsize=1280&pilicense=any&format=json",
            API_UA,
            probe
        ) ?: return null
        return runCatching {
            val pages = JSONObject(body).optJSONObject("query")?.optJSONObject("pages") ?: return@runCatching null
            val keys = pages.keys()
            while (keys.hasNext()) {
                val src = pages.optJSONObject(keys.next())?.optJSONObject("thumbnail")?.optString("source")
                if (!src.isNullOrBlank() && !src.endsWith(".svg.png")) return@runCatching src
            }
            null
        }.getOrNull()
    }

    private fun findWikimediaCommonsLogoUrl(gameTitle: String, probe: Probe): String? {
        val clean = gameTitle.trim()
        if (clean.length < 2) return null
        val q = URLEncoder.encode("$clean logo", "UTF-8")
        val url = "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch=$q&gsrnamespace=6&gsrlimit=10&prop=imageinfo&iiprop=url|mime&iiurlwidth=960&format=json"
        val body = httpGetString(url, API_UA, probe) ?: return null
        return pickBestLogoFromMediaWikiPages(body, clean, requireWordInTitle = true)
    }

    private fun pickBestLogoFromMediaWikiPages(
        jsonBody: String,
        gameTitle: String,
        requireWordInTitle: Boolean
    ): String? {
        val normGame = normalizeAlphaNum(gameTitle)
        val firstWord = gameTitle.trim().split(Regex("\\s+")).firstOrNull()?.lowercase().orEmpty()
        return runCatching {
            val pages = JSONObject(jsonBody).optJSONObject("query")?.optJSONObject("pages") ?: return@runCatching null
            var bestScore = Int.MIN_VALUE
            var bestUrl: String? = null
            val keys = pages.keys()
            while (keys.hasNext()) {
                val page = pages.optJSONObject(keys.next()) ?: continue
                val fileTitle = page.optString("title", "")
                val lowTitle = fileTitle.lowercase()
                if (WIKI_UI_EXCLUSIONS.any { it in lowTitle }) continue
                if (!lowTitle.contains("logo") && !lowTitle.contains("wordmark")) continue
                if (requireWordInTitle && firstWord.length >= 3 && !lowTitle.contains(firstWord)) continue

                val ii = page.optJSONArray("imageinfo")?.optJSONObject(0) ?: continue
                val mime = ii.optString("mime", "")
                if (mime != "image/svg+xml" && mime != "image/png") continue

                val candidateUrl = ii.optString("thumburl", "").ifBlank { ii.optString("url", "") }
                if (candidateUrl.isBlank()) continue

                var score = 0
                val normFile = normalizeAlphaNum(fileTitle.removePrefix("File:"))
                if (normGame.isNotEmpty() && (normFile.startsWith("${normGame}logo") || normFile.startsWith("${normGame}wordmark"))) {
                    score += 50
                } else if (normGame.isNotEmpty() && normFile.contains(normGame)) {
                    score += 25
                }
                if (mime == "image/svg+xml") score += 10
                if ("higher_quality" in lowTitle) score += 12
                if ("lego" in lowTitle || "festival" in lowTitle || "marketplace" in lowTitle ||
                    "tcg" in lowTitle || "studio" in lowTitle || "developer" in lowTitle || "engine" in lowTitle
                ) {
                    score -= 30
                }
                if ("booth" in lowTitle || "icon" in lowTitle) score -= 20

                if (score > bestScore) {
                    bestScore = score
                    bestUrl = candidateUrl
                }
            }
            if (bestScore >= 0) bestUrl else null
        }.getOrNull()
    }

    private fun findPlayStoreHeroUrl(packageName: String?, title: String, allowTitleSearch: Boolean, probe: Probe): String? {
        val fgPattern = Regex("""500\s*,\s*1024\][^\]]*?,\s*"(https://play-lh\.googleusercontent\.com/[^"]+)"""")
        val ssPattern = Regex("""data-screenshot-index="0"[^>]*><img[^>]+src="(https://play-lh\.googleusercontent\.com/[^"=]+)""")

        if (!packageName.isNullOrBlank()) {
            val html = httpGetString(
                "https://play.google.com/store/apps/details?id=${URLEncoder.encode(packageName, "UTF-8")}&hl=en&gl=US",
                DESKTOP_UA,
                probe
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
            val sHtml = httpGetString(searchUrl, DESKTOP_UA, probe)
            if (sHtml != null) {
                val fg = fgPattern.find(sHtml)?.groupValues?.getOrNull(1)
                if (!fg.isNullOrBlank()) return normalizePlayLhUrl(fg, 1280)
            }
        }
        return null
    }

    private fun normalizePlayLhUrl(raw: String, width: Int): String =
        "${raw.substringBefore("=")}=w$width"

    private fun openConnection(urlStr: String, userAgent: String): HttpURLConnection =
        (URL(urlStr).openConnection() as HttpURLConnection).apply {
            connectTimeout = 6000
            readTimeout = 8000
            instanceFollowRedirects = true
            setRequestProperty("User-Agent", userAgent)
            setRequestProperty("Accept-Language", "en-US,en;q=0.9")
        }

    private fun httpGetString(urlStr: String, userAgent: String, probe: Probe): String? {
        var conn: HttpURLConnection? = null
        return try {
            conn = openConnection(urlStr, userAgent)
            val code = conn.responseCode
            probe.reachedNetwork = true
            if (code !in 200..299) return null
            conn.inputStream.bufferedReader().use { it.readText() }
        } catch (_: Exception) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    /** Downloads (size-capped) and decodes straight to at most [maxEdge] px, in software so pixels can be read. */
    private fun downloadBitmap(urlStr: String, maxEdge: Int, userAgent: String = DESKTOP_UA, probe: Probe): Bitmap? {
        var conn: HttpURLConnection? = null
        return try {
            conn = openConnection(urlStr, userAgent)
            val code = conn.responseCode
            probe.reachedNetwork = true
            if (code !in 200..299) return null
            if (conn.contentLengthLong > MAX_DOWNLOAD_BYTES) return null
            val bytes = conn.inputStream.use { input ->
                val buf = java.io.ByteArrayOutputStream()
                val chunk = ByteArray(16 * 1024)
                while (true) {
                    val n = input.read(chunk)
                    if (n < 0) break
                    buf.write(chunk, 0, n)
                    if (buf.size() > MAX_DOWNLOAD_BYTES) return null
                }
                buf.toByteArray()
            }
            if (bytes.size < 512) return null
            ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(bytes))) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val largest = maxOf(info.size.width, info.size.height)
                if (largest > maxEdge) {
                    val scale = maxEdge.toFloat() / largest
                    decoder.setTargetSize(
                        (info.size.width * scale).toInt().coerceAtLeast(1),
                        (info.size.height * scale).toInt().coerceAtLeast(1)
                    )
                }
            }
        } catch (_: Exception) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    fun isValidTransparentLogo(bmp: Bitmap): Boolean {
        if (!bmp.hasAlpha() || bmp.width < 64 || bmp.height < 24) return false

        val w = bmp.width
        val h = bmp.height
        val cornerCoords = listOf(0 to 0, (w - 1) to 0, 0 to (h - 1), (w - 1) to (h - 1))
        var transparentCorners = 0
        for ((cx, cy) in cornerCoords) {
            if (((bmp.getPixel(cx, cy) ushr 24) and 0xFF) < 40) transparentCorners++
        }

        val sample = Bitmap.createScaledBitmap(bmp, 40, 40, true)
        val pixels = IntArray(40 * 40)
        sample.getPixels(pixels, 0, 40, 0, 0, 40, 40)
        if (sample !== bmp && !sample.isRecycled) sample.recycle()

        var transparentCount = 0
        for (c in pixels) {
            if (((c ushr 24) and 0xFF) < 35) transparentCount++
        }
        val tRatio = transparentCount.toFloat() / pixels.size.toFloat()
        return tRatio >= 0.025f || transparentCorners >= 2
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
        if (avgLum >= 75.0 || avgSat >= 0.25) return bmp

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

    private fun saveImage(bmp: Bitmap, out: File, format: Bitmap.CompressFormat, quality: Int): Boolean = runCatching {
        FileOutputStream(out).use { fos -> bmp.compress(format, quality, fos) }
        true
    }.getOrElse {
        out.delete()
        false
    }
}
