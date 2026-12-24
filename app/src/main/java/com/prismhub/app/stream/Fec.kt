package com.prismhub.app.stream

/**
 * Reed-Solomon over GF(256) with a Cauchy matrix: parity `i` of shard `j` weighs
 * `1 / ((255 - i) xor j)`, so any loss up to the number of parities comes back.
 */
internal object Fec {
    private val exp = ByteArray(512)
    private val log = IntArray(256)

    init {
        var x = 1
        for (i in 0 until 255) {
            exp[i] = x.toByte()
            exp[i + 255] = x.toByte()
            log[x] = i
            x = x shl 1
            if (x and 0x100 != 0) x = x xor 0x11d
        }
    }

    fun mul(a: Int, b: Int): Int = if (a == 0 || b == 0) 0 else exp[log[a] + log[b]].toInt() and 255

    private fun inv(a: Int): Int = exp[255 - log[a]].toInt() and 255

    fun coef(parity: Int, data: Int): Int = inv((255 - parity) xor data)

    private val row = ByteArray(256)

    /** `dst ^= src * c`, [len] bytes. */
    private fun mulAdd(dst: ByteArray, dOff: Int, src: ByteArray, sOff: Int, len: Int, c: Int) {
        if (c == 0) return
        val t = row
        for (i in 0 until 256) t[i] = mul(i, c).toByte()
        for (i in 0 until len) {
            dst[dOff + i] = (dst[dOff + i].toInt() xor t[src[sOff + i].toInt() and 255].toInt()).toByte()
        }
    }

    /**
     * Rebuilds the missing data shards of one block in place. [data] and [parity] are the offsets in
     * [buf] of the block's shards, [has] tells which arrived (data first, then parity).
     */
    @Synchronized
    fun recover(buf: ByteArray, data: IntArray, parity: IntArray, has: BooleanArray, len: Int): Boolean {
        val k = data.size
        val missing = (0 until k).filter { !has[it] }.toIntArray()
        val n = missing.size
        if (n == 0) return true
        val rows = parity.indices.filter { has[k + it] }.take(n).toIntArray()
        if (rows.size < n) return false
        // Takes the shards that did arrive out of the parity: what is left is only the missing ones.
        for (r in rows) for (j in 0 until k) if (has[j]) mulAdd(buf, parity[r], buf, data[j], len, coef(r, j))
        val m = Array(n) { i -> IntArray(n) { coef(rows[i], missing[it]) } }
        for (c in 0 until n) {
            var p = c
            while (p < n && m[p][c] == 0) p++
            if (p == n) return false
            if (p != c) {
                m[p] = m[c].also { m[c] = m[p] }
                rows[p] = rows[c].also { rows[c] = rows[p] }
            }
            val f = inv(m[c][c])
            if (f != 1) {
                for (i in 0 until n) m[c][i] = mul(m[c][i], f)
                val at = parity[rows[c]]
                for (i in 0 until len) buf[at + i] = mul(buf[at + i].toInt() and 255, f).toByte()
            }
            for (r in 0 until n) if (r != c && m[r][c] != 0) {
                val g = m[r][c]
                for (i in 0 until n) m[r][i] = m[r][i] xor mul(m[c][i], g)
                mulAdd(buf, parity[rows[r]], buf, parity[rows[c]], len, g)
            }
        }
        for (i in 0 until n) System.arraycopy(buf, parity[rows[i]], buf, data[missing[i]], len)
        return true
    }
}
