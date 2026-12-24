package com.prismhub.app.stream

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.wifi.WifiManager
import android.util.Log
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Semaphore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** A PC on this network with a game to show. */
data class PcGame(
    val pc: String,
    val name: String,
    val title: String,
    /** False while the PC only waits for the code, with the game still closed. */
    val playing: Boolean,
    val art: Bitmap?,
    internal val artHash: String,
    internal val since: Long,
    internal val seen: Long
)

/** The `monitor` of an announcement or of the stream, when it makes sense. */
internal fun JsonObject.pcScreen(): PcScreen? = (this["monitor"] as? JsonObject)
    ?.let { PcScreen(it.int("w"), it.int("h"), it.int("hz").coerceAtMost(240)) }
    ?.takeIf { it.w in 200..16384 && it.h in 200..16384 && it.hz >= 10 }

/** The code on the screen. */
data class PairCode(val text: String, val bornMs: Long, internal val salt: ByteArray, internal val tries: Int = 0) {
    override fun equals(other: Any?) = other is PairCode && other.text == text && other.tries == tries
    override fun hashCode() = text.hashCode()

    companion object {
        const val LIFE_MS = 120_000L
    }
}

/**
 * The phone's side of discovery and pairing (docs/streaming.md, sections 3 and 4). It listens only
 * while a PrismHub screen is open, and pairs only while a code is showing.
 */
object StreamHub {
    private const val TAG = "PrismStream"
    private const val GONE_MS = 4000L
    private const val MAX_TRIES = 8

    private val games = MutableStateFlow<List<PcGame>>(emptyList())
    private val current = MutableStateFlow<PairCode?>(null)
    private val live = MutableStateFlow<StreamSession?>(null)

    /** Most recent first. */
    val pcs: StateFlow<List<PcGame>> = games.asStateFlow()
    val code: StateFlow<PairCode?> = current.asStateFlow()
    val session: StateFlow<StreamSession?> = live.asStateFlow()

    private val art = ConcurrentHashMap<String, Bitmap>()
    private var users = 0
    private var radar: Radar? = null

    /** Each screen that needs the network calls [enter] when it shows and [leave] when it hides. */
    @Synchronized
    fun enter(context: Context) {
        users++
        if (radar == null) radar = Radar(context.applicationContext).also { it.start() }
    }

    @Synchronized
    fun leave() {
        users--
        closeIfIdle()
    }

    @Synchronized
    private fun closeIfIdle() {
        // A session in the background keeps the server: the PC reconnects to the same port.
        if (users > 0 || live.value != null) return
        radar?.close()
        radar = null
        current.value = null
        games.value = emptyList()
    }

    fun showCode() {
        current.value = PairCode(newCode(), System.currentTimeMillis(), randomBytes(16))
        radar?.sayHello()
    }

    fun hideCode() {
        current.value = null
        radar?.sayHello()
    }

    private fun over(s: StreamSession) {
        if (live.compareAndSet(s, null)) closeIfIdle()
    }

    private class Radar(private val app: Context) {
        private val store = StreamStore.get(app)
        private val name = Devices.name(app).filter { !it.isISOControl() }.take(48)
        @Volatile private var over = false
        @Volatile private var air: DatagramSocket? = null
        private val server = runCatching { ServerSocket(Wire.PORT) }.getOrElse { ServerSocket(0) }
        private val room = Semaphore(6)
        private val from = ConcurrentHashMap<String, InetSocketAddress>()
        private val lock = (app.getSystemService(Context.WIFI_SERVICE) as WifiManager)
            .createMulticastLock("PrismHub:radar").apply { setReferenceCounted(false) }

        fun start() {
            Thread({ listen() }, "stream-radar").start()
            Thread({ serve() }, "stream-server").start()
        }

        fun close() {
            over = true
            runCatching { air?.close() }
            runCatching { server.close() }
            runCatching { lock.release() }
        }

        private fun listen() {
            runCatching { lock.acquire() }
            val buf = ByteArray(2048)
            while (!over) {
                try {
                    DatagramSocket(null).use { s ->
                        s.reuseAddress = true
                        s.broadcast = true
                        s.bind(InetSocketAddress(Wire.PORT))
                        s.soTimeout = 500
                        air = s
                        while (!over) {
                            val p = DatagramPacket(buf, buf.size)
                            try {
                                s.receive(p)
                                Wire.json(buf, Wire.MAGIC.length, p.length - Wire.MAGIC.length)
                                    ?.takeIf { p.length > 8 && String(buf, 0, 5, Charsets.US_ASCII) == Wire.MAGIC }
                                    ?.let { beacon(it, p.socketAddress as InetSocketAddress) }
                            } catch (_: java.net.SocketTimeoutException) {
                            }
                            tidy()
                        }
                    }
                } catch (e: Exception) {
                    if (!over) {
                        Log.w(TAG, "radar", e)
                        Thread.sleep(1500)
                    }
                }
            }
        }

        private fun beacon(m: JsonObject, addr: InetSocketAddress) {
            val pc = m.str("pc").take(64)
            if (m.int("v") != 1 || pc.isEmpty()) return
            if (m.str("state") == "bye") {
                from.remove(pc)
                games.value = games.value.filter { it.pc != pc }
                return
            }
            if (!store.prefs.value.discover && current.value == null) {
                if (games.value.isNotEmpty()) games.value = emptyList()
                return
            }
            if (from.size > 16 && !from.containsKey(pc)) return
            from[pc] = addr
            fun clean(k: String) = m.str(k).filter { !it.isISOControl() }.take(80)
            val now = System.currentTimeMillis()
            val hash = m.str("art").takeIf { it.length == 16 }.orEmpty()
            val old = games.value.find { it.pc == pc }
            val g = PcGame(
                pc, clean("name").ifEmpty { "PC" }, clean("title"), m.str("state") == "playing", art[hash], hash,
                since = old?.takeIf { it.title == clean("title") }?.since ?: now, seen = now
            )
            games.value = (games.value.filter { it.pc != pc } + g).sortedByDescending { it.since }
            // While playing, the PC on the screen tells its own.
            if (live.value == null && games.value.first().pc == pc) store.sawPc(m.pcScreen())
            hello(addr, hash)
        }

