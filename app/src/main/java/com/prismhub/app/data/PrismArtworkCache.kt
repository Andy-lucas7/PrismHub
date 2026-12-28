package com.prismhub.app.data

import android.app.ActivityManager
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Shader
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import com.prismhub.app.model.HubEntry
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import kotlin.math.abs

data class EntryArtworkBundle(
    val signature: String,
    val heroBitmap: ImageBitmap?,
    val logoBitmap: ImageBitmap?,
    val iconBitmap: ImageBitmap?,
    val ambientBitmap: ImageBitmap,
    val hasRealHeroArt: Boolean,
    val extractedPrimary: Int,
    val extractedSecondary: Int
)

object PrismArtworkCache {

    /**
     * Bounded by decoded size, in step with the device's memory. Hardware bitmaps live in graphics
     * memory; the smallest budget still holds every card that fits on a screen plus headroom.
     */
    private val memory = ArtworkBudget<EntryArtworkBundle>(MIN_BUDGET_KB)

    private const val MIN_BUDGET_KB = 48 * 1024
    private const val MAX_BUDGET_KB = 256 * 1024

    /** Longest side of the wide art: what a card or the full-screen stage of this display can show. */
    @Volatile private var heroEdge = HERO_EDGE
    /** Tallest a logo is ever drawn (104 dp at 1.5x), in this display's pixels. */
    @Volatile private var logoHeight = LOGO_EDGE

    private const val HERO_EDGE = 1280
    private const val LOGO_EDGE = 900

    /** The same entry asked for by the preload and by its card is decoded once. */
    private val decoding = Array(16) { Mutex() }

    fun init(context: Context) {
        val am = context.getSystemService(ActivityManager::class.java)
        val total = ActivityManager.MemoryInfo().also { am.getMemoryInfo(it) }.totalMem
        memory.limitKb = if (am.isLowRamDevice) MIN_BUDGET_KB
        else (total / 1024 / 24).coerceIn(MIN_BUDGET_KB.toLong(), MAX_BUDGET_KB.toLong()).toInt()
        val dm = context.resources.displayMetrics
        heroEdge = maxOf(dm.widthPixels, dm.heightPixels).coerceIn(640, HERO_EDGE)
        logoHeight = (156 * dm.density).toInt().coerceIn(128, LOGO_EDGE)
    }

    /** Drops every decoded bundle (the hub closed). */
    fun clear() = memory.clear()

    /** Marks an entry's art as on screen (or not any more): it is never evicted while it is. */
    fun onScreen(id: String, visible: Boolean) = if (visible) memory.show(id) else memory.hide(id)

    /** Frees the art of everything that is not on screen. */
    fun trimToScreen() = memory.trimToScreen()

    fun hasRoom(): Boolean = memory.hasRoom()

    /** Entries whose art left memory since the last call: the UI must let go of it too. */
    fun drainEvicted(): List<String> = memory.drainEvicted()

    /** Stats the art files: not for the main thread. */
    private fun signatureFor(entry: HubEntry): String {
        val bgStamp = entry.customBackgroundPath?.let { File(it).lastModified() } ?: 0L
        val logoStamp = entry.customLogoPath?.let { File(it).lastModified() } ?: 0L
        val iconStamp = entry.customIconPath?.let { File(it).lastModified() } ?: 0L
        // A grid cover arriving later must rebuild the wide art of a game that had none
        val gridStamp = gridFiles[entry.id]?.let { if (it.exists()) it.lastModified() else 0L } ?: 0L
        return "${entry.id}|${entry.packageName}|${entry.customBackgroundPath}:$bgStamp|${entry.customLogoPath}:$logoStamp|${entry.customIconPath}:$iconStamp|${entry.consolePlatform}|${entry.primaryColorArgb}|${entry.secondaryColorArgb}|g$gridStamp"
    }

    suspend fun loadOrGenerate(context: Context, entry: HubEntry): EntryArtworkBundle =
        withContext(Dispatchers.IO) {
            decoding[(entry.id.hashCode() and Int.MAX_VALUE) % decoding.size].withLock { load(context, entry) }
        }

