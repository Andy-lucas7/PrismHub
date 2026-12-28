package com.prismhub.app.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubSection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

data class GameMatch(
    val name: String,
    val steamAppId: Int?,
    val steamGridDbId: Int?,
    val thumbUrl: String?,
    val year: Int? = null
)

data class AppliedArtwork(val backgroundPath: String?, val logoPath: String?, val iconPath: String?)

data class FetchedArtworkResult(
    val backgroundPath: String?,
    val logoPath: String?
)

/**
 * Resolves real game cover artwork and transparent game logos automatically using:
 * 1. Steam: app id from the public store search, then the official asset paths from
 *    IStoreBrowseService/GetItems (newer assets live under hashed folders, so URLs are never
 *    guessed when the API answers); SteamGridDB with the user's key
 * 2. English Wikipedia article images (official game wordmarks/logos)
 * 3. Wikimedia Commons transparent PNG/SVG search (with dark-monochrome auto-inversion)
 * 4. English Wikipedia article lead image (cover / key art) for titles that are not on Steam
 * 5. Google Play Store official 1024x500 feature graphic (by packageName or title search for games)
 */
object OnlineArtworkFetcher {

    private const val DESKTOP_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36"
    internal const val API_UA = "PrismHub/1.0 (https://github.com/Andy-lucas7/PrismHub)"
    private const val STEAM_ASSET_BASE = "https://shared.akamai.steamstatic.com/store_item_assets/"
    private const val STEAM_LEGACY_BASE = "https://cdn.cloudflare.steamstatic.com/steam/apps/"

    /** After a search that reached the network but found nothing, automatic retries wait this long. */
    private const val MISS_RETRY_MS = 24L * 60 * 60 * 1000
    private const val HERO_MAX_EDGE = 1920
    private const val LOGO_MAX_EDGE = 1024
    private const val MAX_DOWNLOAD_BYTES = 12 * 1024 * 1024

    private val NON_GAME_STEAM_WORDS = Regex("\\b(soundtrack|ost|demo|dlc|artbook|season pass)\\b", RegexOption.IGNORE_CASE)

    /** Soundtrack / demo / DLC listings, matched as whole words ("Ghost of Tsushima" and "Demon's Souls" are games). */
    internal fun isNonGameSteamListing(name: String): Boolean = NON_GAME_STEAM_WORDS.containsMatchIn(name)

    private val WIKI_UI_EXCLUSIONS = listOf(
        "commons-logo", "wikidata", "wikibooks", "wikiquote", "wikisource", "wiktionary",
        "ambox", "question_book", "oojs", "symbol_", "lock-", "padlock", "disambig",
        "folder", "steady", "increase", "decrease", "speakerlink", "crystal_clear",
        "nuvola", "edit-clear", "wikimedia", "portal"
    )

    /** Bump to re-fetch auto artwork once (v5: Steam logo-free hero first, Play feature graphic first). */
    private const val ART_VERSION = "v6"
    private val OLD_ART_VERSIONS = listOf("v3", "v4", "v5")

    private fun artworkDir(context: Context): File =
        File(context.filesDir, "prism_artwork").apply { mkdirs() }

    private fun sanitizeId(raw: String): String =
        raw.replace(Regex("[^A-Za-z0-9_-]"), "_").take(44)

