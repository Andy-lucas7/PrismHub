package com.prismhub.app.data

import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Shader
import android.os.Build
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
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
    val extractedPrimary: Int,
    val extractedSecondary: Int
)

object PrismArtworkCache {

    private data class CachedSlot(
        val signature: String,
        val bundle: EntryArtworkBundle,
        val byteCostKb: Int
    )

    private val memoryCache = object : LruCache<String, CachedSlot>(24 * 1024) {
        override fun sizeOf(key: String, value: CachedSlot): Int = value.byteCostKb.coerceAtLeast(1)
    }

    fun getIfValid(entry: HubEntry): EntryArtworkBundle? {
        val slot = memoryCache.get(entry.id) ?: return null
        return if (slot.signature == signatureFor(entry)) slot.bundle else null
    }

    fun clear() {
        memoryCache.evictAll()
    }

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

            var byteCostKb = 64

            // 1. Resolve icon bitmap (custom -> installed package -> null)
            val iconBmp = loadCustomBitmap(entry.customIconPath, maxEdge = 320)
                ?: loadPackageIconBitmap(context, entry.packageName)

            // 2. Extract rich palette from icon or console platform
            val (c1, c2) = when {
                iconBmp != null -> extractColors(iconBmp)
                entry.consolePlatform != null -> (entry.consolePlatform.accentPrimary.toInt() to entry.consolePlatform.accentSecondary.toInt())
                else -> (entry.primaryColorArgb to entry.secondaryColorArgb)
            }

            // 3. Resolve Hero Background: custom Steam background -> Android TV banner -> baked atmospheric hero
            val customBg = loadCustomBitmap(entry.customBackgroundPath, maxEdge = 1280)
            val tvBanner = if (customBg == null) loadPackageBannerBitmap(context, entry.packageName) else null
            val rawHero = customBg ?: tvBanner ?: bakeAtmosphericHero(entry, iconBmp, c1, c2)

            // 4. Resolve custom transparent logo (Steam-style)
            val rawLogo = loadCustomBitmap(entry.customLogoPath, maxEdge = 900)

            // 5. Bake low-res separable-blurred ambient bitmap (zero live GPU blur cost on swipe)
            val tinyAmbient = bakeTinyAmbientBitmap(rawHero, outW = 64, outH = 36)

            val hwHero = rawHero.toGpuBitmap()
            val hwLogo = rawLogo?.toGpuBitmap()
            val hwIcon = iconBmp?.toGpuBitmap()
            val hwAmbient = tinyAmbient.toGpuBitmap()

            byteCostKb = ((hwHero.allocationByteCount + (hwLogo?.allocationByteCount ?: 0) + (hwIcon?.allocationByteCount ?: 0) + hwAmbient.allocationByteCount) / 1024)
                .coerceAtLeast(64)

            val bundle = EntryArtworkBundle(
                signature = sig,
                heroBitmap = hwHero.asImageBitmap(),
                logoBitmap = hwLogo?.asImageBitmap(),
                iconBitmap = hwIcon?.asImageBitmap(),
                ambientBitmap = hwAmbient.asImageBitmap(),
                extractedPrimary = c1,
                extractedSecondary = c2
            )

