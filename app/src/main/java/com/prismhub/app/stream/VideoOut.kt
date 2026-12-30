package com.prismhub.app.stream

import android.media.MediaCodec
import android.media.MediaCodecInfo.CodecCapabilities
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Handler
import android.os.HandlerThread
import android.os.Process
import android.util.Log
import android.view.Choreographer
import android.view.Surface
import java.nio.ByteBuffer

internal const val HEVC = MediaFormat.MIMETYPE_VIDEO_HEVC
internal const val H264 = MediaFormat.MIMETYPE_VIDEO_AVC

/** What this phone decodes in hardware, best first. */
internal object Decoders {
    private val all by lazy {
        MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { !it.isEncoder && !it.isAlias }
    }

    private fun lowLatency(c: android.media.MediaCodecInfo, mime: String) =
        c.getCapabilitiesForType(mime).isFeatureSupported(CodecCapabilities.FEATURE_LowLatency)

    fun find(mime: String) = all
        .filter { c -> c.supportedTypes.any { it.equals(mime, true) } && !c.name.contains("secure", true) }
        .sortedWith(compareBy({ !it.isHardwareAccelerated }, { !lowLatency(it, mime) }))
        .firstOrNull()

    fun lowLatency(mime: String) = find(mime)?.let { lowLatency(it, mime) } ?: false

    fun names(choice: String): List<String> = buildList {
        if (choice != "h264" && find(HEVC)?.isHardwareAccelerated == true) add("hevc")
        add("h264")
    }

    /** Whether the decoder says it keeps up with this size and rate. */
    fun canPlay(mime: String, w: Int, h: Int, fps: Int): Boolean = runCatching {
        find(mime)?.getCapabilitiesForType(mime)?.videoCapabilities?.areSizeAndRateSupported(w, h, fps.toDouble()) ?: false
    }.getOrDefault(true)
}

/**
 * Decoder straight into the player's surface. [feed] runs on the receiving thread; the codec
 * answers on its own thread, and a finished frame goes to the screen without passing through
 * the UI thread.
 */
