package com.prismhub.app.stream

/**
 * Puts the video packets back into frames, in order (docs/streaming.md, sections 6 and 8):
 * parity first, then a request for only what is missing, then a full frame. Runs on the
 * receiving thread alone. Times are in nanoseconds of the same clock.
 */
internal class Assembler(
    private val session: Int,
    private val key: Seal,
    private val sink: (frame: ByteArray, size: Int, isKey: Boolean, stampUs: Int, hostTenths: Int, bornNs: Long) -> Boolean
) {
    private class Slot {
        var id = 0
        var known = false
        var size = 0
        var stamp = 0
        var isKey = false
        var host = 0
        var data = 0
        var blocks = 0
        var parity = 0
        var got = BooleanArray(0)
        var blockGot = IntArray(0)
        var ready = 0
        var firstNs = 0L
        var lastNs = 0L
        var askedNs = 0L
        var buf = ByteArray(0)
        val complete get() = known && ready == blocks

        fun inBlock(b: Int) = (data - b + blocks - 1) / blocks
        val total get() = data + blocks * parity
    }

    private val slots = HashMap<Int, Slot>()
    private val spare = ArrayDeque<Slot>()
    private var plain = ByteArray(0)
    private val aad = ByteArray(9).also { it.putInt(0, session) }
    private var delivered = 0
    private var newest = 0
    private var lastKeyAsk = 0L

    /** Nothing is shown until a full frame: at the start and after a loss that could not be repaired. */
    var waitKey = true
        private set

    /** How long a frame may hold back the next ones. */
    var patienceNs = 33_000_000L
    var rttNs = 5_000_000L

    var frames = 0
        private set
    var lost = 0
        private set
    var repaired = 0
        private set

    private var seqLast = -1
    private var seqGot = 0
    private var seqSpan = 0

    /** Packets lost since the last call, in tenths of a percent. */
    fun takeLoss(): Int {
        val r = if (seqSpan <= 0) 0 else ((seqSpan - seqGot).coerceAtLeast(0) * 1000L / seqSpan).toInt()
        seqGot = 0
        seqSpan = 0
        return r
    }

    fun needKey() {
        waitKey = true
        lastKeyAsk = 0L
    }

    /** True when it is time to ask for a full frame (again). */
    fun wantsKey(now: Long): Boolean {
        if (!waitKey || now - lastKeyAsk < 100_000_000L) return false
        lastKeyAsk = now
        return true
    }

    private fun slot(id: Int, now: Long): Slot = slots.getOrPut(id) {
        (spare.removeLastOrNull() ?: Slot()).also {
            it.id = id
            it.known = false
            it.ready = 0
            it.firstNs = now
            it.lastNs = now
            it.askedNs = 0L
        }
    }

    private fun drop(s: Slot) {
        slots.remove(s.id)
        if (spare.size < 6) spare.addLast(s)
    }

    /** Takes one video packet of exactly [Wire.PACKET] bytes. */
    fun packet(p: ByteArray, len: Int, now: Long) {
        if (len != Wire.PACKET || p.int(2) != session) return
        val flags = p.u8(1)
        val seq = p.u16(6)
        if (seqLast < 0) seqLast = (seq - 1) and 0xffff
        val step = (seq - seqLast) and 0xffff
        if (step in 1..0x7fff) {
            seqSpan += step
            seqLast = seq
        }
        seqGot++

        val id = p.int(8)
        val isKey = flags and 1 != 0
        if (id <= delivered) return
        if (waitKey) {
            // However far ahead: the PC goes on counting while the network is down.
            if (!isKey) return
        } else if (id - delivered > 4096 && delivered != 0) return
        val size = p.int(16)
        val shard = p.u16(20)
        val blocks = p.u8(23)
        val parity = p.u8(24)
        if (size !in TAG_BYTES + 1..Wire.MAX_FRAME) return
        val data = (size + Wire.SHARD - 1) / Wire.SHARD
        if (blocks != (data + Wire.BLOCK - 1) / Wire.BLOCK || parity > Wire.MAX_PARITY || shard >= data + blocks * parity) return

        if (id > newest) {
            // A whole frame that never showed up still gets a place, to be asked for.
            if (!waitKey) for (i in maxOf(newest, delivered) + 1 until id) slot(i, now)
            newest = id
        }
        val s = slot(id, now)
        if (!s.known) {
            s.known = true
            s.size = size
            s.stamp = p.int(12)
            s.isKey = isKey
            s.host = 0
            s.data = data
            s.blocks = blocks
            s.parity = parity
            if (s.got.size < s.total) s.got = BooleanArray(s.total) else s.got.fill(false)
            if (s.blockGot.size < blocks) s.blockGot = IntArray(blocks) else s.blockGot.fill(0)
            if (s.buf.size < s.total * Wire.SHARD) s.buf = ByteArray(s.total * Wire.SHARD * 5 / 4)
        } else if (s.size != size || s.parity != parity || s.isKey != isKey) {
            return
        }
        s.lastNs = now
        if (s.got[shard] || s.complete) return
        System.arraycopy(p, Wire.HEAD, s.buf, shard * Wire.SHARD, Wire.SHARD)
        s.got[shard] = true
        s.host = maxOf(s.host, p.u16(26))
        val b = (if (shard < data) shard else shard - data) % blocks
        if (++s.blockGot[b] == s.inBlock(b)) s.ready++
        if (s.complete) flush(now)
    }

    private fun flush(now: Long) {
        // A full frame needs nothing before it.
        val jump = slots.values.filter { it.complete && it.isKey }.maxByOrNull { it.id }
        if (jump != null && (waitKey || jump.id > delivered + 1)) {
            if (!waitKey) lost += jump.id - delivered - 1
            waitKey = false
            delivered = jump.id - 1
            // Later frames raise this again; a stray packet must not leave it far ahead.
            newest = jump.id
            slots.values.filter { it.id < jump.id }.forEach(::drop)
        }
        while (!waitKey) {
            val s = slots[delivered + 1] ?: return
            if (!s.complete) return
            delivered = s.id
            drop(s)
            if (!finish(s)) {
                lost++
                needKey()
            }
        }
    }

    private fun finish(s: Slot): Boolean {
        var fixed = false
        for (b in 0 until s.blocks) {
            val k = s.inBlock(b)
            val data = IntArray(k) { (b + it * s.blocks) * Wire.SHARD }
            if ((0 until k).all { s.got[b + it * s.blocks] }) continue
            val parity = IntArray(s.parity) { (s.data + it * s.blocks + b) * Wire.SHARD }
            val has = BooleanArray(k + s.parity) { if (it < k) s.got[b + it * s.blocks] else s.got[s.data + (it - k) * s.blocks + b] }
            if (!Fec.recover(s.buf, data, parity, has, Wire.SHARD)) return false
            fixed = true
        }
        if (fixed) repaired++
        aad.putInt(4, s.id)
        aad[8] = if (s.isKey) 1 else 0
        if (plain.size < s.size) plain = ByteArray(s.size * 5 / 4)
        val n = key.open(Wire.SPACE_VIDEO or (s.id.toLong() and 0xffffffffL), aad, 9, s.buf, 0, s.size, plain, 0)
        if (n < 0) return false
        frames++
        return sink(plain, n, s.isKey, s.stamp, s.host, s.firstNs)
    }

    /** True while something is missing: the receiver then wakes up often enough to ask for it. */
    val waiting: Boolean get() = slots.isNotEmpty()

    /**
     * Gives up on what is late and lists what to ask again, as `(frame, shard)` pairs.
     * Called after each packet and on every timeout.
     */
    fun missing(now: Long, ask: (frame: Int, shard: Int) -> Unit) {
        if (waitKey) {
            // The full frame itself can lose packets too
            slots.values.filter { it.known && now - it.firstNs > 4 * patienceNs }.forEach(::drop)
        }
        if (slots.isEmpty()) return
        val head = slots[delivered + 1]
        if (!waitKey && head != null && !head.complete && newest > head.id && now - head.firstNs > patienceNs) {
            lost += newest - delivered
            delivered = newest
            slots.values.toList().forEach(::drop)
            needKey()
            return
        }
        var left = 200
        for (s in slots.values) {
            if (s.complete || left <= 0) continue
            val quiet = now - s.lastNs
            // The rest of the frame may still be on its way: reordering settles within 1 ms.
            if (quiet < if (newest > s.id) 1_000_000L else 2_500_000L) continue
            if (s.askedNs != 0L && now - s.askedNs < rttNs + 3_000_000L) continue
            s.askedNs = now
            if (!s.known) {
                ask(s.id, Wire.WHOLE)
                left--
                continue
            }
            for (b in 0 until s.blocks) {
                val k = s.inBlock(b)
                var need = k - s.blockGot[b]
                var j = 0
                while (need > 0 && j < k && left > 0) {
                    val i = b + j++ * s.blocks
                    if (!s.got[i]) {
                        ask(s.id, i)
                        need--
                        left--
                    }
                }
            }
        }
    }
}