            memoryCache.put(entry.id, CachedSlot(sig, bundle, byteCostKb))
            bundle
        }

    private fun loadCustomBitmap(path: String?, maxEdge: Int): Bitmap? {
        if (path.isNullOrBlank()) return null
        val file = File(path)
        if (!file.exists() || !file.isFile) return null
        return runCatching {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(file.absolutePath, bounds)
            val largest = maxOf(bounds.outWidth, bounds.outHeight)
            var sample = 1
            while (largest / sample > maxEdge * 2) sample *= 2
            val opts = BitmapFactory.Options().apply {
                inSampleSize = sample
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            BitmapFactory.decodeFile(file.absolutePath, opts)
        }.getOrNull()
    }

    private fun loadPackageIconBitmap(context: Context, packageName: String?): Bitmap? {
        if (packageName.isNullOrBlank()) return null
        val pm = context.packageManager
        return runCatching {
            val drawable = pm.getApplicationIcon(packageName)
            ApkArchiveInspector.drawableToBitmap(drawable, targetSize = 256)
        }.getOrNull()
    }

    private fun loadPackageBannerBitmap(context: Context, packageName: String?): Bitmap? {
        if (packageName.isNullOrBlank()) return null
        val pm = context.packageManager
        return runCatching {
            val appInfo = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getApplicationInfo(packageName, PackageManager.ApplicationInfoFlags.of(0L))
            } else {
                @Suppress("DEPRECATION")
                pm.getApplicationInfo(packageName, 0)
            }
            val bannerDrawable = pm.getApplicationBanner(appInfo) ?: return@runCatching null
            ApkArchiveInspector.drawableToBitmap(bannerDrawable, targetSize = 720)
        }.getOrNull()
    }

    /**
     * Generates a sleek Prism atmospheric backdrop for Official Store games and detected apps
     * when no custom Steam hero artwork has been added yet.
     */
    private fun bakeAtmosphericHero(
        entry: HubEntry,
        iconBmp: Bitmap?,
        c1: Int,
        c2: Int
    ): Bitmap {
        val w = 720
        val h = 420
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)

        // Deep carbon base
        val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(
                0f, 0f, w.toFloat(), h.toFloat(),
                intArrayOf(0xFF0A0A0D.toInt(), 0xFF13131A.toInt(), 0xFF070709.toInt()),
                floatArrayOf(0f, 0.55f, 1f),
                Shader.TileMode.CLAMP
            )
        }
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), bgPaint)

        // Subtle diffused color pools extracted from game icon or console palette
        val pool1 = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = RadialGradient(
                w * 0.72f, h * 0.28f, w * 0.65f,
                withAlpha(c1, 0x7A), 0x00000000,
                Shader.TileMode.CLAMP
            )
        }
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), pool1)

        val pool2 = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = RadialGradient(
                w * 0.22f, h * 0.80f, w * 0.58f,
                withAlpha(c2, 0x56), 0x00000000,
                Shader.TileMode.CLAMP
            )
        }
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), pool2)

        // If we have an icon and this is an automatic card, draw a soft blurred ambient silhouette on the right
        if (iconBmp != null && !iconBmp.isRecycled) {
            val softIcon = bakeTinyAmbientBitmap(iconBmp, outW = 64, outH = 64, radius = 6)
            val iconPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
                alpha = if (entry.sourceOrigin == SourceOrigin.OFFICIAL_STORE) 92 else 68
            }
            val dst = android.graphics.RectF(w * 0.42f, -h * 0.12f, w * 1.05f, h * 1.12f)
            canvas.drawBitmap(softIcon, null, dst, iconPaint)
            if (!softIcon.isRecycled) softIcon.recycle()
        }

        // Optical glass sheen & dark bottom readability vignette
        val sheenPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(
                0f, 0f, 0f, h.toFloat(),
                intArrayOf(0x14FFFFFF, 0x00000000, 0xB8000000.toInt(), 0xE6000000.toInt()),
                floatArrayOf(0f, 0.35f, 0.74f, 1f),
                Shader.TileMode.CLAMP
            )
        }
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), sheenPaint)

        // Subtle architectural hairline grid for console/emulator aesthetic
        if (entry.section == HubSection.EMULATORS || entry.section == HubSection.CONSOLES || entry.consolePlatform != null) {
            val gridPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = 0x10FFFFFF
                strokeWidth = 1f
            }
            var gx = 48f
            while (gx < w) {
                canvas.drawLine(gx, 0f, gx, h.toFloat(), gridPaint)
                gx += 48f
            }
            var gy = 48f
            while (gy < h) {
                canvas.drawLine(0f, gy, w.toFloat(), gy, gridPaint)
                gy += 48f
            }
        }

        return out
    }

    /**
     * Exact PrismLock two-pass separable box blur for zero-jank ambient backdrop crossfades.
     */
    fun bakeTinyAmbientBitmap(src: Bitmap, outW: Int = 64, outH: Int = 36, radius: Int = 10): Bitmap {
        val scaled = Bitmap.createScaledBitmap(src, outW, outH, true)
        val tiny = if (scaled.config == Bitmap.Config.ARGB_8888 && scaled.isMutable) {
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

    private fun Bitmap.toGpuBitmap(): Bitmap {
        if (config == Bitmap.Config.HARDWARE) return this
        val hw = copy(Bitmap.Config.HARDWARE, false) ?: return this
        recycle()
        return hw
    }
}