    private fun load(context: Context, entry: HubEntry): EntryArtworkBundle {
        gridFiles[entry.id] = OnlineArtworkFetcher.gridCoverFile(context, entry.id)
        val sig = signatureFor(entry)
        memory[entry.id]?.let { if (it.signature == sig) return it }

        // 1. Resolve icon bitmap (custom -> installed package -> null)
        val iconBmp = loadCustomBitmap(entry.customIconPath, maxEdge = 320)
            ?: loadPackageIconBitmap(context, entry.packageName)

        // 2. Extract rich palette from icon or console platform
        val (c1, c2) = when {
            iconBmp != null -> extractColors(iconBmp)
            entry.consolePlatform != null ->
                (entry.consolePlatform.accentPrimary.toInt() to entry.consolePlatform.accentSecondary.toInt())
            else -> (0xFF3A3A44.toInt() to 0xFF23232E.toInt())
        }

        // 3. Resolve Hero Background: custom/auto hero -> Android TV banner -> clean dark matte fallback
        // An automatic background that came out almost black gives way to the game's own
        // vertical cover when there is one (a dark auto match reads as an empty card)
        // (the cover is only decoded when it is needed)
        val grid = lazy(LazyThreadSafetyMode.NONE) {
            loadCustomBitmap(gridFiles[entry.id]?.takeIf { it.exists() }?.absolutePath, maxEdge = 900)
        }
        val customBg = loadCustomBitmap(entry.customBackgroundPath, maxEdge = heroEdge)?.let {
            if (entry.customBackgroundPath.orEmpty().contains("auto_") && looksEmpty(it) && grid.value != null) {
                it.recycle()
                null
            } else it
        }
        val tvBanner = if (customBg == null) loadPackageBannerBitmap(context, entry.packageName) else null
        // No wide art: compose one from the game's vertical cover, else from its icon,
        // so no style is ever left empty; the plain matte only when there is no image at all
        val composed = if (customBg == null && tvBanner == null) {
            // Out of memory here only means the plain matte, never a crash
            runCatching {
                grid.value?.let { composeWideFrom(it, featureScale = 1f) }
                    ?: iconBmp?.let { composeWideFrom(it, featureScale = 0.55f) }
            }.getOrNull()
        } else null
        val realHero = customBg ?: tvBanner ?: composed
        if (grid.isInitialized()) grid.value?.recycle()
        val rawHero = realHero ?: bakeCleanMatteHero(c1, c2)

        // 4. Resolve custom/auto transparent logo (Steam-style)
        val rawLogo = loadCustomBitmap(entry.customLogoPath, maxEdge = LOGO_EDGE, maxHeight = logoHeight)

        // 5. Bake low-res separable-blurred ambient bitmap (zero live GPU blur cost on swipe)
        val tinyAmbient = bakeTinyAmbientBitmap(rawHero, outW = 64, outH = 36)

        val hwHero = rawHero.toGpuBitmap()
        val hwLogo = rawLogo?.toGpuBitmap()
        val hwIcon = iconBmp?.toGpuBitmap()
        val hwAmbient = tinyAmbient.toGpuBitmap()

        val byteCostKb = ((hwHero.allocationByteCount + (hwLogo?.allocationByteCount ?: 0) + (hwIcon?.allocationByteCount ?: 0) + hwAmbient.allocationByteCount) / 1024)
            .coerceAtLeast(64)

        val bundle = EntryArtworkBundle(
            signature = sig,
            heroBitmap = hwHero.asImageBitmap(),
            logoBitmap = hwLogo?.asImageBitmap(),
            iconBitmap = hwIcon?.asImageBitmap(),
            ambientBitmap = hwAmbient.asImageBitmap(),
            hasRealHeroArt = realHero != null,
            extractedPrimary = c1,
            extractedSecondary = c2
        )

        memory.put(entry.id, bundle, byteCostKb)
        return bundle
    }