internal class VideoOut(
    private val surface: Surface,
    private val smooth: Boolean,
    private val saver: Boolean,
    /** Null: the decoder writes straight to the screen. */
    grade: ColorGrade?,
    /** No picture gets through any more: this object and the surface have to be replaced. */
    private val onStall: (color: Boolean) -> Unit,
    private val onSize: (w: Int, h: Int) -> Unit
) {
    var fps = 60
    var width = 1920
    var height = 1080

    private val thread = HandlerThread("stream-decoder", Process.THREAD_PRIORITY_URGENT_DISPLAY).apply { start() }
    private val handler = Handler(thread.looper)
    private val lock = Any()
    @Volatile private var codec: MediaCodec? = null
    /** Set by [close], under [lock]: the receiving thread may still hold this object for one more frame. */
    private var closed = false
    /** Decoders opened on this surface, for the PC's log. */
    @Volatile var opened = 0
        private set
    /** The colour pass is between the decoder and the screen. */
    val colorPass get() = colors != null
    private var head = ByteArray(0)
    private val free = ArrayDeque<Int>()

    private class Late(val data: ByteArray, val pts: Long)

    private val late = ArrayDeque<Late>()

    @Volatile private var broken = false
    /** Decoders opened, or refused, since the last picture one gave back. */
    @Volatile private var fruitless = 0
    /** Room for one compressed frame; grows when a larger one shows up. */
    private var inputSize = 2 shl 20
    /** Since when frames wait for the decoder without it giving any picture back; 0 while it does. */
    @Volatile private var stuckSince = 0L

    /** Counters for the performance panel, read once a second. */
    @Volatile var shown = 0
    @Volatile var decodeUs = 0L
    @Volatile var decoded = 0

    // For the PC's log: what really reached the screen, the longest wait between two pictures and the frames
    // thrown away because the decoder was behind.
    @Volatile var rendered = 0
    /** A frame has reached the screen. */
    @Volatile var hasPicture = false
        private set

    /** The next picture counts as the first one again. */
    fun forgetPicture() {
        hasPicture = false
    }
    @Volatile var renderGapMs = 0L
    @Volatile var dropped = 0
    private var renderedAt = 0L

    private val colors = grade?.let { ColorPass.open(surface, it, ::onRendered) }

    fun grade(next: ColorGrade) {
        colors?.set(next)
    }

    fun redraw() {
        colors?.redraw()
    }

    @Volatile var colorStalls = 0
        private set

    /** When the oldest frame handed to the colour pass, and not yet on screen, was handed to it; 0 if none. */
    @Volatile private var colorWaitingSince = 0L

    private fun watchColors() {
        if (colors == null) return
        val now = System.nanoTime()
        val since = colorWaitingSince
        if (since == 0L) colorWaitingSince = now
        else if (now - since > STUCK_NS) {
            colorWaitingSince = now
            colorStalls++
            Log.w(TAG, "colour pass stopped drawing")
            onStall(true)
        }
    }

    private fun onRendered(at: Long) {
        colorWaitingSince = 0L
        rendered++
        hasPicture = true
        if (renderedAt != 0L) renderGapMs = maxOf(renderGapMs, (at - renderedAt) / 1_000_000)
        renderedAt = at
    }

    /** Takes a whole frame. False = could not use it, a full frame is needed. */
    fun feed(frame: ByteArray, size: Int, isKey: Boolean, nowNs: Long): Boolean = synchronized(lock) {
        // Opening a decoder now would take the surface from whoever comes next, and freeze the picture.
        if (closed) return true
        if (isKey) {
            val h = parameterSets(frame, size)
            if (codec == null || broken || h != null && !h.contentEquals(head)) {
                release()
                head = h ?: return false
                codec = open(head) ?: return false
            }
        }
        val c = codec ?: return false
        if (broken) return false
        val pts = nowNs / 1000
        val i = if (late.isEmpty()) free.removeFirstOrNull() else null
        if (i != null) return put(c, i, frame, size, pts)
        // A decoder can stop answering without reporting an error: the next full frame opens a new one.
        if (stuckSince == 0L) stuckSince = nowNs
        else if (nowNs - stuckSince > STUCK_NS) {
            Log.w(TAG, "decoder stopped answering")
            broken = true
            return false
        }
        // The decoder is behind: more than three waiting frames would only grow the delay.
        if (late.size >= 3) {
            dropped += late.size + 1
            late.clear()
            return false
        }
        late.addLast(Late(frame.copyOf(size), pts))
        true
    }

    private fun put(c: MediaCodec, i: Int, frame: ByteArray, size: Int, pts: Long): Boolean = runCatching {
        val b: ByteBuffer = c.getInputBuffer(i) ?: return false
        if (b.capacity() < size) {
            // Asking for another full frame would bring one just as large: the next decoder has to fit it.
            inputSize = size + size / 2
            broken = true
            return false
        }
        b.clear()
        b.put(frame, 0, size)
        c.queueInputBuffer(i, 0, size, pts, 0)
    }.onFailure { broken = true }.isSuccess

    /** VPS, SPS and PPS at the start of a full frame. Null when the frame has none. */
    private fun parameterSets(b: ByteArray, size: Int): ByteArray? {
        var i = 0
        val end = minOf(size, 4096)
        while (i + 4 < end) {
            if (b[i].toInt() == 0 && b[i + 1].toInt() == 0 && b[i + 2].toInt() == 1) {
                val n = b.u8(i + 3)
                // First picture slice: H.264 types 1 and 5, HEVC types 0 to 31.
                val slice = if (isHevc(b)) n shr 1 and 63 < 32 else n and 31 == 5 || n and 31 == 1
                if (slice) return b.copyOf(if (i > 0 && b[i - 1].toInt() == 0) i - 1 else i).takeIf { it.size > 8 }
                i += 3
            } else i++
        }
        return null
    }

    /** H.264 full frames start with an SPS (0x67) or a delimiter (0x09); HEVC with a VPS (0x40) or 0x46. */
    private fun isHevc(b: ByteArray): Boolean {
        val at = if (b[2].toInt() == 1) 3 else 4
        val n = b.u8(at)
        return n == 0x40 || n == 0x46 || n == 0x42
    }

    private val callback = object : MediaCodec.Callback() {
        override fun onInputBufferAvailable(c: MediaCodec, index: Int) = synchronized(lock) {
            if (c !== codec) return
            val l = late.removeFirstOrNull()
            if (l == null) free.addLast(index) else put(c, index, l.data, l.data.size, l.pts)
            Unit
        }

        override fun onOutputBufferAvailable(c: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
            // Still in the queue from the decoder before this one: its buffers mean nothing to the new one.
            if (c !== codec) return
            stuckSince = 0L
            fruitless = 0
            decodeUs += System.nanoTime() / 1000 - info.presentationTimeUs
            decoded++
            if (smooth) {
                synchronized(paced) { paced.addLast(index) }
                pace()
            } else {
                show(c, index)
            }
        }

        override fun onError(c: MediaCodec, e: MediaCodec.CodecException) {
            Log.w(TAG, "decoder", e)
            if (c === codec) broken = true
        }

        override fun onOutputFormatChanged(c: MediaCodec, f: MediaFormat) {
            fun n(k: String) = if (f.containsKey(k)) f.getInteger(k) else -1
            val w = if (n("crop-right") >= 0) n("crop-right") - n("crop-left") + 1 else n(MediaFormat.KEY_WIDTH)
            val h = if (n("crop-bottom") >= 0) n("crop-bottom") - n("crop-top") + 1 else n(MediaFormat.KEY_HEIGHT)
            if (w > 0 && h > 0) onSize(w, h)
        }
    }

    /** Stamped with "now": when two frames fall on the same refresh the screen keeps only the newer one. */
    private fun show(c: MediaCodec, index: Int) {
        // Before handing it over: the pass may draw it before this thread runs again.
        watchColors()
        runCatching { c.releaseOutputBuffer(index, System.nanoTime()) }
            .onSuccess { shown++ }
            .onFailure { colorWaitingSince = 0L }
    }

    // "Mais suave": one frame per refresh, with at most one waiting.
    private val paced = ArrayDeque<Int>()
    private var ticking = false
    private var lastShown = 0L

    private fun pace() {
        if (ticking) return
        ticking = true
        Choreographer.getInstance().postFrameCallback(::tick)
    }

    private fun tick(at: Long) {
        ticking = false
        val c = codec ?: return
        val interval = 1_000_000_000L / fps
        synchronized(paced) {
            while (paced.size > 2) runCatching { c.releaseOutputBuffer(paced.removeFirst(), false) }
            if (paced.isNotEmpty() && (paced.size > 1 || at - lastShown > interval * 3 / 4)) {
                lastShown = at
                show(c, paced.removeFirst())
            }
            if (paced.isNotEmpty()) pace()
        }
    }

    private fun open(csd: ByteArray): MediaCodec? {
        val mime = if (isHevc(csd)) HEVC else H264
        val info = Decoders.find(mime) ?: return null
        // Something still holds the surface, or the system took the decoder: another try on it changes nothing.
        if (++fruitless > 3) {
            fruitless = 0
            Log.w(TAG, "no decoder gives a picture on this surface")
            onStall(false)
        }
        // From everything the vendors offer down to the plain decoder.
        for (level in 2 downTo 0) {
            val c = runCatching { MediaCodec.createByCodecName(info.name) }.getOrNull() ?: return null
            try {
                val f = MediaFormat.createVideoFormat(mime, width, height)
                f.setByteBuffer("csd-0", ByteBuffer.wrap(csd))
                f.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, maxOf(inputSize, width * height))
                f.setInteger(MediaFormat.KEY_FRAME_RATE, fps)
                if (level > 0) {
                    f.setInteger(MediaFormat.KEY_PRIORITY, 0)
                    if (Decoders.lowLatency(mime)) f.setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
                }
                if (level > 1) {
                    // The clocks go up only when a rate above the content's is asked for.
                    f.setInteger(MediaFormat.KEY_OPERATING_RATE, if (saver) fps * 2 else maxOf(240, fps * 2))
                    for (k in VENDOR_LOW_LATENCY) f.setInteger(k, 1)
                }
                free.clear()
                late.clear()
                synchronized(paced) { paced.clear() }
                c.setCallback(callback, handler)
                c.configure(f, colors?.input ?: surface, null, 0)
                // With the colour pass, a frame is on screen when the pass says so.
                if (colors == null) c.setOnFrameRenderedListener({ _, _, at -> onRendered(at) }, handler)
                c.setVideoScalingMode(MediaCodec.VIDEO_SCALING_MODE_SCALE_TO_FIT)
                codec = c
                opened++
                broken = false
                stuckSince = 0L
                // Frames of the decoder before this one may never reach the pass.
                colorWaitingSince = 0L
                c.start()
                Log.i(TAG, "decoder ${info.name} $mime ${width}x$height level $level")
                return c
            } catch (e: Exception) {
                Log.w(TAG, "decoder level $level", e)
                codec = null
                runCatching { c.release() }
            }
        }
        return null
    }

    private fun release() {
        codec?.let { c ->
            codec = null
            runCatching { c.stop() }
            runCatching { c.release() }
        }
        free.clear()
        late.clear()
        synchronized(paced) { paced.clear() }
    }

    fun close() {
        synchronized(lock) {
            closed = true
            release()
        }
        colors?.close()
        thread.quitSafely()
    }

    private companion object {
        const val TAG = "PrismStream"
        const val STUCK_NS = 1_000_000_000L
        val VENDOR_LOW_LATENCY = listOf(
            "vendor.qti-ext-dec-low-latency.enable",
            "vendor.qti-ext-dec-picture-order.enable",
            "vendor.hisi-ext-low-latency-video-dec.video-scene-for-low-latency-req",
            "vendor.rtc-ext-dec-low-latency.enable",
            "vendor.low-latency.enable",
            "vdec-lowlatency"
        )
    }
}