    suspend fun fetchForEntry(
        context: Context,
        entry: HubEntry,
        forceRefresh: Boolean = false,
        steamGridDbKey: String? = null
    ): FetchedArtworkResult = withContext(Dispatchers.IO) {
        val needBg = forceRefresh || entry.customBackgroundPath.isNullOrBlank() || !File(entry.customBackgroundPath).exists() ||
            needsArtworkUpgrade(context, entry)
        val needLogoBase = forceRefresh || (entry.section == HubSection.GAMES &&
            (entry.customLogoPath.isNullOrBlank() || !File(entry.customLogoPath).exists()))

        val staleAuto = OLD_ART_VERSIONS.any { File(artworkDir(context), "auto_${it}_${sanitizeId(entry.id)}.stamp").exists() } &&
            !File(artworkDir(context), "auto_${ART_VERSION}_${sanitizeId(entry.id)}.stamp").exists()
        if (!needBg && !needLogoBase && !staleAuto) {
            return@withContext FetchedArtworkResult(entry.customBackgroundPath, entry.customLogoPath)
        }

        val dir = artworkDir(context)
        val sid = sanitizeId(entry.id)
        val stampFile = File(dir, "auto_${ART_VERSION}_$sid.stamp")
        val autoBgFile = File(dir, "auto_bg_$sid.webp")
        // v4 prefers logo-free art: art fetched by older versions (often with the logo baked in) is re-fetched once
        val oldStamps = OLD_ART_VERSIONS.map { File(dir, "auto_${it}_$sid.stamp") }.filter { it.exists() }
        val autoLogoOld = File(dir, "auto_logo_$sid.png")
        var refetchLogo = false
        if (!stampFile.exists() && oldStamps.isNotEmpty()) {
            autoBgFile.delete()
            // v6 matches sequels by number (Dungeons II never takes Dungeons' art): automatic
            // logos from before are fetched again; art the user picked is never touched
            if (entry.customLogoPath == autoLogoOld.absolutePath || entry.customLogoPath.isNullOrBlank()) {
                refetchLogo = autoLogoOld.delete()
            }
            oldStamps.forEach { it.delete() }
        }
        val userBg = entry.customBackgroundPath?.takeUnless { it == autoBgFile.absolutePath }
        val existingBg = autoBgFile.takeIf { it.exists() && !forceRefresh }?.absolutePath
        val autoLogoFile = File(dir, "auto_logo_$sid.png")
        val existingLogo = autoLogoFile.takeIf { it.exists() && !forceRefresh }?.absolutePath
        val needLogo = needLogoBase || refetchLogo
        val userLogo = entry.customLogoPath?.takeUnless { it == autoLogoFile.absolutePath }

        if (!forceRefresh && stampFile.exists()) {
            // A "miss" (online, nothing found) is retried after MISS_RETRY_MS; a hit stays done
            val missAt = runCatching { stampFile.readText() }.getOrDefault("").removePrefix("miss:").toLongOrNull()
            val retryDue = missAt != null && System.currentTimeMillis() - missAt > MISS_RETRY_MS
            if (!retryDue) {
                return@withContext FetchedArtworkResult(
                    backgroundPath = userBg ?: existingBg,
                    logoPath = userLogo ?: existingLogo
                )
            }
        }

        // Purge stale v1/v2 search hits for emulators/hubs
        listOf("auto_checked_$sid.stamp", "auto_v2_$sid.stamp").forEach { old ->
            val f = File(dir, old)
            if (f.exists()) f.delete()
        }

        var resolvedBg: String? = userBg ?: existingBg
        var resolvedLogo: String? = userLogo ?: existingLogo
        var anyNetworkSuccess = false

        val queryCandidates = buildTitleQueries(entry.title)
        var steamAssetsForFallback: SteamAssetUrls? = null

        // 1. Steam CDN (hero + transparent PNG logo)
        if (entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES) {
            for (q in queryCandidates) {
                val appId = findSteamAppId(q)
                if (appId != null) {
                    anyNetworkSuccess = true
                    val assets = steamAssetUrls(appId).also { steamAssetsForFallback = it }
                    if (needLogo && resolvedLogo.isNullOrBlank()) {
                        for (logoUrl in assets.logoUrls) {
                            val bmp = downloadBitmap(logoUrl, maxDim = LOGO_MAX_EDGE) ?: continue
                            if (isValidTransparentLogo(bmp)) {
                                val out = File(dir, "auto_logo_$sid.png")
                                if (savePng(bmp, out)) resolvedLogo = out.absolutePath
                            }
                            if (!bmp.isRecycled) bmp.recycle()
                            if (!resolvedLogo.isNullOrBlank()) break
                        }
                    }
                    if (needBg && resolvedBg.isNullOrBlank()) {
                        // library_hero is Steam's logo-free key art; the others have the logo baked in
                        val heroUrls = assets.logoFreeHeroUrls
                        for (hu in heroUrls) {
                            val bmp = downloadBitmap(hu, maxDim = HERO_MAX_EDGE)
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

        // 1b. SteamGridDB (community art in Steam's formats, also for games that are not on Steam):
        //     heroes are logo-free by the site's rules; logos are transparent PNGs.
        val sgdbKey = steamGridDbKey?.trim().orEmpty()
        val isGame = entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES
        if (sgdbKey.isNotEmpty() && isGame && ((needBg && resolvedBg.isNullOrBlank()) || (needLogo && resolvedLogo.isNullOrBlank()))) {
            val gameId = queryCandidates.firstNotNullOfOrNull { findSteamGridDbGameId(it, sgdbKey) }
            if (gameId != null) {
                anyNetworkSuccess = true
                if (needBg && resolvedBg.isNullOrBlank()) {
                    steamGridDbAssetUrls("heroes", gameId, sgdbKey).firstNotNullOfOrNull { url ->
                        downloadBitmap(url, userAgent = API_UA, maxDim = HERO_MAX_EDGE)?.takeIf { it.width >= 600 }
                    }?.let { bmp ->
                        val out = File(dir, "auto_bg_$sid.webp")
                        if (saveWebp(bmp, out)) resolvedBg = out.absolutePath
                        if (!bmp.isRecycled) bmp.recycle()
                    }
                }
                if (needLogo && resolvedLogo.isNullOrBlank()) {
                    steamGridDbAssetUrls("logos", gameId, sgdbKey).firstNotNullOfOrNull { url ->
                        downloadBitmap(url, userAgent = API_UA, maxDim = LOGO_MAX_EDGE)?.takeIf { isValidTransparentLogo(it) }
                    }?.let { bmp ->
                        val out = File(dir, "auto_logo_$sid.png")
                        if (savePng(bmp, out)) resolvedLogo = out.absolutePath
                        if (!bmp.isRecycled) bmp.recycle()
                    }
                }
            }
        }

        // 1c. Steam art with the logo baked in, only when nothing logo-free was found
        val fallbackAssets = steamAssetsForFallback
        if (fallbackAssets != null && needBg && resolvedBg.isNullOrBlank()) {
            for (hu in fallbackAssets.withLogoHeroUrls) {
                val bmp = downloadBitmap(hu, maxDim = HERO_MAX_EDGE) ?: continue
                val ok = bmp.width >= 300
                if (ok) {
                    val out = File(dir, "auto_bg_$sid.webp")
                    if (saveWebp(bmp, out)) resolvedBg = out.absolutePath
                }
                if (!bmp.isRecycled) bmp.recycle()
                if (ok && !resolvedBg.isNullOrBlank()) break
            }
        }

        // 2. English Wikipedia Article Infobox Logos (handles Fortnite, Genshin Impact, Minecraft, etc.)
        if (needLogo && resolvedLogo.isNullOrBlank() && entry.section == HubSection.GAMES) {
            for (q in queryCandidates) {
                val wikiArticleLogo = findWikipediaArticleLogoUrl(q)
                if (wikiArticleLogo != null) {
                    anyNetworkSuccess = true
                    downloadBitmap(wikiArticleLogo, userAgent = API_UA, maxDim = LOGO_MAX_EDGE)?.let { bmp ->
                        if (isValidTransparentLogo(bmp)) {
                            val fixed = invertIfDarkMonochrome(bmp)
                            val out = File(dir, "auto_logo_$sid.png")
                            if (savePng(fixed, out)) resolvedLogo = out.absolutePath
                            if (fixed !== bmp && !fixed.isRecycled) fixed.recycle()
                        }
                        if (!bmp.isRecycled) bmp.recycle()
                    }
                    if (!resolvedLogo.isNullOrBlank()) break
                }
            }
        }

        // 3. Wikimedia Commons Search fallback (without restrictive filetype filter)
        if (needLogo && resolvedLogo.isNullOrBlank() && entry.section == HubSection.GAMES) {
            for (q in queryCandidates) {
                val commonsUrl = findWikimediaCommonsLogoUrl(q)
                if (commonsUrl != null) {
                    anyNetworkSuccess = true
                    downloadBitmap(commonsUrl, userAgent = API_UA, maxDim = LOGO_MAX_EDGE)?.let { bmp ->
                        if (isValidTransparentLogo(bmp)) {
                            val fixed = invertIfDarkMonochrome(bmp)
                            val out = File(dir, "auto_logo_$sid.png")
                            if (savePng(fixed, out)) resolvedLogo = out.absolutePath
                            if (fixed !== bmp && !fixed.isRecycled) fixed.recycle()
                        }
                        if (!bmp.isRecycled) bmp.recycle()
                    }
                    if (!resolvedLogo.isNullOrBlank()) break
                }
            }
        }

        // 4. Wikipedia article lead image (official cover / key art). Covers are non-free files, hence
        //    pilicense=any. Fills the picture for Android/console titles that are not on Steam.
        if (needBg && resolvedBg.isNullOrBlank() && isGame) {
            for (q in queryCandidates) {
                val url = findWikipediaCoverUrl(q) ?: continue
                anyNetworkSuccess = true
                val bmp = downloadBitmap(url, userAgent = API_UA, maxDim = HERO_MAX_EDGE) ?: continue
                val ok = bmp.width >= 200
                if (ok) {
                    val out = File(dir, "auto_bg_$sid.webp")
                    if (saveWebp(bmp, out)) resolvedBg = out.absolutePath
                }
                if (!bmp.isRecycled) bmp.recycle()
                if (ok && !resolvedBg.isNullOrBlank()) break
            }
        }

        // 5. Google Play Store 1024x500 Feature Graphic
        //    Title search fallback is ONLY used for GAMES/CONSOLES (never for emulators/hubs).
        if (needBg && resolvedBg.isNullOrBlank()) {
            val allowTitleSearch = (entry.section == HubSection.GAMES || entry.section == HubSection.CONSOLES)
            // Feature graphic, falling back to a landscape store screenshot
            for ((url, hasLogo) in findPlayStoreArtCandidates(entry.packageName, entry.title, allowTitleSearch)) {
                anyNetworkSuccess = true
                val bmp = downloadBitmap(url, maxDim = HERO_MAX_EDGE) ?: continue
                val usable = bmp.width >= 600 && (hasLogo || bmp.width >= bmp.height * 1.3f)
                if (usable) {
                    val out = File(dir, "auto_bg_$sid.webp")
                    if (saveWebp(bmp, out)) resolvedBg = out.absolutePath
                }
                if (!bmp.isRecycled) bmp.recycle()
                if (usable && !resolvedBg.isNullOrBlank()) break
            }
        }

        // Stamp only real outcomes: done when something was found, a timed "miss" when we were
        // online but found nothing (retried later). Offline runs leave no stamp: the next launch tries again.
        when {
            !resolvedBg.isNullOrBlank() || !resolvedLogo.isNullOrBlank() -> runCatching { stampFile.writeText(ART_VERSION) }
            anyNetworkSuccess -> runCatching { stampFile.writeText("miss:${System.currentTimeMillis()}") }
        }

        FetchedArtworkResult(
            backgroundPath = resolvedBg,
            logoPath = resolvedLogo
        )
    }

    /** Disk path of the auto-fetched vertical grid cover (2:3) of an entry. */
    fun gridCoverFile(context: Context, entryId: String): File =
        File(artworkDir(context), "auto_grid2_${sanitizeId(entryId)}.webp")

    /** Marker: the saved grid cover has the game's logo printed in the art. */
    private fun gridLogoMarker(context: Context, entryId: String): File =
        File(artworkDir(context), "auto_grid2_logo_${sanitizeId(entryId)}.flag")

    fun gridHasLogo(context: Context, entryId: String): Boolean = gridLogoMarker(context, entryId).exists()

    /**
     * The game's vertical grid cover (2:3, the box front): Steam's library_600x900 art for the
     * game's app id, else a SteamGridDB grid when a key is set. Fetched once and kept on disk;
     * a failed lookup is remembered so it is not retried on every visit.
     */
    suspend fun fetchGridCover(context: Context, entry: HubEntry, steamGridDbKey: String?): String? = withContext(Dispatchers.IO) {
        val out = gridCoverFile(context, entry.id)
        if (out.exists() && out.length() > 0) return@withContext out.absolutePath
        if (entry.section != HubSection.GAMES && entry.section != HubSection.CONSOLES) return@withContext null
        // A miss without a SteamGridDB key is retried once a key is added
        val keyTag = if (steamGridDbKey.isNullOrBlank()) "nokey" else "key"
        val checked = File(artworkDir(context), "auto_grid2_checked_${keyTag}_${sanitizeId(entry.id)}.stamp")
        if (checked.exists()) return@withContext null

        // Covers from the first version had no logo marker: drop them so they are fetched again
        File(artworkDir(context), "auto_grid_${sanitizeId(entry.id)}.webp").delete()

        val queries = buildTitleQueries(entry.title)
        var network = false
        var saved = false
        var withLogo = false
        fun keep(bmp: Bitmap): Boolean {
            val ok = bmp.height > bmp.width && bmp.width >= 200 && saveWebp(bmp, out)
            if (!bmp.isRecycled) bmp.recycle()
            return ok
        }
        val key = steamGridDbKey?.trim().orEmpty()
        val sgdbId = if (key.isNotEmpty()) queries.firstNotNullOfOrNull { findSteamGridDbGameId(it, key) } else null
        // 1. A clean cover (no logo printed on it) from SteamGridDB
        if (sgdbId != null) {
            network = true
            for (u in steamGridDbAssetUrls("grids_clean", sgdbId, key)) {
                val bmp = downloadBitmap(u, userAgent = API_UA, maxDim = 1200) ?: continue
                if (keep(bmp)) { saved = true; break }
            }
        }
        // 2. Steam's library cover (logo printed on it)
        if (!saved) {
            val appId = queries.firstNotNullOfOrNull { findSteamAppId(it) }
            if (appId != null) {
                network = true
                for (u in steamAssetUrls(appId).portraitUrls) {
                    val bmp = downloadBitmap(u, maxDim = 1200) ?: continue
                    if (keep(bmp)) { saved = true; withLogo = true; break }
                }
            }
        }
        // 3. Any portrait cover from SteamGridDB (these usually carry the logo)
        if (!saved && sgdbId != null) {
            for (u in steamGridDbAssetUrls("grids", sgdbId, key)) {
                val bmp = downloadBitmap(u, userAgent = API_UA, maxDim = 1200) ?: continue
                if (keep(bmp)) { saved = true; withLogo = true; break }
            }
        }
        val marker = gridLogoMarker(context, entry.id)
        if (saved) runCatching { if (withLogo) marker.writeText("1") else marker.delete() }
        if (saved || network) runCatching { checked.writeText("1") }
        if (saved) out.absolutePath else null
    }

    internal fun buildTitleQueries(rawTitle: String): List<String> {
        val clean = rawTitle
            .replace(Regex("[:\\-–—]+"), " ")
            .replace(Regex("\\s+"), " ")
            .trim()
        if (clean.isBlank()) return emptyList()
        // Edition words go, the sequel number stays (it tells Dungeons II from Dungeons)
        val stripped = clean
            .replace(Regex("\\s+(HD|Remastered|Optimized|Recompiled)$", RegexOption.IGNORE_CASE), "")
            .trim()
        val n = sequelNumber(clean)
        // Same title with the number written the other way (II <-> 2)
        val swapped = if (n != null) stripped.replace(Regex("\\s+(${ROMAN_REGEX}|\\d{1,2})$", RegexOption.IGNORE_CASE), " $n").trim() else stripped
        return listOf(clean, stripped, swapped).filter { it.length >= 2 }.distinct()
    }

    /** Sequel number in a title: a trailing II..X or 2..20, as an Int; null for a first game. */
    fun sequelNumber(title: String): Int? {
        val words = title.replace(Regex("[:\\-–—()\\[\\]]+"), " ").trim().split(Regex("\\s+"))
        // The number is the last word, or the one before a subtitle-like ending word
        for (w in words.reversed().take(3)) {
            val up = w.uppercase()
            ROMAN[up]?.let { return it }
            w.toIntOrNull()?.let { if (it in 2..20) return it }
        }
        return null
    }

    /** A result whose name is the same game: same sequel number and the same words (II == 2). */
    private fun sameGame(wanted: String, candidate: String): Boolean {
        if (sequelNumber(wanted) != sequelNumber(candidate)) return false
        return normalizeTitle(wanted) == normalizeTitle(candidate)
    }

    private fun normalizeTitle(t: String): String =
        t.split(Regex("\\s+")).joinToString(" ") { w -> ROMAN[w.uppercase().trim(':', ',', '.')]?.toString() ?: w }
            .let(::normalizeAlphaNum)

    private val ROMAN = mapOf("II" to 2, "III" to 3, "IV" to 4, "V" to 5, "VI" to 6, "VII" to 7, "VIII" to 8, "IX" to 9, "X" to 10)
    private const val ROMAN_REGEX = "II|III|IV|V|VI|VII|VIII|IX|X"

    private fun normalizeAlphaNum(text: String): String =
        text.lowercase().replace(Regex("[^a-z0-9]"), "")

    internal fun findSteamAppId(query: String): Int? {
        val encoded = URLEncoder.encode(query, "UTF-8")
        val body = httpGetString(
            "https://store.steampowered.com/api/storesearch/?term=$encoded&l=english&cc=US",
            API_UA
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
                if (sequelNumber(name) != sequelNumber(query)) continue
                if (norm == targetNorm || normalizeTitle(name) == normalizeTitle(query)) return@runCatching id
                val nt = normalizeTitle(name)
                val qt = normalizeTitle(query)
                // Close names only (an edition suffix), never a much shorter or longer title
                if (fallbackId == null && (nt.startsWith(qt) || qt.startsWith(nt)) &&
                    kotlin.math.min(nt.length, qt.length) * 10 >= kotlin.math.max(nt.length, qt.length) * 7
                ) {
                    fallbackId = id
                }
            }
            fallbackId
        }.getOrNull()
    }

    /**
     * Official Steam asset URLs for an app. GetItems returns `asset_url_format` (with the hashed
     * folder of newer uploads) plus each asset's file name; the legacy unhashed CDN paths stay only
     * as a fallback for older apps (they 404 for newer ones).
     */
    private class SteamAssetUrls(
        /** Steam's logo-free key art (library hero). */
        val logoFreeHeroUrls: List<String>,
        /** Wide art with the logo printed on it (header, capsules). */
        val withLogoHeroUrls: List<String>,
        /** Vertical library cover (2:3). */
        val portraitUrls: List<String>,
        val logoUrls: List<String>
    )

    private fun steamAssetUrls(appId: Int): SteamAssetUrls {
        val hero = ArrayList<String>()
        val withLogo = ArrayList<String>()
        val portrait = ArrayList<String>()
        val logos = ArrayList<String>()
        val input = """{"ids":[{"appid":$appId}],"context":{"language":"english","country_code":"US"},"data_request":{"include_assets":true}}"""
        val body = httpGetString(
            "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=${URLEncoder.encode(input, "UTF-8")}",
            API_UA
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
            listOf("library_hero").mapNotNullTo(hero, ::url)
            listOf("library_capsule_2x", "header", "main_capsule").mapNotNullTo(withLogo, ::url)
            listOf("library_capsule_2x", "library_capsule").mapNotNullTo(portrait, ::url)
            // The library logo shares the app's asset folder but is not listed by GetItems
            logos += STEAM_ASSET_BASE + format.replace("\${FILENAME}", "logo.png")
        }
        hero += "$STEAM_LEGACY_BASE$appId/library_hero.jpg"
        withLogo += listOf("$STEAM_LEGACY_BASE$appId/library_600x900_2x.jpg", "$STEAM_LEGACY_BASE$appId/header.jpg")
        portrait += listOf("$STEAM_LEGACY_BASE$appId/library_600x900_2x.jpg", "$STEAM_LEGACY_BASE$appId/library_600x900.jpg")
        logos += "$STEAM_LEGACY_BASE$appId/logo.png"
        return SteamAssetUrls(hero.distinct(), withLogo.distinct(), portrait.distinct(), logos.distinct())
    }

    /** Lead image of the game's English Wikipedia article, only when the article title matches the game title. */
    private fun findWikipediaCoverUrl(gameTitle: String): String? {
        val clean = gameTitle.trim()
        val normGame = normalizeAlphaNum(clean)
        if (normGame.length < 3) return null
        val searchJson = httpGetString(
            "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch=${URLEncoder.encode("$clean video game", "UTF-8")}&srlimit=3&format=json",
            API_UA
        ) ?: return null
        val article = runCatching {
            val hits = JSONObject(searchJson).optJSONObject("query")?.optJSONArray("search") ?: return@runCatching null
            (0 until hits.length())
                .mapNotNull { hits.optJSONObject(it)?.optString("title") }
                .firstOrNull { t ->
                    val base = t.substringBefore(" (")
                    sequelNumber(base) == sequelNumber(clean) &&
                        normalizeAlphaNum(base).let { it == normGame || it.startsWith(normGame) }
                }
        }.getOrNull() ?: return null
        val body = httpGetString(
            "https://en.wikipedia.org/w/api.php?action=query&titles=${URLEncoder.encode(article, "UTF-8")}&redirects=1&prop=pageimages&piprop=thumbnail&pithumbsize=1280&pilicense=any&format=json",
            API_UA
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

    private fun findWikipediaArticleLogoUrl(title: String): String? {
        val clean = title.trim()
        if (clean.length < 2) return null

        // Direct article lookup, then search "<Title> video game" if needed
        fetchWikiImagesForTitle(clean, clean)?.let { return it }

        val searchJson = httpGetString(
            "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch=${URLEncoder.encode("$clean video game", "UTF-8")}&srlimit=1&format=json",
            API_UA
        ) ?: return null
        val matchedArticle = runCatching {
            JSONObject(searchJson).optJSONObject("query")
                ?.optJSONArray("search")
                ?.optJSONObject(0)
                ?.optString("title", "")
        }.getOrNull()?.takeIf {
            it.isNotBlank() && !it.equals(clean, ignoreCase = true) && sequelNumber(it.substringBefore(" (")) == sequelNumber(clean)
        } ?: return null

        return fetchWikiImagesForTitle(matchedArticle, clean)
    }

    private fun fetchWikiImagesForTitle(articleTitle: String, gameTitle: String): String? {
        val apiUrl = "https://en.wikipedia.org/w/api.php?action=query&titles=${URLEncoder.encode(articleTitle, "UTF-8")}&redirects=1&generator=images&gimlimit=35&prop=imageinfo&iiprop=url|mime&iiurlwidth=960&format=json"
        val body = httpGetString(apiUrl, API_UA) ?: return null
        return pickBestLogoFromMediaWikiPages(body, gameTitle, requireWordInTitle = false)
    }

    private fun findWikimediaCommonsLogoUrl(gameTitle: String): String? {
        val clean = gameTitle.trim()
        if (clean.length < 2) return null
        val q = URLEncoder.encode("$clean logo", "UTF-8")
        val url = "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch=$q&gsrnamespace=6&gsrlimit=10&prop=imageinfo&iiprop=url|mime&iiurlwidth=960&format=json"
        val body = httpGetString(url, API_UA) ?: return null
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
                val fileName = fileTitle.removePrefix("File:").substringBeforeLast('.')
                    .replace(Regex("(?i)\\b(logo|wordmark|svg|png)\\b"), " ").trim()
                if (sequelNumber(fileName) != sequelNumber(gameTitle)) continue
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

    /** Store art in order of preference: the feature graphic, then landscape screenshots. */
    private fun findPlayStoreArtCandidates(packageName: String?, title: String, allowTitleSearch: Boolean): List<Pair<String, Boolean>> {
        val fgPattern = Regex("""500\s*,\s*1024\][^\]]*?,\s*"(https://play-lh\.googleusercontent\.com/[^"]+)"""")
        val ssPattern = Regex("""data-screenshot-index="\d+"[^>]*><img[^>]+src="(https://play-lh\.googleusercontent\.com/[^"=]+)""")
        val out = mutableListOf<Pair<String, Boolean>>()

        if (!packageName.isNullOrBlank()) {
            val html = httpGetString(
                "https://play.google.com/store/apps/details?id=${URLEncoder.encode(packageName, "UTF-8")}&hl=en&gl=US",
                DESKTOP_UA
            )
            if (html != null) {
                // Feature graphic first: store screenshots carry marketing text ("Join 70M+ players")
                fgPattern.find(html)?.groupValues?.getOrNull(1)?.takeIf { it.isNotBlank() }
                    ?.let { out += normalizePlayLhUrl(it, 1280) to true }
                ssPattern.findAll(html).mapNotNull { it.groupValues.getOrNull(1) }.distinct().take(2)
                    .forEach { out += normalizePlayLhUrl(it, 1600) to false }
            }
        }
        if (out.isEmpty() && allowTitleSearch && title.isNotBlank()) {
            val searchUrl = "https://play.google.com/store/search?q=${URLEncoder.encode(title, "UTF-8")}&c=apps&hl=en&gl=US"
            httpGetString(searchUrl, DESKTOP_UA)?.let { sHtml ->
                fgPattern.find(sHtml)?.groupValues?.getOrNull(1)?.takeIf { it.isNotBlank() }
                    ?.let { out += normalizePlayLhUrl(it, 1280) to true }
            }
        }
        return out
    }

    /** Auto-fetched art from before v4 (likely with the logo baked in) that should be replaced once. */
    fun needsArtworkUpgrade(context: Context, entry: HubEntry): Boolean {
        val dir = artworkDir(context)
        val sid = sanitizeId(entry.id)
        val autoBg = File(dir, "auto_bg_$sid.webp").absolutePath
        val autoLogo = File(dir, "auto_logo_$sid.png").absolutePath
        return (entry.customBackgroundPath == autoBg || entry.customLogoPath == autoLogo) &&
            !File(dir, "auto_${ART_VERSION}_$sid.stamp").exists()
    }

    private fun normalizePlayLhUrl(raw: String, width: Int): String =
        "${raw.substringBefore("=")}=w$width"

    private const val SGDB_API = "https://www.steamgriddb.com/api/v2"

    // ── Manual "which game is this?" lookup (add/edit modal) ────────────────────

    /** Search across Steam's store and (with a key) SteamGridDB; Steam hits come with a capsule thumb. */
    suspend fun searchGames(query: String, steamGridDbKey: String?): List<GameMatch> = withContext(Dispatchers.IO) {
        val q = query.trim()
        if (q.length < 2) return@withContext emptyList()
        val out = mutableListOf<GameMatch>()
        runCatching {
            val body = httpGetString(
                "https://store.steampowered.com/api/storesearch/?term=${URLEncoder.encode(q, "UTF-8")}&l=english&cc=US",
                API_UA
            )
            val items = body?.let { JSONObject(it).optJSONArray("items") }
            if (items != null) for (i in 0 until items.length()) {
                val o = items.optJSONObject(i) ?: continue
                val name = o.optString("name")
                if (isNonGameSteamListing(name)) continue
                val id = o.optInt("id")
                if (id > 0 && name.isNotBlank()) {
                    // Newer apps only have hashed asset paths; the legacy capsule URL 404s for them
                    val tiny = o.optString("tiny_image").takeIf { it.startsWith("https://") }
                    out += GameMatch(name = name, steamAppId = id, steamGridDbId = null,
                        thumbUrl = tiny ?: "https://cdn.cloudflare.steamstatic.com/steam/apps/$id/capsule_231x87.jpg")
                }
            }
        }
        val key = steamGridDbKey?.trim().orEmpty()
        if (key.isNotEmpty()) runCatching {
            val body = httpGetString("$SGDB_API/search/autocomplete/${URLEncoder.encode(q, "UTF-8").replace("+", "%20")}", API_UA, bearer = key)
            val data = body?.let { JSONObject(it).optJSONArray("data") }
            if (data != null) for (i in 0 until data.length()) {
                val o = data.optJSONObject(i) ?: continue
                val name = o.optString("name")
                val id = o.optInt("id")
                if (id <= 0 || name.isBlank()) continue
                val existing = out.indexOfFirst { normalizeAlphaNum(it.name) == normalizeAlphaNum(name) }
                if (existing >= 0) out[existing] = out[existing].copy(steamGridDbId = id)
                else out += GameMatch(name = name, steamAppId = null, steamGridDbId = id, thumbUrl = null,
                    year = o.optLong("release_date").takeIf { it > 0 }?.let { java.time.Instant.ofEpochSecond(it).atZone(java.time.ZoneOffset.UTC).year })
            }
        }
        val top = out.take(8)
        if (key.isEmpty()) return@withContext top
        // SteamGridDB-only hits come without a picture: resolve one small grid thumb per hit, in parallel
        coroutineScope {
            top.map { m ->
                async {
                    val id = m.steamGridDbId
                    if (m.thumbUrl != null || id == null) m
                    else m.copy(thumbUrl = withTimeoutOrNull(6_000) { steamGridDbThumbUrl(id, key) })
                }
            }.awaitAll()
        }
    }

    /** Small preview of a SteamGridDB game's best wide grid (its "thumb", served by the CDN without auth). */
    private fun steamGridDbThumbUrl(gameId: Int, key: String): String? = runCatching {
        fun best(filters: String): String? {
            val body = httpGetString("$SGDB_API/grids/game/$gameId$filters", API_UA, bearer = key,
                connectTimeoutMs = 3_000, readTimeoutMs = 3_500) ?: return null
            val data = JSONObject(body).optJSONArray("data") ?: return null
            return (0 until data.length()).map { data.getJSONObject(it) }
                .sortedByDescending { it.optInt("score") }
                .firstNotNullOfOrNull { o -> o.optString("thumb").takeIf { it.startsWith("https://") } }
        }
        best("?types=static&nsfw=false&humor=false&dimensions=460x215,920x430")
            ?: best("?types=static&nsfw=false&humor=false")
    }.getOrNull()

    /** Thumbnails for the search list: decoded downsampled (at most ~480 px), never full size. */
    suspend fun loadThumb(url: String): Bitmap? = withContext(Dispatchers.IO) { downloadBitmap(url, maxDim = 480) }

    /**
     * Downloads the chosen game's art for a card: logo-free background (Steam hero → SteamGridDB
     * hero → Steam capsule), transparent logo and square icon. Saved as the user's own pick so
     * automatic re-fetches never replace it.
     */
    suspend fun applyGameMatch(context: Context, cardId: String, match: GameMatch, steamGridDbKey: String?): AppliedArtwork =
        withContext(Dispatchers.IO) {
            val dir = artworkDir(context)
            val sid = sanitizeId(cardId)
            val stamp = System.currentTimeMillis()
            val key = steamGridDbKey?.trim().orEmpty()
            val sgdbId = match.steamGridDbId
                ?: if (key.isNotEmpty()) findSteamGridDbGameId(match.name, key) else null

            fun saveFirst(urls: List<String>, name: String, png: Boolean, accept: (Bitmap) -> Boolean): String? {
                for (u in urls) {
                    val bmp = downloadBitmap(u, userAgent = if (u.contains("steamgriddb")) API_UA else DESKTOP_UA) ?: continue
                    val ok = accept(bmp)
                    var path: String? = null
                    if (ok) {
                        val f = File(dir, "${name}_${sid}_$stamp.${if (png) "png" else "webp"}")
                        if (if (png) savePng(bmp, f) else saveWebp(bmp, f)) path = f.absolutePath
                    }
                    if (!bmp.isRecycled) bmp.recycle()
                    if (path != null) return path
                }
                return null
            }

            val steam = match.steamAppId?.let { "https://cdn.cloudflare.steamstatic.com/steam/apps/$it" }
            val sgdbHeroes = if (sgdbId != null && key.isNotEmpty()) steamGridDbAssetUrls("heroes", sgdbId, key) else emptyList()
            val sgdbLogos = if (sgdbId != null && key.isNotEmpty()) steamGridDbAssetUrls("logos", sgdbId, key) else emptyList()
            val sgdbIcons = if (sgdbId != null && key.isNotEmpty()) steamGridDbAssetUrls("icons", sgdbId, key) else emptyList()

            val bg = saveFirst(
                listOfNotNull(steam?.let { "$it/library_hero.jpg" }) + sgdbHeroes +
                    listOfNotNull(steam?.let { "$it/header.jpg" }),
                "pick_bg", png = false
            ) { it.width >= 300 }
            val logo = saveFirst(
                listOfNotNull(steam?.let { "$it/logo.png" }) + sgdbLogos,
                "pick_logo", png = true
            ) { isValidTransparentLogo(it) }
            val icon = saveFirst(sgdbIcons, "pick_icon", png = true) { it.width >= 64 && it.height >= 64 }
            AppliedArtwork(backgroundPath = bg, logoPath = logo, iconPath = icon)
        }

    private fun findSteamGridDbGameId(query: String, key: String): Int? = runCatching {
        val body = httpGetString("$SGDB_API/search/autocomplete/${URLEncoder.encode(query, "UTF-8").replace("+", "%20")}", API_UA, bearer = key)
            ?: return null
        val data = JSONObject(body).optJSONArray("data") ?: return null
        if (data.length() == 0) return null
        val wanted = normalizeAlphaNum(query)
        val hits = (0 until data.length()).map { data.getJSONObject(it) }
            .filter { sequelNumber(it.optString("name")) == sequelNumber(query) }
        // Exact name match first, else the top hit with the same sequel number
        hits.firstOrNull { normalizeAlphaNum(it.optString("name")) == wanted || sameGame(query, it.optString("name")) }
            ?.optInt("id")
            ?: hits.firstOrNull()?.optInt("id")?.takeIf { it > 0 }
    }.getOrNull()

    /** Best-scored static assets of a kind ("heroes" | "logos") for a SteamGridDB game id. */
    private fun steamGridDbAssetUrls(kind: String, gameId: Int, key: String): List<String> = runCatching {
        val filters = when (kind) {
            "heroes" -> "?types=static&nsfw=false&humor=false&dimensions=1920x620,3840x1240,1600x650"
            // Any size: only portrait images are kept when they are saved
            "grids" -> "?types=static&nsfw=false&humor=false"
            "grids_clean" -> "?types=static&nsfw=false&humor=false&styles=no_logo"
            "icons" -> "?types=static&nsfw=false&humor=false&mimes=image/png"
            else -> "?types=static&nsfw=false&humor=false&mimes=image/png"
        }
        val path = if (kind == "grids_clean") "grids" else kind
        val body = httpGetString("$SGDB_API/$path/game/$gameId$filters", API_UA, bearer = key) ?: return emptyList()
        val data = JSONObject(body).optJSONArray("data") ?: return emptyList()
        (0 until data.length()).map { data.getJSONObject(it) }
            .sortedByDescending { it.optInt("score") }
            .mapNotNull { it.optString("url").takeIf { u -> u.startsWith("https://") } }
            .take(3)
    }.getOrDefault(emptyList())

    /** True when SteamGridDB accepts the key (used by the settings field). */
    suspend fun validateSteamGridDbKey(key: String): Boolean = withContext(Dispatchers.IO) {
        httpGetString("$SGDB_API/search/autocomplete/minecraft", API_UA, bearer = key.trim()) != null
    }

    internal fun httpGetString(
        urlStr: String,
        userAgent: String,
        bearer: String? = null,
        connectTimeoutMs: Int = 5500,
        readTimeoutMs: Int = 6500
    ): String? {
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
                connectTimeout = connectTimeoutMs
                readTimeout = readTimeoutMs
                instanceFollowRedirects = true
                setRequestProperty("User-Agent", userAgent)
                setRequestProperty("Accept-Language", "en-US,en;q=0.9")
                if (!bearer.isNullOrBlank()) setRequestProperty("Authorization", "Bearer $bearer")
            }
            if (conn.responseCode !in 200..299) return null
            conn.inputStream.bufferedReader().use { it.readText() }
        } catch (_: Throwable) {
            null
        } finally {
            conn?.disconnect()
        }
    }

    private fun downloadBitmap(urlStr: String, userAgent: String = DESKTOP_UA, maxDim: Int = 0): Bitmap? {
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
                connectTimeout = 6000
                readTimeout = 8000
                instanceFollowRedirects = true
                setRequestProperty("User-Agent", userAgent)
            }
            if (conn.responseCode !in 200..299) return null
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
            var sample = 1
            if (maxDim > 0) {
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
                while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= maxDim) sample *= 2
            }
            val opts = BitmapFactory.Options().apply {
                inPreferredConfig = Bitmap.Config.ARGB_8888
                inSampleSize = sample
            }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
        } catch (_: Throwable) {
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
