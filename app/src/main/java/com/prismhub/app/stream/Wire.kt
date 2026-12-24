package com.prismhub.app.stream

import java.io.DataInputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** Packet formats of docs/streaming.md, sections 3 to 6. Integers are big-endian. */
internal object Wire {
    const val PORT = 47650
    const val MAGIC = "PRSM1"

    const val VIDEO = 1
    const val AUDIO = 2
    const val INPUT = 3
    const val FEEDBACK = 4
    const val CLOCK = 5

    /** Mark of a packet sent again. */
    const val RESENT = 4

    const val HEAD = 28
    const val SHARD = 1344
    const val PACKET = HEAD + SHARD
    const val BLOCK = 100
    const val MAX_PARITY = 50
    const val MAX_FRAME = 16 shl 20

    /** Asks for the whole frame: none of its packets arrived. */
    const val WHOLE = 0xffff

    const val SPACE_VIDEO = 1L shl 40
    const val SPACE_CLOCK = 2L shl 40
    const val SPACE_INPUT = 3L shl 40
    const val SPACE_FEEDBACK = 4L shl 40

    const val FRAME_PLAIN = 1
    const val FRAME_ART = 2
    const val FRAME_SEALED = 3
    private const val MAX_CONTROL = 1 shl 20

    fun writeFrame(o: OutputStream, kind: Int, body: ByteArray) {
        val b = ByteArray(5 + body.size)
        b.putInt(0, body.size)
        b[4] = kind.toByte()
        body.copyInto(b, 5)
        o.write(b)
        o.flush()
    }

    fun readFrame(i: InputStream): Pair<Int, ByteArray> {
        val d = DataInputStream(i)
        val n = d.readInt()
        val kind = d.readUnsignedByte()
        if (n !in 0..MAX_CONTROL) throw IOException("control frame of $n bytes")
        return kind to ByteArray(n).also(d::readFully)
    }

    fun json(b: ByteArray, off: Int = 0, len: Int = b.size - off): JsonObject? = runCatching {
        Json.parseToJsonElement(String(b, off, len, Charsets.UTF_8)).jsonObject
    }.getOrNull()
}

internal fun JsonObject.str(k: String): String = runCatching { get(k)?.jsonPrimitive?.content }.getOrNull().orEmpty()
internal fun JsonObject.int(k: String): Int = runCatching { get(k)?.jsonPrimitive?.intOrNull }.getOrNull() ?: 0
internal fun JsonObject.bool(k: String): Boolean = runCatching { get(k)?.jsonPrimitive?.booleanOrNull }.getOrNull() ?: false

internal fun ByteArray.u8(i: Int) = this[i].toInt() and 255
internal fun ByteArray.u16(i: Int) = u8(i) shl 8 or u8(i + 1)
internal fun ByteArray.int(i: Int) = u16(i) shl 16 or u16(i + 2)

internal fun ByteArray.putShort(i: Int, v: Int) {
    this[i] = (v shr 8).toByte()
    this[i + 1] = v.toByte()
}

internal fun ByteArray.putInt(i: Int, v: Int) {
    putShort(i, v ushr 16)
    putShort(i + 2, v)
}

/** Seals and opens the small UDP packets: `head (6) || counter (4) || ciphertext || tag`. */
internal class PacketSeal(private val key: Seal, private val session: Int) {
    private var counter = 0
    private val aad = ByteArray(10)

    /** Returns the packet size written to [out]. */
    fun seal(kind: Int, space: Long, body: ByteArray, len: Int, out: ByteArray): Int {
        val n = ++counter
        out[0] = kind.toByte()
        out[1] = 0
        out.putInt(2, session)
        out.putInt(6, n)
        System.arraycopy(out, 0, aad, 0, 10)
        return 10 + key.seal(space or (n.toLong() and 0xffffffffL), aad, 10, body, 0, len, out, 10)
    }

    /** Returns the plain size, or -1. */
    fun open(space: Long, p: ByteArray, len: Int, out: ByteArray): Int {
        if (len < 10 + TAG_BYTES || p.int(2) != session) return -1
        System.arraycopy(p, 0, aad, 0, 10)
        return key.open(space or (p.int(6).toLong() and 0xffffffffL), aad, 10, p, 10, len - 10, out, 0)
    }
}
