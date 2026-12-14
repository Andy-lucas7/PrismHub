package com.prismhub.app.data

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream

object ArtworkStorage {

    private fun artworkDir(context: Context): File {
        return File(context.filesDir, "prism_artwork").apply { mkdirs() }
    }

    suspend fun saveBackgroundFromUri(context: Context, entryId: String, uri: Uri): String? =
        withContext(Dispatchers.IO) {
            saveBitmapInternal(
                context = context,
                uri = uri,
                outFile = File(artworkDir(context), "bg_${sanitizeId(entryId)}_${System.currentTimeMillis()}.webp"),
                maxEdge = 1920,
                format = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    Bitmap.CompressFormat.WEBP_LOSSY
                } else {
                    @Suppress("DEPRECATION")
                    Bitmap.CompressFormat.WEBP
                },
                quality = 88
            )
        }

    suspend fun saveLogoFromUri(context: Context, entryId: String, uri: Uri): String? =
        withContext(Dispatchers.IO) {
            saveBitmapInternal(
                context = context,
                uri = uri,
                outFile = File(artworkDir(context), "logo_${sanitizeId(entryId)}_${System.currentTimeMillis()}.png"),
                maxEdge = 1024,
                format = Bitmap.CompressFormat.PNG,
                quality = 100
            )
        }

    suspend fun saveIconFromUri(context: Context, entryId: String, uri: Uri): String? =
        withContext(Dispatchers.IO) {
            saveBitmapInternal(
                context = context,
                uri = uri,
                outFile = File(artworkDir(context), "icon_${sanitizeId(entryId)}_${System.currentTimeMillis()}.png"),
                maxEdge = 512,
                format = Bitmap.CompressFormat.PNG,
                quality = 100
            )
        }

    suspend fun saveExtractedIconBitmap(context: Context, entryId: String, bitmap: Bitmap): String? =
        withContext(Dispatchers.IO) {
            runCatching {
                val outFile = File(artworkDir(context), "icon_${sanitizeId(entryId)}_${System.currentTimeMillis()}.png")
                FileOutputStream(outFile).use { fos ->
                    bitmap.compress(Bitmap.CompressFormat.PNG, 100, fos)
                }
                outFile.absolutePath
            }.getOrNull()
        }

    fun deleteFileIfInternal(context: Context, path: String?) {
        if (path.isNullOrBlank()) return
        val dir = artworkDir(context).absolutePath
        if (path.startsWith(dir)) {
            runCatching { File(path).delete() }
        }
    }

    private fun saveBitmapInternal(
        context: Context,
        uri: Uri,
        outFile: File,
        maxEdge: Int,
        format: Bitmap.CompressFormat,
        quality: Int
    ): String? {
        return runCatching {
            val source = ImageDecoder.createSource(context.contentResolver, uri)
            val decoded = ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val w = info.size.width
                val h = info.size.height
                val largest = maxOf(w, h)
                if (largest > maxEdge && largest > 0) {
                    val scale = maxEdge.toFloat() / largest.toFloat()
                    decoder.setTargetSize(
                        (w * scale).toInt().coerceAtLeast(1),
                        (h * scale).toInt().coerceAtLeast(1)
                    )
                }
            }
            FileOutputStream(outFile).use { fos ->
                decoded.compress(format, quality, fos)
            }
            if (!decoded.isRecycled) decoded.recycle()
            outFile.absolutePath
        }.getOrElse {
            runCatching {
                context.contentResolver.openInputStream(uri)?.use { stream ->
                    val bmp = BitmapFactory.decodeStream(stream) ?: return@runCatching null
                    val largest = maxOf(bmp.width, bmp.height)
                    val finalBmp = if (largest > maxEdge && largest > 0) {
                        val scale = maxEdge.toFloat() / largest.toFloat()
                        Bitmap.createScaledBitmap(
                            bmp,
                            (bmp.width * scale).toInt().coerceAtLeast(1),
                            (bmp.height * scale).toInt().coerceAtLeast(1),
                            true
                        )
                    } else bmp
                    FileOutputStream(outFile).use { fos ->
                        finalBmp.compress(format, quality, fos)
                    }
                    if (finalBmp !== bmp && !finalBmp.isRecycled) finalBmp.recycle()
                    if (!bmp.isRecycled) bmp.recycle()
                    outFile.absolutePath
                }
            }.getOrNull()
        }
    }

    private fun sanitizeId(raw: String): String =
        raw.replace(Regex("[^A-Za-z0-9_-]"), "_").take(40)
}
