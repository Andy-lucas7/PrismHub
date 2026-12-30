package com.prismhub.app.stream

import java.math.BigInteger
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The same values the PC's tests use: the two ends must agree byte by byte. */
class StreamProtocolTest {
    private fun h(s: String) = s.unhex()!!

    @Test
    fun spake2MatchesTheRfc() {
        val w = BigInteger("2ee57912099d31560b3a44b1184b9b4866e904c49d12ac5042c97dca461b1a5f", 16)
        val x = BigInteger("43dd0fd7215bdcb482879fca3220c6a968e66d70b1356cac18bb26c84a78d729", 16)
        val y = BigInteger("dcb60106f276b02606d8ef0a328c02e4b629f84f89786af5befb0bc75b6e66be", 16)
        val m = P256.decode(h("02886e2f97ace46e55ba9dd7242579f2993b64e16ef3dcab95afd497333d8fa12f"))!!
        val pa = P256.encode(P256.add(P256.mul(m, w), P256.mul(P256.G, x)))
        val c = Spake(w, y).finish(pa, "server", "client")!!
        assertEquals("0e0672dc86f8e45565d338b0540abe69", c.ke.hex())
        assertEquals("58ad4aa88e0b60d5061eb6b5dd93e80d9c4f00d127c65b3b35b1b5281fee38f0", c.theirs.hex())
        assertEquals("d3e2e547f1ae04f2dbdbf0fc4b79f8ecff2dff314b5d32fe9fcef2fb26dc459b", c.mine.hex())
    }

    @Test
    fun badPointsAreRefused() {
        assertNull(P256.decode(ByteArray(65).also { it[0] = 4 }))
        assertNull(P256.decode(ByteArray(10)))
        assertNull(P256.decode(P256.encode(P256.G).also { it[40] = (it[40] + 1).toByte() }))
    }

    @Test
    fun codeSecretAndKeysMatchThePc() {
        assertEquals(
            "5b1c76799a077b4c82ae12edecb59eda04c138e349d88d0bddae581352df3f68",
            P256.scalarBytes(codeSecret("K7M2QX", ByteArray(16) { 7 }, "pc", "cel")).hex()
        )
        val out = ByteArray(24)
        val aad = "aad".toByteArray()
        val k = Keys(ByteArray(16) { 9 })
        assertEquals(24, k.media.seal(5, aad, 3, "prismhub".toByteArray(), 0, 8, out, 0))
        assertEquals("0037cf994f67407a05ab2a578d65656ee00f96c4b01e0064", out.hex())
        val back = ByteArray(24)
        assertEquals(8, k.media.open(5, aad, 3, out, 0, 24, back, 0))
        assertEquals("prismhub", String(back, 0, 8))
        out[0] = 1
        assertEquals(-1, k.media.open(5, aad, 3, out, 0, 24, back, 0))
    }

    private fun parity(buf: ByteArray, k: Int, m: Int, len: Int) {
        for (r in 0 until m) for (j in 0 until k) for (i in 0 until len) {
            val at = (k + r) * len + i
            buf[at] = (buf[at].toInt() xor Fec.mul(buf.u8(j * len + i), Fec.coef(r, j))).toByte()
        }
    }

    @Test
    fun parityMatchesThePcAndRecovers() {
        val buf = ByteArray(7 * 8)
        for (i in 0 until 5) for (j in 0 until 8) buf[i * 8 + j] = (j * 31 + i * 17 + i * j % 251).toByte()
        parity(buf, 5, 2, 8)
        assertEquals("0455261654cd9add", buf.copyOfRange(40, 48).hex())
        assertEquals("ed5cf5774be287cb", buf.copyOfRange(48, 56).hex())
        val good = buf.copyOf(40)
        val data = IntArray(5) { it * 8 }
        val par = IntArray(2) { 40 + it * 8 }
        for (a in 0 until 7) for (b in a + 1 until 7) {
            val t = buf.copyOf()
            for (x in listOf(a, b)) t.fill(0, x * 8, x * 8 + 8)
            assertTrue(Fec.recover(t, data, par, BooleanArray(7) { it != a && it != b }, 8))
            assertArrayEquals(good, t.copyOf(40))
        }
        assertFalse(Fec.recover(buf.copyOf(), data, par, BooleanArray(7) { it > 2 }, 8))
    }