        private fun tidy() {
            // The lock makes the Wi-Fi chip hand over everyone's broadcasts: not worth it during a game.
            val wanted = live.value == null
            if (wanted != lock.isHeld) runCatching { if (wanted) lock.acquire() else lock.release() }
            val now = System.currentTimeMillis()
            if (games.value.any { now - it.seen > GONE_MS }) games.value = games.value.filter { now - it.seen <= GONE_MS }
            val c = current.value
            if (c != null && now - c.bornMs > PairCode.LIFE_MS) showCode()
        }

        /** Tells the PCs right away that a code appeared or left. */
        fun sayHello() {
            Thread({ for (a in from.values) hello(a, "") }, "stream-hello").start()
        }

        private fun hello(to: InetSocketAddress, hash: String) {
            val c = current.value
            val m = buildJsonObject {
                put("v", 1)
                put("phone", store.phoneId)
                put("name", name)
                put("tcp", server.localPort)
                put("want", if (hash.isEmpty() || art.containsKey(hash)) "" else hash)
                put("code", c != null)
                put("salt", c?.salt?.hex().orEmpty())
            }
            val b = (Wire.MAGIC + m).toByteArray()
            runCatching { air?.send(DatagramPacket(b, b.size, to)) }
        }

        private fun serve() {
            while (!over) {
                val s = try {
                    server.accept()
                } catch (_: IOException) {
                    if (over) return
                    Thread.sleep(200)
                    continue
                }
                if (!room.tryAcquire()) {
                    s.close()
                    continue
                }
                Thread({
                    val keep = runCatching { greet(s) }.getOrDefault(false)
                    room.release()
                    if (!keep) runCatching { s.close() }
                }, "stream-guest").start()
            }
        }

        /** True when the connection now belongs to a session. */
        private fun greet(s: Socket): Boolean {
            s.soTimeout = 5000
            s.tcpNoDelay = true
            val input = s.getInputStream()
            val (kind, body) = Wire.readFrame(input)
            if (kind == Wire.FRAME_ART) {
                keepArt(body)
                return false
            }
            if (kind != Wire.FRAME_PLAIN) return false
            val m = Wire.json(body) ?: return false
            return when (m.str("t")) {
                "resume" -> live.value?.takeIf { it.id.toLong() and 0xffffffffL == m.str("session").toLongOrNull() }?.rejoin(s) ?: false
                "pair" -> pair(s, m)
                else -> false
            }
        }

        /** Only a cover some PC announced, and only when its content matches the announced hash. */
        private fun keepArt(b: ByteArray) {
            if (b.size < 100) return
            val hash = b.copyOfRange(0, 8).hex()
            val jpeg = b.copyOfRange(8, b.size)
            if (games.value.none { it.artHash == hash } || sha256(jpeg).copyOf(8).hex() != hash) return
            val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size, o)
            if (o.outWidth !in 1..2048 || o.outHeight !in 1..2048) return
            val pic = BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size) ?: return
            if (art.size > 12) art.clear()
            art[hash] = pic
            games.value = games.value.map { if (it.artHash == hash) it.copy(art = pic) else it }
        }

        private fun pair(s: Socket, m: JsonObject): Boolean {
            val c = current.value ?: return false
            val pc = m.str("pc").take(64)
            val pa = m.str("pa").unhex() ?: return false
            val phone = store.phoneId
            fun say(v: JsonObject) = Wire.writeFrame(s.getOutputStream(), Wire.FRAME_PLAIN, v.toString().toByteArray())
            // Counted before the answer: giving up halfway is an attempt too.
            attempt(c)
            val sp = Spake(codeSecret(c.text, c.salt, pc, phone))
            val k = sp.finish(pa, "prismhub-pc:$pc", "prismhub-phone:$phone") ?: return false
            say(buildJsonObject { put("t", "pair"); put("pb", sp.share.hex()) })
            val (kind, body) = Wire.readFrame(s.getInputStream())
            val theirs = if (kind == Wire.FRAME_PLAIN) Wire.json(body)?.str("c")?.unhex() else null
            val right = theirs != null && java.security.MessageDigest.isEqual(theirs, k.theirs)
            // One use: of two PCs with the right code, only the first gets in.
            val mine = right && synchronized(this) { (current.value?.text == c.text).also { if (it) current.value = null } }
            if (!mine) {
                say(buildJsonObject { put("t", "no") })
                return false
            }
            say(buildJsonObject { put("t", "confirm"); put("c", k.mine.hex()) })
            val game = games.value.find { it.pc == pc }
            live.value?.end()
            val session = StreamSession(
                app, pc, m.str("name").filter { !it.isISOControl() }.take(48).ifEmpty { "PC" }, game?.title.orEmpty(), Keys(k.ke), s, StreamHub::over
            )
            live.value = session
            app.startActivity(Intent(app, StreamActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            return true
        }

        private fun attempt(c: PairCode) = synchronized(this) {
            val now = current.value
            if (now?.text == c.text) {
                if (now.tries + 1 >= MAX_TRIES) showCode() else current.value = now.copy(tries = now.tries + 1)
            }
        }
    }
}
