package com.prismhub.app.stream

import java.util.concurrent.locks.LockSupport

/** One gamepad, in the layout the PC gives to the game (XInput). */
internal class PadState {
    var buttons = 0
    var lt = 0
    var rt = 0
    val axes = IntArray(4)

    fun set(o: PadState) {
        buttons = o.buttons
        lt = o.lt
        rt = o.rt
        o.axes.copyInto(axes)
    }

    fun same(o: PadState) = buttons == o.buttons && lt == o.lt && rt == o.rt && axes.contentEquals(o.axes)
    fun clear() {
        buttons = 0
        lt = 0
        rt = 0
        axes.fill(0)
    }

    companion object {
        const val UP = 0x1
        const val DOWN = 0x2
        const val LEFT = 0x4
        const val RIGHT = 0x8
        const val START = 0x10
        const val BACK = 0x20
        const val L3 = 0x40
        const val R3 = 0x80
        const val LB = 0x100
        const val RB = 0x200
        const val GUIDE = 0x400
        const val A = 0x1000
        const val B = 0x2000
        const val X = 0x4000
        const val Y = 0x8000
    }
}

/**
 * The events the PC has not confirmed yet. Every packet carries all of them from the oldest on, so
 * a lost packet costs nothing. Written from the UI thread, read by the sender.
 */
internal class CommandQueue {
    /** Called after a new event, from the thread that added it. */
    var wake: () -> Unit = {}
    private val lock = Any()
    private val events = ArrayDeque<ByteArray>()
    private var first = 1
    private val pads = arrayOfNulls<PadState>(4)
    private val padDirty = BooleanArray(4)
    /** Slots the PC was told to plug as a DualShock 4. */
    private val playStation = BooleanArray(4)
    /** Buttons held by something other than the pad's own state. See [hold]. */
    private val held = IntArray(4)
    /** The PC said it knows [padKind]. One that does not stops at it for good, with everything after it. */
    @Volatile var padKinds = false
    private var moveX = 0f
    private var moveY = 0f

    /** Events that only repeat a position wait here while the network is stuck. */
    private val crowded get() = events.size >= 64

    private fun add(b: ByteArray) {
        if (events.size < 4000) events.addLast(b)
    }

    private inline fun change(f: () -> Unit) {
        synchronized(lock, f)
        wake()
    }

    fun pad(i: Int, s: PadState) {
        if (i !in 0..3) return
        synchronized(lock) {
            val old = pads[i]
            if (old != null && old.same(s)) return
            val pressed = old == null || old.buttons != s.buttons
            (old ?: PadState().also { pads[i] = it }).set(s)
            if (crowded && !pressed) padDirty[i] = true else add(padBytes(i, s))
        }
        wake()
    }

    /** Xbox or DualShock 4 on the PC. The state goes again, so the new pad is born as the old one was. */
    fun padKind(i: Int, ds4: Boolean) {
        if (i !in 0..3) return
        val want = ds4 && padKinds
        synchronized(lock) {
            if (playStation[i] == want) return
            playStation[i] = want
            add(byteArrayOf(9, i.toByte(), if (want) 1 else 0))
            pads[i]?.let { add(padBytes(i, it)) }
        }
        wake()
    }

    /** Holds [buttons] on a pad until the next call, whatever its own state does meanwhile. 0 lets go. */
    fun hold(i: Int, buttons: Int) {
        if (i !in 0..3) return
        synchronized(lock) {
            if (held[i] == buttons) return
            held[i] = buttons
            val s = pads[i] ?: PadState().also { pads[i] = it }
            add(padBytes(i, s))
        }
        wake()
    }

    /** Plugs the pad in on the PC before the first press: Windows takes a while and would miss it. */
    fun padReady(i: Int) {
        if (synchronized(lock) { pads.getOrNull(i) == null }) pad(i, PadState())
    }

    fun padGone(i: Int) = change {
        if (pads.getOrNull(i) != null) {
            pads[i] = null
            padDirty[i] = false
            add(byteArrayOf(2, i.toByte()))
        }
    }

    fun mouseMove(dx: Float, dy: Float) = change {
        moveX += dx
        moveY += dy
        if (!crowded) flushMove()
    }