    /** What the PC sends for one frame. */
    private fun packets(k: Keys, id: Int, isKey: Boolean, plain: ByteArray, fec: Int, seq: Int): List<ByteArray> {
        val aad = ByteArray(9)
        aad.putInt(0, k.session)
        aad.putInt(4, id)
        aad[8] = if (isKey) 1 else 0
        val size = plain.size + TAG_BYTES
        val data = (size + Wire.SHARD - 1) / Wire.SHARD
        val blocks = (data + 99) / 100
        val per = (data + blocks - 1) / blocks
        val m = (per * fec + 99) / 100
        val buf = ByteArray((data + blocks * m) * Wire.SHARD)
        k.media.copy().seal(Wire.SPACE_VIDEO or id.toLong(), aad, 9, plain, 0, plain.size, buf, 0)
        for (b in 0 until blocks) for (r in 0 until m) {
            var j = 0
            while (b + j * blocks < data) {
                val c = Fec.coef(r, j)
                val from = (b + j * blocks) * Wire.SHARD
                val to = (data + r * blocks + b) * Wire.SHARD
                for (i in 0 until Wire.SHARD) buf[to + i] = (buf[to + i].toInt() xor Fec.mul(buf.u8(from + i), c)).toByte()
                j++
            }
        }
        return List(data + blocks * m) { i ->
            ByteArray(Wire.PACKET).also { p ->
                p[0] = 1
                p[1] = if (isKey) 1 else 0
                p.putInt(2, k.session)
                p.putShort(6, seq + i)
                p.putInt(8, id)
                p.putInt(16, size)
                p.putShort(20, i)
                p[23] = blocks.toByte()
                p[24] = m.toByte()
                buf.copyInto(p, Wire.HEAD, i * Wire.SHARD, (i + 1) * Wire.SHARD)
            }
        }
    }

    private class Box(k: Keys) {
        val got = ArrayList<Pair<Int, ByteArray>>()
        val asm = Assembler(k.session, k.media.copy()) { f, n, _, _, _, _ -> got.add(got.size to f.copyOf(n)); true }
        var now = 1_000_000_000L
        fun ask(): List<Pair<Int, Int>> = buildList { asm.missing(now) { f, s -> add(f to s) } }
    }

    @Test
    fun framesSurviveLossReorderAndResend() {
        val k = Keys(ByteArray(16) { 3 })
        val b = Box(k)
        val src = List(4) { n -> ByteArray(200_000 + n * 1000) { (it * 7 + n).toByte() } }
        // Before a full frame nothing is shown, and it is asked for.
        assertTrue(b.asm.wantsKey(b.now))
        packets(k, 1, false, src[0], 10, 0).forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(0, b.got.size)

        // A burst the parity covers, out of order.
        val f2 = packets(k, 2, true, src[0], 10, 200)
        f2.drop(8).reversed().forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(1, b.got.size)
        assertArrayEquals(src[0], b.got[0].second)

        // Too much loss in frame 3; frame 4 arrives whole and waits for it.
        val f3 = packets(k, 3, false, src[1], 0, 500)
        val f4 = packets(k, 4, false, src[2], 0, 700)
        f3.filterIndexed { i, _ -> i !in listOf(4, 90) }.forEach { b.asm.packet(it, it.size, b.now) }
        f4.forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(1, b.got.size)
        assertTrue(b.ask().isEmpty())
        b.now += 2_000_000
        assertEquals(setOf(3 to 4, 3 to 90), b.ask().toSet())
        b.asm.packet(f3[4], Wire.PACKET, b.now)
        b.asm.packet(f3[90], Wire.PACKET, b.now)
        assertEquals(3, b.got.size)
        assertArrayEquals(src[2], b.got[2].second)

        // Frame 5 never showed up: asked whole, then given up, then only a full frame resumes.
        val f6 = packets(k, 6, false, src[3], 0, 1100)
        f6.forEach { b.asm.packet(it, it.size, b.now) }
        b.now += 2_000_000
        assertEquals(listOf(5 to Wire.WHOLE), b.ask())
        b.now += 60_000_000
        b.ask()
        assertTrue(b.asm.waitKey)
        packets(k, 7, false, src[0], 0, 1300).forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(3, b.got.size)
        packets(k, 8, true, src[1], 0, 1500).forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(4, b.got.size)
    }

