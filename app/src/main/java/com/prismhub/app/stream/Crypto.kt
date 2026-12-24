package com.prismhub.app.stream

import java.math.BigInteger
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

internal const val TAG_BYTES = 16

/** Without 0, O, 1, I and L, which are easy to misread. */
internal const val CODE_ALPHABET = "23456789ABCDEFGHJKMNPQRSTUVWXYZ"
internal const val CODE_LENGTH = 6

private val random = SecureRandom()

internal fun randomBytes(n: Int) = ByteArray(n).also(random::nextBytes)

internal fun ByteArray.hex(): String = joinToString("") { "%02x".format(it.toInt() and 255) }

internal fun String.unhex(): ByteArray? {
    if (length % 2 != 0) return null
    return ByteArray(length / 2) { i ->
        val hi = Character.digit(this[i * 2], 16)
        val lo = Character.digit(this[i * 2 + 1], 16)
        if (hi < 0 || lo < 0) return null
        (hi shl 4 or lo).toByte()
    }
}

/** A code with at least one digit and one letter. */
internal fun newCode(): String {
    while (true) {
        val s = String(CharArray(CODE_LENGTH) { CODE_ALPHABET[random.nextInt(CODE_ALPHABET.length)] })
        if (s.any(Char::isDigit) && s.any(Char::isLetter)) return s
    }
}

