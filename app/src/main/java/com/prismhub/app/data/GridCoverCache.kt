package com.prismhub.app.data

import android.content.Context
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import com.prismhub.app.model.HubEntry
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Vertical grid covers (the box front in "Estante"), loaded only when a box is turned to the
 * front: fetched once to disk, decoded downsampled to about the size they are shown at, and
 * kept in a small memory cache (a few covers, not the whole library).
 */
object GridCoverCache {
    private const val MAX_EDGE = 900

    private val memory = object : LruCache<String, GridCover>(6) {}

    fun clear() = memory.evictAll()

    suspend fun load(context: Context, entry: HubEntry): GridCover? {
        memory.get(entry.id)?.let { return it }
        val key = runCatching { HubRepository.steamGridDbKeyFlow(context).first() }.getOrNull()
        val path = OnlineArtworkFetcher.fetchGridCover(context, entry, key) ?: return null
        val bmp = withContext(Dispatchers.IO) { decodeDownsampled(File(path)) } ?: return null
        val cover = GridCover(bmp, OnlineArtworkFetcher.gridHasLogo(context, entry.id))
        memory.put(entry.id, cover)
        return cover
    }

    /** Decodes a cover that is already on disk; one still to download waits for its case to be opened. */
    suspend fun preload(context: Context, entry: HubEntry) {
        if (memory.get(entry.id) != null) return
        val saved = withContext(Dispatchers.IO) { OnlineArtworkFetcher.gridCoverFile(context, entry.id).length() > 0 }
        if (saved) load(context, entry)
    }

    private fun decodeDownsampled(file: File): ImageBitmap? = runCatching {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= MAX_EDGE) sample *= 2
        val opts = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = android.graphics.Bitmap.Config.HARDWARE
        }
        BitmapFactory.decodeFile(file.absolutePath, opts)?.asImageBitmap()
    }.getOrNull()
}

/** A grid cover and whether the game's logo is already printed on it. */
class GridCover(val bitmap: ImageBitmap, val hasLogo: Boolean)

/** The entry's grid cover once loaded (null until then, or when the game has none). */
@Composable
fun rememberGridCover(entry: HubEntry, enabled: Boolean): State<GridCover?> {
    val ctx = LocalContext.current
    return produceState<GridCover?>(initialValue = null, entry.id, enabled) {
        if (enabled) value = GridCoverCache.load(ctx.applicationContext, entry)
    }
}
