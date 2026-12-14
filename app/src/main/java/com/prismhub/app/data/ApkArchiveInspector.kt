package com.prismhub.app.data

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.net.Uri
import android.os.Build
import java.io.File
import java.io.FileOutputStream

data class ApkInspectionResult(
    val packageName: String,
    val label: String,
    val iconBitmap: Bitmap?,
    val isInstalledOnDevice: Boolean,
    val resolvedFilePath: String?
)

object ApkArchiveInspector {

    fun inspect(context: Context, pathOrUri: String): ApkInspectionResult? {
        val trimmed = pathOrUri.trim()
        if (trimmed.isEmpty()) return null

        val pm = context.packageManager
        val isContentUri = trimmed.startsWith("content://") || trimmed.startsWith("file://")
        var tempFile: File? = null

        return try {
            val archiveFile: File = if (isContentUri) {
                val uri = Uri.parse(trimmed)
                val cacheTarget = File(context.cacheDir, "inspect_${System.currentTimeMillis()}.apk")
                context.contentResolver.openInputStream(uri)?.use { input ->
                    FileOutputStream(cacheTarget).use { output ->
                        input.copyTo(output)
                    }
                } ?: return null
                tempFile = cacheTarget
                cacheTarget
            } else {
                File(trimmed)
            }

            if (!archiveFile.exists() || !archiveFile.isFile) return null

            val pkgInfo: PackageInfo = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getPackageArchiveInfo(archiveFile.absolutePath, PackageManager.PackageInfoFlags.of(0L))
            } else {
                @Suppress("DEPRECATION")
                pm.getPackageArchiveInfo(archiveFile.absolutePath, 0)
            } ?: return null

            val appInfo = pkgInfo.applicationInfo ?: return null
            appInfo.sourceDir = archiveFile.absolutePath
            appInfo.publicSourceDir = archiveFile.absolutePath

            val label = runCatching { pm.getApplicationLabel(appInfo).toString() }
                .getOrNull()
                ?.takeIf { it.isNotBlank() }
                ?: archiveFile.nameWithoutExtension

            val drawable = runCatching { pm.getApplicationIcon(appInfo) }.getOrNull()
            val iconBmp = drawable?.let { drawableToBitmap(it, 256) }

            val installed = runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    pm.getPackageInfo(pkgInfo.packageName, PackageManager.PackageInfoFlags.of(0L))
                } else {
                    @Suppress("DEPRECATION")
                    pm.getPackageInfo(pkgInfo.packageName, 0)
                }
                true
            }.getOrDefault(false)

            ApkInspectionResult(
                packageName = pkgInfo.packageName,
                label = label,
                iconBitmap = iconBmp,
                isInstalledOnDevice = installed,
                resolvedFilePath = if (isContentUri) null else archiveFile.absolutePath
            )
        } catch (_: Throwable) {
            null
        } finally {
            tempFile?.delete()
        }
    }

    fun drawableToBitmap(drawable: Drawable, targetSize: Int = 256): Bitmap {
        if (drawable is BitmapDrawable && drawable.bitmap != null) {
            val bmp = drawable.bitmap
            if (bmp.width == targetSize && bmp.height == targetSize) return bmp
            return Bitmap.createScaledBitmap(bmp, targetSize, targetSize, true)
        }
        val w = drawable.intrinsicWidth.takeIf { it > 0 } ?: targetSize
        val h = drawable.intrinsicHeight.takeIf { it > 0 } ?: targetSize
        val scale = targetSize.toFloat() / maxOf(w, h).coerceAtLeast(1)
        val outW = (w * scale).toInt().coerceIn(32, targetSize)
        val outH = (h * scale).toInt().coerceIn(32, targetSize)
        val bitmap = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        drawable.setBounds(0, 0, outW, outH)
        drawable.draw(canvas)
        return bitmap
    }
}
