package com.prismhub.app.data

import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Shader
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import com.prismhub.app.model.HubEntry
import kotlinx.coroutines.Dispatchers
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

    private data class CachedSlot(
        val signature: String,
        val bundle: EntryArtworkBundle,
        val byteCostKb: Int
    )

    /**
     * Bounded by decoded size (KB). Hardware bitmaps live in graphics memory, so the budget is sized for
     * the cards that can be on screen at once (carousel strip / PS5 row / a few grid rows) plus headroom.
     */
    private val memoryCache = object : LruCache<String, CachedSlot>(CACHE_BUDGET_KB) {
        override fun sizeOf(key: String, value: CachedSlot): Int = value.byteCostKb.coerceAtLeast(1)
    }

    private const val CACHE_BUDGET_KB = 128 * 1024

    /** Current cached bundles by entry id (what the UI may draw without decoding). */
    fun snapshot(): Map<String, EntryArtworkBundle> =
        memoryCache.snapshot().mapValues { it.value.bundle }

    fun signatureFor(entry: HubEntry): String {
        val bgStamp = entry.customBackgroundPath?.let { File(it).lastModified() } ?: 0L
        val logoStamp = entry.customLogoPath?.let { File(it).lastModified() } ?: 0L
        val iconStamp = entry.customIconPath?.let { File(it).lastModified() } ?: 0L
        return "${entry.id}|${entry.packageName}|${entry.customBackgroundPath}:$bgStamp|${entry.customLogoPath}:$logoStamp|${entry.customIconPath}:$iconStamp|${entry.consolePlatform}|${entry.primaryColorArgb}|${entry.secondaryColorArgb}"
    }

    suspend fun loadOrGenerate(context: Context, entry: HubEntry): EntryArtworkBundle =
        withContext(Dispatchers.IO) {
            val sig = signatureFor(entry)
            memoryCache.get(entry.id)?.let { existing ->
                if (existing.signature == sig) return@withContext existing.bundle
            }

            // 1. Resolve icon bitmap (custom -> installed package -> null)
            val iconBmp = loadCustomBitmap(entry.customIconPath, maxEdge = 320)
                ?: loadPackageIconBitmap(context, entry.packageName)

            // 2. Extract rich palette from icon or console platform
            val (c1, c2) = when {
                iconBmp != null -> extractColors(iconBmp)
                entry.consolePlatform != null -> (entry.consolePlatform.accentPrimary.toInt() to entry.consolePlatform.accentSecondary.toInt())
                else -> (entry.primaryColorArgb to entry.secondaryColorArgb)
            }

            // 3. Resolve Hero Background: custom/auto hero -> Android TV banner -> clean dark matte fallback
            val customBg = loadCustomBitmap(entry.customBackgroundPath, maxEdge = 1280)
            val tvBanner = if (customBg == null) loadPackageBannerBitmap(context, entry.packageName) else null
            val realHero = customBg ?: tvBanner
            val rawHero = realHero ?: bakeCleanMatteHero(c1, c2)

            // 4. Resolve custom/auto transparent logo (Steam-style)
            val rawLogo = loadCustomBitmap(entry.customLogoPath, maxEdge = 900)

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

            memoryCache.put(entry.id, CachedSlot(sig, bundle, byteCostKb))
            bundle
        }

    /** Decodes straight to at most [maxEdge] on the longest side (aspect ratio kept), in software for post-processing. */
    private fun loadCustomBitmap(path: String?, maxEdge: Int): Bitmap? {
        if (path.isNullOrBlank()) return null
        val file = File(path)
        if (!file.exists() || !file.isFile) return null
        return runCatching {
            ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val w = info.size.width
                val h = info.size.height
                val largest = maxOf(w, h)
                if (largest > maxEdge) {
                    val scale = maxEdge.toFloat() / largest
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