    /** The network was down while the PC went on for more than half a minute at 120 fps. */
    @Test
    fun aFullFrameFarAheadResumesThePicture() {
        val k = Keys(ByteArray(16) { 3 })
        val b = Box(k)
        packets(k, 1, true, ByteArray(5000) { 1 }, 0, 0).forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(1, b.got.size)
        b.asm.needKey()
        packets(k, 9000, false, ByteArray(5000) { 2 }, 0, 10).forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(1, b.got.size)
        packets(k, 9001, true, ByteArray(5000) { 3 }, 0, 20).forEach { b.asm.packet(it, it.size, b.now) }
        packets(k, 9002, false, ByteArray(5000) { 4 }, 0, 30).forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(3, b.got.size)
        assertFalse(b.asm.waitKey)
    }

    @Test
    fun tamperedOrForeignPacketsNeverReachTheScreen() {
        val k = Keys(ByteArray(16) { 3 })
        val b = Box(k)
        val f = packets(k, 1, true, ByteArray(5000) { 1 }, 0, 0)
        f[1][200] = 99
        f.forEach { b.asm.packet(it, it.size, b.now) }
        assertEquals(0, b.got.size)
        for (at in 0 until Wire.HEAD) for (v in intArrayOf(0, 1, 127, 255)) {
            val p = packets(k, 2, true, ByteArray(3000), 10, 0)[0]
            p[at] = v.toByte()
            Box(k).asm.packet(p, p.size, 5)
        }
    }

    @Test
    fun commandsStayUntilConfirmed() {
        val q = CommandQueue()
        val out = ByteArray(1300)
        fun all(): List<String> = buildList { q.write(1200, out) { n -> add(out.copyOf(n).hex()) } }
        q.key(17, true)
        q.mouseMove(-5f, 300f)
        q.pad(1, PadState().apply { buttons = 0x1234; lt = 9; rt = 255; axes[0] = -32768; axes[1] = 32767; axes[3] = -1 })
        val one = "00000001" + "07001101" + "03fffb012c" + "0101123409ff80007fff0000ffff"
        assertEquals(listOf(one), all())
        assertEquals(listOf(one), all())
        q.confirm(2)
        assertEquals(listOf("00000003" + "0101123409ff80007fff0000ffff"), all())
        q.text("Ação")
        q.confirm(3)
        assertEquals(listOf("00000004" + "0806" + "41c3a7c3a36f"), all())
        q.confirm(9)
        assertTrue(all().isEmpty())
        assertFalse(q.pending)
    }

    private fun CommandQueue.sent(): ByteArray {
        val out = ByteArray(1300)
        var all = ByteArray(0)
        write(1200, out) { all += out.copyOfRange(4, it) }
        return all
    }

    private fun ByteArray.hex() = joinToString("") { "%02x".format(it) }

    /** The PC's test `sobreposicao_do_celular` reads these same bytes. */
    @Test
    fun overlayButtonHoldsHomeWhileTheFingerLeaves() {
        val q = CommandQueue()
        q.padReady(0)
        q.confirm(1)
        // The tap: Home goes down, and the finger leaving sends the pad's own state, which has no Home.
        q.hold(0, PadState.GUIDE)
        q.pad(0, PadState())
        assertEquals("0100040000000000000000000000", q.sent().hex())
        // A stick moved meanwhile does not let go of it either.
        q.pad(0, PadState().apply { axes[0] = 256 })
        q.hold(0, 0)
        assertEquals(
            "0100040000000000000000000000" + "0100040000000100000000000000" + "0100000000000100000000000000",
            q.sent().hex()
        )
    }

