package com.prismhub.app.stream

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.PorterDuff
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.SurfaceView
import android.widget.ImageView
import kotlin.coroutines.resume
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * The game, live and strongly blurred, over the picture while the menu is open. The video is on a surface
 * of its own that nothing in the window can blur, so small copies of it are blurred here: it works on
 * every phone and costs nothing with the menu closed.
 */
@SuppressLint("ViewConstructor")
internal class VideoBlur(context: Context, private val video: SurfaceView) : ImageView(context) {
    private val handler = Handler(Looper.getMainLooper())

    init {
        scaleType = ScaleType.FIT_XY
        // A light darkening, so the menu stands out.
        setColorFilter(Color.argb(0x52, 0, 0, 0), PorterDuff.Mode.SRC_ATOP)
        alpha = 0f
        visibility = GONE
    }

    /** Runs until cancelled. */
    suspend fun run() {
        // Two, in turn: the one on screen is never the one being written.
        val frames = Array(2) { Bitmap.createBitmap(WIDTH, HEIGHT, Bitmap.Config.ARGB_8888) }
        val pixels = IntArray(WIDTH * HEIGHT)
        val line = IntArray(maxOf(WIDTH, HEIGHT))
        var turn = 0
        var shown = false
        visibility = VISIBLE
        while (true) {
            val b = frames[turn]
            if (copy(b)) {
                b.getPixels(pixels, 0, WIDTH, 0, 0, WIDTH, HEIGHT)
                repeat(2) { blur(pixels, line) }
                b.setPixels(pixels, 0, WIDTH, 0, 0, WIDTH, HEIGHT)
                setImageBitmap(b)
                invalidate()
                turn = 1 - turn
                if (!shown) {
                    shown = true
                    // A menu closed just before this one may have hidden it meanwhile.
                    visibility = VISIBLE
                    animate().alpha(1f).setDuration(180).start()
                }
            }
            delay(33)
        }
    }

    fun hide() {
        animate().alpha(0f).setDuration(150).withEndAction {
            visibility = GONE
            setImageDrawable(null)
        }.start()
    }

    private suspend fun copy(into: Bitmap): Boolean = suspendCancellableCoroutine { c ->
        if (!video.holder.surface.isValid) {
            c.resume(false)
        } else {
            runCatching { PixelCopy.request(video, into, { c.resume(it == PixelCopy.SUCCESS) }, handler) }
                .onFailure { c.resume(false) }
        }
    }

    /** A moving average along the rows and then the columns. */
    private fun blur(p: IntArray, line: IntArray) {
        fun pass(start: Int, step: Int, n: Int) {
            for (i in 0 until n) line[i] = p[start + i * step]
            var r = 0
            var g = 0
            var b = 0
            for (i in -RADIUS..RADIUS) {
                val v = line[i.coerceIn(0, n - 1)]
                r += v shr 16 and 255
                g += v shr 8 and 255
                b += v and 255
            }
            val size = RADIUS * 2 + 1
            for (i in 0 until n) {
                p[start + i * step] = (255 shl 24) or (r / size shl 16) or (g / size shl 8) or (b / size)
                val add = line[(i + RADIUS + 1).coerceAtMost(n - 1)]
                val drop = line[(i - RADIUS).coerceAtLeast(0)]
                r += (add shr 16 and 255) - (drop shr 16 and 255)
                g += (add shr 8 and 255) - (drop shr 8 and 255)
                b += (add and 255) - (drop and 255)
            }
        }
        for (y in 0 until HEIGHT) pass(y * WIDTH, 1, WIDTH)
        for (x in 0 until WIDTH) pass(x, WIDTH, HEIGHT)
    }

    private companion object {
        const val WIDTH = 160
        const val HEIGHT = 90
        const val RADIUS = 4
    }
}