internal fun sha256(b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(b)

internal fun hmac(key: ByteArray, vararg data: ByteArray): ByteArray = Mac.getInstance("HmacSHA256").run {
    init(SecretKeySpec(key, "HmacSHA256"))
    data.forEach(::update)
    doFinal()
}

internal fun hkdf(salt: ByteArray?, ikm: ByteArray, info: ByteArray, size: Int): ByteArray {
    val prk = hmac(salt?.takeIf { it.isNotEmpty() } ?: ByteArray(32), ikm)
    val out = ByteArray(size)
    var block = ByteArray(0)
    var at = 0
    var n = 1
    while (at < size) {
        block = hmac(prk, block, info, byteArrayOf(n++.toByte()))
        val take = minOf(block.size, size - at)
        block.copyInto(out, at, 0, take)
        at += take
    }
    return out
}

/**
 * P-256 points in Jacobian coordinates. Only the pairing uses it, once per code: a few
 * milliseconds, and the platform has no public API for the point sums SPAKE2 needs.
 */
internal object P256 {
    private val P = BigInteger("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff", 16)
    val N = BigInteger("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551", 16)
    private val B = BigInteger("5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b", 16)
    private val A = P - BigInteger.valueOf(3)

    class Point(val x: BigInteger, val y: BigInteger, val z: BigInteger) {
        val infinity get() = z.signum() == 0
    }

    private val ZERO = Point(BigInteger.ONE, BigInteger.ONE, BigInteger.ZERO)
    val G = Point(
        BigInteger("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296", 16),
        BigInteger("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5", 16),
        BigInteger.ONE
    )

    private fun BigInteger.r() = mod(P)

    private fun twice(p: Point): Point {
        if (p.infinity || p.y.signum() == 0) return ZERO
        val yy = (p.y * p.y).r()
        val s = (p.x * yy).shiftLeft(2).r()
        val zz = (p.z * p.z).r()
        val m = (BigInteger.valueOf(3) * (p.x - zz) * (p.x + zz)).r()
        val x = (m * m - s.shiftLeft(1)).r()
        val y = (m * (s - x) - (yy * yy).shiftLeft(3)).r()
        return Point(x, y, (p.y * p.z).shiftLeft(1).r())
    }

    fun add(p: Point, q: Point): Point {
        if (p.infinity) return q
        if (q.infinity) return p
        val z1 = (p.z * p.z).r()
        val z2 = (q.z * q.z).r()
        val u1 = (p.x * z2).r()
        val u2 = (q.x * z1).r()
        val s1 = (p.y * q.z * z2).r()
        val s2 = (q.y * p.z * z1).r()
        val h = (u2 - u1).r()
        val r = (s2 - s1).r()
        if (h.signum() == 0) return if (r.signum() == 0) twice(p) else ZERO
        val hh = (h * h).r()
        val hhh = (h * hh).r()
        val v = (u1 * hh).r()
        val x = (r * r - hhh - v.shiftLeft(1)).r()
        return Point(x, (r * (v - x) - s1 * hhh).r(), (h * p.z * q.z).r())
    }

    fun negate(p: Point) = Point(p.x, (P - p.y).r(), p.z)

    /** Montgomery ladder: one sum and one double per bit, whatever the scalar is. */
    fun mul(p: Point, k: BigInteger): Point {
        var a = ZERO
        var b = p
        for (i in 255 downTo 0) {
            if (k.testBit(i)) {
                a = add(a, b)
                b = twice(b)
            } else {
                b = add(a, b)
                a = twice(a)
            }
        }
        return a
    }

    private fun BigInteger.fixed(): ByteArray {
        val b = toByteArray()
        val out = ByteArray(32)
        val n = minOf(32, b.size)
        b.copyInto(out, 32 - n, b.size - n)
        return out
    }

    fun scalarBytes(k: BigInteger) = k.fixed()

    /** Uncompressed SEC1, 65 bytes. */
    fun encode(p: Point): ByteArray {
        val zi = p.z.modInverse(P)
        val zi2 = (zi * zi).r()
        return byteArrayOf(4) + (p.x * zi2).r().fixed() + (p.y * zi2 * zi).r().fixed()
    }

    /** Refuses anything that is not a point of the curve. */
    fun decode(b: ByteArray): Point? {
        fun int(from: Int) = BigInteger(1, b.copyOfRange(from, from + 32))
        fun square(x: BigInteger) = (x * x * x + A * x + B).r()
        return when {
            b.size == 65 && b[0].toInt() == 4 -> {
                val (x, y) = int(1) to int(33)
                if (x >= P || y >= P || (y * y).r() != square(x)) null else Point(x, y, BigInteger.ONE)
            }
            b.size == 33 && (b[0].toInt() == 2 || b[0].toInt() == 3) -> {
                val x = int(1)
                if (x >= P) return null
                val y = square(x).modPow((P + BigInteger.ONE).shiftRight(2), P)
                if ((y * y).r() != square(x)) return null
                Point(x, if (y.testBit(0) == (b[0].toInt() == 3)) y else P - y, BigInteger.ONE)
            }
            else -> null
        }
    }
}

private val SPAKE_M = P256.decode("02886e2f97ace46e55ba9dd7242579f2993b64e16ef3dcab95afd497333d8fa12f".unhex()!!)!!
private val SPAKE_N = P256.decode("03d8bbd6c639c62937b04d997f38c3770719c629d7014d49a24b4f98baa1292b49".unhex()!!)!!

/** The code's secret, tied to the salt and to both ends. */
internal fun codeSecret(code: String, salt: ByteArray, pc: String, phone: String): BigInteger =
    BigInteger(1, hkdf(salt, code.toByteArray(), "prismhub-stream-v1 w$pc$phone".toByteArray(), 48)).mod(P256.N)

/** The long-lived key both ends keep after the code (docs/streaming.md, section 4.1). */
internal fun linkKey(ke: ByteArray): ByteArray = hkdf(null, ke, "prismhub-stream-v1 link".toByteArray(), 32)

/** Proof that this end ("pc" or "phone") holds the key, tied to both draws. */
internal fun linkProof(key: ByteArray, who: String, na: ByteArray, nb: ByteArray, pc: String, phone: String): ByteArray =
    hmac(key, "prismhub-stream-v1 ".toByteArray(), who.toByteArray(), na, nb, pc.toByteArray(), phone.toByteArray())

/** Fresh session keys on every connection without a code. */
internal fun linkSession(key: ByteArray, na: ByteArray, nb: ByteArray): Keys =
    Keys(hkdf(na + nb, key, "prismhub-stream-v1 session".toByteArray(), 16))

/** The phone's end ("B") of SPAKE2 (RFC 9382). */
internal class Spake(private val w: BigInteger, private val y: BigInteger = BigInteger(1, randomBytes(48)).mod(P256.N)) {
    val share: ByteArray = P256.encode(P256.add(P256.mul(SPAKE_N, w), P256.mul(P256.G, y)))

    class Confirm(val mine: ByteArray, val theirs: ByteArray, val ke: ByteArray)

    fun finish(peer: ByteArray, idPc: String, idPhone: String): Confirm? {
        val pa = P256.decode(peer) ?: return null
        val k = P256.mul(P256.add(pa, P256.negate(P256.mul(SPAKE_M, w))), y)
        if (k.infinity) return null
        val tt = java.io.ByteArrayOutputStream()
        for (part in listOf(
            idPc.toByteArray(), idPhone.toByteArray(), P256.encode(pa), share, P256.encode(k), P256.scalarBytes(w)
        )) {
            for (i in 0 until 8) tt.write((part.size.toLong() ushr (8 * i)).toInt() and 255)
            tt.write(part)
        }
        val t = tt.toByteArray()
        val h = sha256(t)
        val kc = hkdf(null, h.copyOfRange(16, 32), "ConfirmationKeys".toByteArray(), 32)
        return Confirm(
            mine = hmac(kc.copyOfRange(16, 32), t),
            theirs = hmac(kc.copyOfRange(0, 16), t),
            ke = h.copyOfRange(0, 16)
        )
    }
}

/**
 * One direction of the session: its own key and salt, and a counter that never repeats.
 * Not thread-safe: each thread that uses a key asks for its own copy.
 */
internal class Seal(private val key: SecretKeySpec, private val salt: ByteArray) {
    private val aes = Cipher.getInstance("AES/GCM/NoPadding")
    private val nonce = ByteArray(12).also { salt.copyInto(it) }

    fun copy() = Seal(key, salt)

    private fun spec(n: Long): GCMParameterSpec {
        for (i in 0 until 8) nonce[4 + i] = (n ushr (56 - 8 * i)).toByte()
        return GCMParameterSpec(128, nonce)
    }

    /** Writes ciphertext and tag to [out]; returns how many bytes. */
    fun seal(n: Long, aad: ByteArray, aadLen: Int, data: ByteArray, off: Int, len: Int, out: ByteArray, outOff: Int): Int {
        aes.init(Cipher.ENCRYPT_MODE, key, spec(n))
        if (aadLen > 0) aes.updateAAD(aad, 0, aadLen)
        return aes.doFinal(data, off, len, out, outOff)
    }

    /** Opens [len] bytes (tag included) into [out]; returns the plain size, or -1 when it is not authentic. */
    fun open(n: Long, aad: ByteArray, aadLen: Int, data: ByteArray, off: Int, len: Int, out: ByteArray, outOff: Int): Int {
        if (len < TAG_BYTES) return -1
        return try {
            aes.init(Cipher.DECRYPT_MODE, key, spec(n))
            if (aadLen > 0) aes.updateAAD(aad, 0, aadLen)
            aes.doFinal(data, off, len, out, outOff)
        } catch (_: java.security.GeneralSecurityException) {
            -1
        }
    }
}

/** The four directions of a session. */
internal class Keys(ke: ByteArray) {
    private val okm = hkdf(null, ke, "prismhub-stream-v1 keys".toByteArray(), 84)
    private fun at(i: Int) = Seal(
        SecretKeySpec(okm, i * 16, 16, "AES"), okm.copyOfRange(64 + i * 4, 68 + i * 4)
    )

    /** PC → phone and phone → PC control messages. */
    val controlDown = at(0)
    val controlUp = at(1)
    val media = at(2)
    val input = at(3)

    /** Marks this session's UDP packets. */
    val session: Int = BigInteger(okm.copyOfRange(80, 84)).toInt()
}