    /** Decodes straight to at most [maxEdge] on the longest side and [maxHeight] tall (aspect ratio kept), in software for post-processing. */
    private fun loadCustomBitmap(path: String?, maxEdge: Int, maxHeight: Int = maxEdge): Bitmap? {
        if (path.isNullOrBlank()) return null
        val file = File(path)
        if (!file.exists() || !file.isFile) return null
        return runCatching {
            ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val w = info.size.width
                val h = info.size.height
                val scale = minOf(maxEdge.toFloat() / maxOf(w, h), maxHeight.toFloat() / h)
                if (scale < 1f) {
                    decoder.setTargetSize((w * scale).toInt().coerceAtLeast(1), (h * scale).toInt().coerceAtLeast(1))
                }
            }
        }.getOrNull()
    }

    private fun loadPackageIconBitmap(context: Context, packageName: String?): Bitmap? {
        if (packageName.isNullOrBlank()) return null
        val pm = context.packageManager
        return runCatching {
            val drawable = pm.getApplicationIcon(packageName)
            ApkArchiveInspector.drawableToBitmap(drawable, maxEdge = 256)
        }.getOrNull()
    }

    private fun loadPackageBannerBitmap(context: Context, packageName: String?): Bitmap? {
        if (packageName.isNullOrBlank()) return null
        val pm = context.packageManager
        return runCatching {
            val appInfo = pm.getApplicationInfo(packageName, PackageManager.ApplicationInfoFlags.of(0L))
            val bannerDrawable = pm.getApplicationBanner(appInfo) ?: return@runCatching null
            ApkArchiveInspector.drawableToBitmap(bannerDrawable, maxEdge = 720)
        }.getOrNull()
    }

    private val gridFiles = java.util.concurrent.ConcurrentHashMap<String, File>()

    /** True for a nearly uniform dark picture: low brightness and almost no detail. */
    private fun looksEmpty(bmp: Bitmap): Boolean {
        val small = Bitmap.createScaledBitmap(bmp, 32, 18, true)
        var sum = 0.0
        var sq = 0.0
        val n = 32 * 18
        for (y in 0 until 18) for (x in 0 until 32) {
            val c = small.getPixel(x, y)
            val l = (0.299 * ((c shr 16) and 0xFF) + 0.587 * ((c shr 8) and 0xFF) + 0.114 * (c and 0xFF)) / 255.0
            sum += l
            sq += l * l
        }
        if (small !== bmp && !small.isRecycled) small.recycle()
        val mean = sum / n
        val sd = kotlin.math.sqrt((sq / n - mean * mean).coerceAtLeast(0.0))
        return mean < 0.16 || (mean < 0.22 && sd < 0.06)
    }

    /**
     * A 16:9 picture from a portrait cover or an icon: the image blurred to fill the frame,
     * with the image itself sharp on the right (where heroes usually keep the art).
     */
    private fun composeWideFrom(src: Bitmap, featureScale: Float): Bitmap {
        val w = 1280
        val h = 720
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        // Blurred fill: scale down hard, then back up with filtering
        // Fill from the top band of the picture (covers keep their title lower down), so the
        // blurred backdrop is the art's colours and not a smear of its logo
        val band = Bitmap.createBitmap(src, 0, 0, src.width, (src.height * 0.3f).toInt().coerceAtLeast(1))
        val tiny = Bitmap.createScaledBitmap(band, 24, 14, true)
        if (band !== src && !band.isRecycled) band.recycle()
        val fill = Bitmap.createScaledBitmap(tiny, w, (w.toFloat() * tiny.height / tiny.width).toInt().coerceAtLeast(h), true)
        canvas.drawBitmap(fill, 0f, (h - fill.height) / 2f, Paint(Paint.FILTER_BITMAP_FLAG))
        canvas.drawColor(0x40000000)
        // The image itself, fitted to the height
        val fh = h * featureScale
        val fw = fh * src.width / src.height
        val left = w * 0.74f - fw / 2f
        val top = (h - fh) / 2f
        val dst = android.graphics.RectF(left, top, left + fw, top + fh)
        canvas.drawBitmap(src, null, dst, Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
        if (!tiny.isRecycled) tiny.recycle()
        if (!fill.isRecycled) fill.recycle()
        out.setHasAlpha(false)
        return out
    }

    /**
     * Clean dark matte carbon fallback when no real hero art is cached yet (never stretched pixelated icons).
     */
    private fun bakeCleanMatteHero(c1: Int, c2: Int): Bitmap {
        val w = 480
        val h = 480
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)

        val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(
                0f, 0f, 0f, h.toFloat(),
                intArrayOf(0xFF15161B.toInt(), 0xFF0E0F13.toInt(), 0xFF0B0C0E.toInt()),
                floatArrayOf(0f, 0.55f, 1f),
                Shader.TileMode.CLAMP
            )
        }
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), bgPaint)

        val pool1 = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = RadialGradient(
                w * 0.5f, h * 0.34f, w * 0.65f,
                withAlpha(c1, 0x38), 0x00000000,
                Shader.TileMode.CLAMP
            )
        }
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), pool1)

        val pool2 = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = RadialGradient(
                w * 0.85f, h * 0.15f, w * 0.48f,
                withAlpha(c2, 0x24), 0x00000000,
                Shader.TileMode.CLAMP
            )
        }
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), pool2)

        return out
    }

    fun bakeTinyAmbientBitmap(src: Bitmap, outW: Int = 64, outH: Int = 36, radius: Int = 10): Bitmap {
        val scaled = Bitmap.createScaledBitmap(src, outW, outH, true)
        val tiny = if (scaled !== src && scaled.config == Bitmap.Config.ARGB_8888 && scaled.isMutable) {
            scaled
        } else {
            scaled.copy(Bitmap.Config.ARGB_8888, true).also {
                if (scaled !== src && !scaled.isRecycled) scaled.recycle()
            }
        }
        val pix = IntArray(outW * outH)
        val tmp = IntArray(outW * outH)
        tiny.getPixels(pix, 0, outW, 0, 0, outW, outH)
        val r = radius.coerceIn(2, 16)
        val div = r * 2 + 1
        repeat(2) {
            for (y in 0 until outH) {
                val rowOff = y * outW
                var rSum = 0; var gSum = 0; var bSum = 0
                for (dx in -r..r) {
                    val c = pix[rowOff + dx.coerceIn(0, outW - 1)]
                    rSum += (c ushr 16) and 0xFF
                    gSum += (c ushr 8) and 0xFF
                    bSum += c and 0xFF
                }
                for (x in 0 until outW) {
                    tmp[rowOff + x] = (0xFF shl 24) or ((rSum / div) shl 16) or ((gSum / div) shl 8) or (bSum / div)
                    val addC = pix[rowOff + (x + r + 1).coerceIn(0, outW - 1)]
                    val remC = pix[rowOff + (x - r).coerceIn(0, outW - 1)]
                    rSum += ((addC ushr 16) and 0xFF) - ((remC ushr 16) and 0xFF)
                    gSum += ((addC ushr 8) and 0xFF) - ((remC ushr 8) and 0xFF)
                    bSum += (addC and 0xFF) - (remC and 0xFF)
                }
            }
            for (x in 0 until outW) {
                var rSum = 0; var gSum = 0; var bSum = 0
                for (dy in -r..r) {
                    val c = tmp[dy.coerceIn(0, outH - 1) * outW + x]
                    rSum += (c ushr 16) and 0xFF
                    gSum += (c ushr 8) and 0xFF
                    bSum += c and 0xFF
                }
                for (y in 0 until outH) {
                    pix[y * outW + x] = (0xFF shl 24) or ((rSum / div) shl 16) or ((gSum / div) shl 8) or (bSum / div)
                    val addC = tmp[(y + r + 1).coerceIn(0, outH - 1) * outW + x]
                    val remC = tmp[(y - r).coerceIn(0, outH - 1) * outW + x]
                    rSum += ((addC ushr 16) and 0xFF) - ((remC ushr 16) and 0xFF)
                    gSum += ((addC ushr 8) and 0xFF) - ((remC ushr 8) and 0xFF)
                    bSum += (addC and 0xFF) - (remC and 0xFF)
                }
            }
        }
        tiny.setPixels(pix, 0, outW, 0, 0, outW, outH)
        tiny.setHasAlpha(false)
        val compact = tiny.copy(Bitmap.Config.RGB_565, false)
        if (compact != null) {
            tiny.recycle()
            return compact
        }
        return tiny
    }

    private fun extractColors(bmp: Bitmap): Pair<Int, Int> {
        val sample = Bitmap.createScaledBitmap(bmp, 24, 24, true)
        val pixels = IntArray(24 * 24)
        sample.getPixels(pixels, 0, 24, 0, 0, 24, 24)
        if (sample !== bmp && !sample.isRecycled) sample.recycle()

        var bestVibrant = 0xFF3A3A48.toInt()
        var bestScore = -1f
        var secondVibrant = 0xFF23232E.toInt()
        var secondScore = -1f

        for (c in pixels) {
            val a = (c ushr 24) and 0xFF
            if (a < 180) continue
            val r = (c ushr 16) and 0xFF
            val g = (c ushr 8) and 0xFF
            val b = c and 0xFF
            val maxC = maxOf(r, g, b)
            val minC = minOf(r, g, b)
            val sat = if (maxC == 0) 0f else (maxC - minC).toFloat() / maxC.toFloat()
            val lum = (0.299f * r + 0.587f * g + 0.114f * b) / 255f
            val score = sat * 2.2f + (1f - abs(lum - 0.52f))
            if (score > bestScore) {
                secondScore = bestScore
                secondVibrant = bestVibrant
                bestScore = score
                bestVibrant = c
            } else if (score > secondScore && abs(r - ((bestVibrant ushr 16) and 0xFF)) + abs(b - (bestVibrant and 0xFF)) > 45) {
                secondScore = score
                secondVibrant = c
            }
        }
        return bestVibrant to secondVibrant
    }

    private fun withAlpha(color: Int, alpha: Int): Int {
        return ((alpha and 0xFF) shl 24) or (color and 0x00FFFFFF)
    }

    /**
     * Uploads to a hardware bitmap. Every bitmap passed here is created by this class (decoded or drawn into a new
     * bitmap), never a bitmap owned by a Drawable/PackageManager cache, so recycling the software copy is safe.
     */
    private fun Bitmap.toGpuBitmap(): Bitmap {
        if (config == Bitmap.Config.HARDWARE) return this
        val hw = copy(Bitmap.Config.HARDWARE, false) ?: return this
        recycle()
        return hw
    }
}
