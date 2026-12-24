package com.prismhub.app.stream

import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.SocketAddress
import java.util.concurrent.locks.LockSupport

/**
 * Empties the socket on a thread that does nothing else. Rebuilding or decrypting a frame takes long enough
 * for a burst to overflow the system's buffer, which many phones cap at a few hundred packets.
 */
internal class Inbox(private val udp: DatagramSocket) {
    private val bufs = Array(SIZE) { ByteArray(1500) }
    private val sizes = IntArray(SIZE)
    private val times = LongArray(SIZE)
    private val senders = arrayOfNulls<SocketAddress>(SIZE)
    @Volatile private var head = 0
    @Volatile private var tail = 0
    @Volatile private var sleeper: Thread? = null

    /** The packet the last [take] returned. Valid until the next one. */
    var buf = bufs[0]
        private set
    var size = 0
        private set
    var time = 0L
        private set
    /** Known for the small control packets and for the first ones of all. */
    var sender: SocketAddress? = null
        private set

    fun read() {
        val pkt = DatagramPacket(bufs[0], 1500)
        while (!udp.isClosed) {
            val t = tail
            // Full: the thread that uses the packets is far behind, and new ones would be late anyway.
            val at = if (t - head < SIZE - 1) t and SIZE - 1 else -1
            pkt.data = if (at < 0) junk else bufs[at]
            try {
                udp.receive(pkt)
            } catch (_: IOException) {
                if (udp.isClosed) return
                // The PC's port closed for a moment, or the network changed.
                Thread.sleep(20)
                continue
            }
            if (at < 0) continue
            sizes[at] = pkt.length
            times[at] = System.nanoTime()
            senders[at] = if (t < 64 || pkt.data[0].toInt() == Wire.CLOCK) pkt.socketAddress else null
            tail = t + 1
            if (urgent(bufs[at], pkt.length) || t + 1 - head >= BATCH) sleeper?.let(LockSupport::unpark)
        }
    }

    /**
     * A frame is useless until its last data packet: waking up for each of the ones in the middle only costs
     * battery. The first one does wake the reader, which from then on looks again every millisecond.
     */
    private fun urgent(b: ByteArray, n: Int): Boolean {
        if (n != Wire.PACKET || b[0].toInt() != Wire.VIDEO || b[1].toInt() and Wire.RESENT != 0) return true
        val shard = b.u16(20)
        return shard == 0 || shard >= (b.int(16) + Wire.SHARD - 1) / Wire.SHARD - 1
    }

    private val junk = ByteArray(1500)
    private var taken = false

    /** Waits up to [waitNs] for a packet. One thread only. */
    fun take(waitNs: Long): Boolean {
        if (taken) head++
        taken = false
        if (head == tail) {
            val until = System.nanoTime() + waitNs
            sleeper = Thread.currentThread()
            while (head == tail) {
                val left = until - System.nanoTime()
                if (left <= 0) break
                LockSupport.parkNanos(this, left)
            }
            sleeper = null
            if (head == tail) return false
        }
        val at = head and SIZE - 1
        buf = bufs[at]
        size = sizes[at]
        time = times[at]
        sender = senders[at]
        taken = true
        return true
    }

    private companion object {
        const val SIZE = 4096
        const val BATCH = 32
    }
}
