package com.prismhub.app.data

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.net.Uri
import java.io.File

data class ApkInspectionResult(
    val packageName: String,
    val label: String,
    val iconBitmap: Bitmap?,
    val isInstalledOnDevice: Boolean,
    val resolvedFilePath: String?
)

object ApkArchiveInspector {

    /**
     * Reads package metadata from an APK. A SAF / content URI is read in place through its file descriptor
     * (`/proc/self/fd/N`), so multi-GB ports are never copied to the cache just to read the manifest.
     */
    fun inspect(context: Context, pathOrUri: String): ApkInspectionResult? {
        val trimmed = pathOrUri.trim()
        if (trimmed.isEmpty()) return null
        val isUri = trimmed.startsWith("content://") || trimmed.startsWith("file://")

        return try {
            if (isUri) {
                context.contentResolver.openFileDescriptor(Uri.parse(trimmed), "r")?.use { pfd ->
                    inspectArchivePath(context, "/proc/self/fd/${pfd.fd}", fallbackLabel = null, resolvedFilePath = null)
                }
            } else {
                val file = File(trimmed)
                if (!file.isFile) return null
                inspectArchivePath(context, file.absolutePath, file.nameWithoutExtension, file.absolutePath)
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun inspectArchivePath(
        context: Context,
        archivePath: String,
        fallbackLabel: String?,
        resolvedFilePath: String?
    ): ApkInspectionResult? {
        val pm = context.packageManager
        val pkgInfo: PackageInfo = pm.getPackageArchiveInfo(archivePath, PackageManager.PackageInfoFlags.of(0L))
            ?: return null
        val appInfo = pkgInfo.applicationInfo ?: return null
        appInfo.sourceDir = archivePath
        appInfo.publicSourceDir = archivePath

        val label = runCatching { pm.getApplicationLabel(appInfo).toString() }
            .getOrNull()
            ?.takeIf { it.isNotBlank() }
            ?: fallbackLabel
            ?: pkgInfo.packageName

        val iconBmp = runCatching { pm.getApplicationIcon(appInfo) }.getOrNull()?.let { drawableToBitmap(it, 256) }

        val installed = runCatching {
            pm.getPackageInfo(pkgInfo.packageName, PackageManager.PackageInfoFlags.of(0L))
            true
        }.getOrDefault(false)

        return ApkInspectionResult(
            packageName = pkgInfo.packageName,
            label = label,
            iconBitmap = iconBmp,
            isInstalledOnDevice = installed,
            resolvedFilePath = resolvedFilePath
        )
    }

    /**
     * Renders [drawable] into a NEW bitmap whose longest side is [maxEdge], keeping the aspect ratio
     * (TV banners stay 16:9). The result is always owned by the caller, never the Drawable's own bitmap,
     * so callers may recycle it without corrupting PackageManager's icon cache.
     */
    fun drawableToBitmap(drawable: Drawable, maxEdge: Int = 256): Bitmap {
        val srcW = ((drawable as? BitmapDrawable)?.bitmap?.width ?: drawable.intrinsicWidth).takeIf { it > 0 } ?: maxEdge
        val srcH = ((drawable as? BitmapDrawable)?.bitmap?.height ?: drawable.intrinsicHeight).takeIf { it > 0 } ?: maxEdge
        val scale = maxEdge.toFloat() / maxOf(srcW, srcH)
        val outW = (srcW * scale).toInt().coerceAtLeast(1)
        val outH = (srcH * scale).toInt().coerceAtLeast(1)
        val bitmap = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val oldBounds = drawable.copyBounds()
        drawable.setBounds(0, 0, outW, outH)
        drawable.draw(canvas)
        drawable.bounds = oldBounds
        return bitmap
    }
}