    /** An older PC never confirms a command it does not know, and everything after it would wait forever. */
    @Test
    fun anOlderPcNeverGetsAnUnknownCommand() {
        val old = CommandQueue()
        old.padKind(0, true)
        old.padReady(0)
        old.mouseButton(1, true)
        assertEquals("0100000000000000000000000000" + "050101", old.sent().hex())

        val new = CommandQueue()
        new.padKind(0, true)
        new.padReady(0)
        // Known only when the stream's details arrive: the pad already there changes kind.
        new.padKinds = true
        new.padKind(0, true)
        assertEquals("0100000000000000000000000000" + "090001" + "0100000000000000000000000000", new.sent().hex())
    }

    @Test
    fun linkKeyMatchesThePc() {
        val k = linkKey(ByteArray(16) { 9 })
        assertEquals("7375b244ddd559618b7fa7b35f92306e8ba9d8142929daaba4ff3fc7266ad13e", k.hex())
        val na = ByteArray(16) { 1 }
        val nb = ByteArray(16) { 2 }
        assertEquals("f0609faefee29f5c26c808faed2c79577e8cc433bcaec7fa86b3d24feb6c4574", linkProof(k, "pc", na, nb, "pc", "cel").hex())
        assertEquals(1998063547, linkSession(k, na, nb).session)
    }

    @Test
    fun codesAreReadable() {
        repeat(500) {
            val c = newCode()
            assertEquals(6, c.length)
            assertTrue(c.any(Char::isDigit) && c.any(Char::isLetter) && c.none { it in "01OIL" })
        }
    }

    @Test
    fun choicesStopAtThePcMonitor() {
        val full = PcScreen(1920, 1080, 120)
        assertEquals(listOf(360, 480, 720, 900, 1080), StreamPrefs.heights(full))
        assertEquals(listOf(15, 30, 60, 90, 120), StreamPrefs.rates(full))
        assertEquals(listOf(15, 30, 60, 90, 120, 144), StreamPrefs.rates(PcScreen(2560, 1440, 144)))
        assertEquals(listOf(360, 480, 720, 768), StreamPrefs.heights(PcScreen(1366, 768, 60)))

        val wish = StreamPrefs(quality = StreamQuality.CUSTOM, height = 1440, fps = 144)
        assertEquals(1080 to 120, wish.forPc(full, 1080, 120).let { it.height to it.fps })
        assertEquals(1440 to 144, wish.forPc(PcScreen(3840, 2160, 165), 1080, 120).let { it.height to it.fps })
        assertEquals(wish, wish.forPc(null, 1080, 120))

        // The best preset follows the PC it is playing from.
        val max = StreamPrefs().with(StreamQuality.MAX, 1440, 144, full)
        assertEquals(1080 to 120, max.forPc(full, 1440, 144).let { it.height to it.fps })
        assertEquals(1440 to 144, max.forPc(PcScreen(2560, 1440, 144), 1440, 144).let { it.height to it.fps })
    }

    @Test
    fun inboxHandsOverEveryPacketInOrder() {
        val udp = java.net.DatagramSocket(0, java.net.InetAddress.getByName("127.0.0.1"))
        val inbox = Inbox(udp)
        val reader = Thread(inbox::read).apply { isDaemon = true; start() }
        java.net.DatagramSocket().use { out ->
            val b = ByteArray(Wire.PACKET)
            b[0] = Wire.VIDEO.toByte()
            b.putInt(16, 20 * Wire.SHARD)
            // The first and the last packets, the ones that wake the reader, are the lost ones.
            for (i in 1..18) {
                b.putShort(20, i)
                out.send(java.net.DatagramPacket(b, b.size, udp.localSocketAddress))
            }
        }
        for (i in 1..18) {
            var tries = 0
            while (!inbox.take(20_000_000L)) assertTrue(++tries < 100)
            assertEquals(i, inbox.buf.u16(20))
        }
        udp.close()
        reader.join(1000)
    }
}