    private fun flushMove() {
        // What is below one step stays for the next event, so slow movement is not lost.
        val x = moveX.toInt().coerceIn(-32000, 32000)
        val y = moveY.toInt().coerceIn(-32000, 32000)
        if (x == 0 && y == 0) return
        moveX -= x
        moveY -= y
        add(ByteArray(5).also { it[0] = 3; it.putShort(1, x); it.putShort(3, y) })
    }

    /** Position over the picture, from 0 to 1. */
    fun mouseAt(x: Float, y: Float) = change {
        add(ByteArray(5).also {
            it[0] = 4
            it.putShort(1, (x.coerceIn(0f, 1f) * 65535).toInt())
            it.putShort(3, (y.coerceIn(0f, 1f) * 65535).toInt())
        })
    }

    fun mouseButton(b: Int, down: Boolean) = change {
        flushMove()
        add(byteArrayOf(5, b.toByte(), if (down) 1 else 0))
    }

    fun wheel(v: Int, h: Int) = change {
        if (v != 0 || h != 0) add(ByteArray(5).also { it[0] = 6; it.putShort(1, v); it.putShort(3, h) })
    }

    fun key(evdev: Int, down: Boolean) = change {
        add(ByteArray(4).also { it[0] = 7; it.putShort(1, evdev); it[3] = if (down) 1 else 0 })
    }

    fun text(s: String) = change {
        var i = 0
        while (i < s.length) {
            // Whole characters only: a packet never splits a surrogate pair.
            var end = i
            var bytes = 0
            while (end < s.length) {
                val n = Character.charCount(s.codePointAt(end))
                val size = s.substring(end, end + n).toByteArray().size
                if (bytes + size > 200) break
                bytes += size
                end += n
            }
            val b = s.substring(i, end).toByteArray()
            add(byteArrayOf(8, b.size.toByte()) + b)
            i = end
        }
    }

    private fun padBytes(i: Int, s: PadState) = ByteArray(14).also {
        it[0] = 1
        it[1] = i.toByte()
        it.putShort(2, s.buttons or held[i])
        it[4] = s.lt.toByte()
        it[5] = s.rt.toByte()
        for (a in 0 until 4) it.putShort(6 + a * 2, s.axes[a])
    }

    /** The PC applied every event up to [id]. */
    fun confirm(id: Int) = synchronized(lock) {
        while (events.isNotEmpty() && first <= id) {
            events.removeFirst()
            first++
        }
        if (!crowded) {
            for (i in 0..3) if (padDirty[i]) {
                padDirty[i] = false
                pads[i]?.let { add(padBytes(i, it)) }
            }
            flushMove()
        }
    }

    val pending: Boolean get() = synchronized(lock) { events.isNotEmpty() }
    private val next get() = first + events.size

    /** Id after the last event: tells the sender whether there is something new. */
    fun tail(): Int = synchronized(lock) { next }

    /** Fills [out] with the packets to send, each one with as many events as fit in [max] bytes. */
    fun write(max: Int, out: ByteArray, send: (Int) -> Unit) = synchronized(lock) {
        var i = 0
        while (i < events.size) {
            out.putInt(0, first + i)
            var n = 4
            while (i < events.size && n + events[i].size <= max) {
                events[i].copyInto(out, n)
                n += events[i++].size
            }
            send(n)
        }
    }
}

/** Sends the commands: a new one at once, the unconfirmed ones again every 4 ms. */
internal class CommandSender(private val queue: CommandQueue, seal: Seal, session: Int, private val send: (ByteArray, Int) -> Unit) {
    private val packets = PacketSeal(seal.copy(), session)
    private val body = ByteArray(1300)
    private val out = ByteArray(1400)
    @Volatile private var over = false
    private val thread = Thread({ run() }, "stream-commands")

    fun start() {
        thread.start()
        queue.wake = { LockSupport.unpark(thread) }
    }

    fun stop() {
        over = true
        queue.wake = {}
        LockSupport.unpark(thread)
    }

    private fun run() {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_URGENT_DISPLAY)
        var sent = 0
        var at = 0L
        while (!over) {
            if (!queue.pending) {
                LockSupport.park()
                continue
            }
            val tail = queue.tail()
            val wait = 4_000_000L - (System.nanoTime() - at)
            if (tail == sent && wait > 0) {
                LockSupport.parkNanos(wait)
                continue
            }
            sent = tail
            at = System.nanoTime()
            queue.write(1200, body) { n -> send(out, packets.seal(Wire.INPUT, Wire.SPACE_INPUT, body, n, out)) }
        }
    }
}
