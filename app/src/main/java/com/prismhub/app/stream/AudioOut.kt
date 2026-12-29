package com.prismhub.app.stream

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Process
import android.os.SystemClock

/**
 * PC sound in blocks of 5 ms. A small queue absorbs the network's variation and grows only when
 * it runs dry; a missing block becomes a short fade instead of a click.
 */
internal class AudioOut {
    private val ring = arrayOfNulls<ByteArray>(64)
    private val ids = IntArray(64)
    private val lock = Object()
    private var newest = 0
    private var next = 0
    @Volatile private var over = false
    private val thread = Thread({ play() }, "stream-audio")

    fun start() = thread.start()

    fun stop() {
        over = true
        synchronized(lock) { lock.notifyAll() }
    }

    /** Block [id] (from 1 on, each one arrives twice) starting at [off] of [b]. */
    fun push(id: Int, b: ByteArray, off: Int) = synchronized(lock) {
        if (SystemClock.uptimeMillis() < hushUntil) return
        val i = id and 63
        if (id < next || ids[i] == id) return
        val d = ring[i] ?: ByteArray(BLOCK).also { ring[i] = it }
        System.arraycopy(b, off, d, 0, BLOCK)
        ids[i] = id
        if (id > newest) newest = id
        lock.notifyAll()
    }

    private fun play() {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val format = AudioFormat.Builder().setSampleRate(48000)
            .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).setEncoding(AudioFormat.ENCODING_PCM_16BIT).build()
        val track = runCatching {
            AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
                )
                .setAudioFormat(format)
                .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                .setBufferSizeInBytes(
                    AudioTrack.getMinBufferSize(48000, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT)
                )
                .build()
        }.getOrNull() ?: return
        // 10 ms in the track, or two of the mixer's own steps when they are longer.
        val floor = track.setBufferSizeInFrames(480).coerceAtLeast(480)
        val block = ByteArray(BLOCK)
        var target = 2
        var calm = 0
        var filling = true
        var quiet = true
        var underruns = 0
        track.play()
        while (!over) {
            var have = false
            synchronized(lock) {
                if (filling) {
                    if (newest - next + 1 < target || newest == 0) {
                        lock.wait(20)
                        if (newest - next + 1 < target || newest == 0) return@synchronized
                    }
                    if (newest - next + 1 > target) next = newest - target + 1
                    filling = false
                }
                // Behind by more than the variation needs: skip ahead, faded, instead of keeping the delay.
                if (newest - next + 1 > target + 3) {
                    next = newest - target + 1
                    quiet = true
                }
                if (ids[next and 63] != next) lock.wait(5)
                have = ids[next and 63] == next
                if (have) System.arraycopy(ring[next and 63]!!, 0, block, 0, BLOCK)
                if (have || newest > next) next++ else filling = true
            }
            if (filling && !have) {
                if (!quiet) {
                    // Ran dry: fade out and ask for a little more room.
                    fade(block, false)
                    track.write(block, 0, BLOCK)
                    quiet = true
                    target = minOf(target + 1, 5)
                    calm = 0
                }
                continue
            }
            if (have) {
                if (quiet) fade(block, true)
                quiet = false
            } else {
                if (quiet) block.fill(0) else fade(block, false)
                quiet = true
            }
            track.write(block, 0, BLOCK)
            if (++calm > 4000) {
                calm = 0
                target = maxOf(2, target - 1)
            }
            val u = track.underrunCount
            if (u != underruns) {
                underruns = u
                if (track.bufferSizeInFrames < floor * 3) track.setBufferSizeInFrames(track.bufferSizeInFrames + 240)
            }
        }
        runCatching { track.stop() }
        track.release()
    }

    /** In: from silence to the block. Out: the last block fading away. */
    private fun fade(b: ByteArray, up: Boolean) {
        val n = BLOCK / 4
        for (i in 0 until n) {
            val g = if (up) i else n - i
            for (c in 0..1) {
                val at = i * 4 + c * 2
                val v = (b[at].toInt() and 255 or (b[at + 1].toInt() shl 8)) * g / n
                b[at] = v.toByte()
                b[at + 1] = (v shr 8).toByte()
            }
        }
    }

    companion object {
        /** Until then (uptime) what comes from the PC is left unplayed. */
        @Volatile var hushUntil = 0L
        /** 240 stereo samples of 16 bits. */
        const val BLOCK = 960
    }
}
