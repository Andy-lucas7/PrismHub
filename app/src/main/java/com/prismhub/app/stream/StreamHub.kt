package com.prismhub.app.stream

import com.prismhub.app.audio.Sfx
import com.prismhub.app.audio.PrismSounds
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.wifi.WifiManager
import android.util.Log
import android.util.LruCache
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
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray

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
    internal val seen: Long,
    /** Both ends hold the key: no code needed. */
    val paired: Boolean = false
)

/** A paired PC with PrismHub open right now, playing or not. */
data class PcHost(val pc: String, val name: String, internal val seen: Long)

data class PcTitle(val id: String, val title: String, internal val artHash: String, internal val jpeg: ByteArray? = null)

/** The "Jogar no PC" window: the library of one paired PC. */
data class PcLibrary(
    val pc: String,
    val name: String,
    /** Null while it is on its way. */
    val games: List<PcTitle>? = null,
    /** The game chosen, while the PC has not connected yet. */
    val opening: String? = null,
    val error: String = ""
)

/** What this phone asked of a paired PC; the PC answers by connecting. */
private data class Want(
    val pc: String, val library: Boolean, val game: String?, val at: Long = System.currentTimeMillis(),
    /** Asked while no screen may be showing: the radar stays up until it is answered or gives up. */
    val hold: Boolean = false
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
    /** The "Jogar no PC" card: Wi-Fi drops broadcasts in bursts, and closing PrismHub says "bye" anyway. */
    private const val HOST_GONE_MS = 15_000L
    private const val CALL_MS = 6000L
    /** PrismHub restarting on the PC: the process, the GPU and the library come up first. */
    private const val REOPEN_MS = 25_000L
    private const val MAX_TRIES = 8

    private val games = MutableStateFlow<List<PcGame>>(emptyList())
    private val current = MutableStateFlow<PairCode?>(null)
    private val live = MutableStateFlow<StreamSession?>(null)

    /** Most recent first. */
    val pcs: StateFlow<List<PcGame>> = games.asStateFlow()
    val code: StateFlow<PairCode?> = current.asStateFlow()
    val session: StateFlow<StreamSession?> = live.asStateFlow()

    private val online = MutableStateFlow<List<PcHost>>(emptyList())
    private val shelf = MutableStateFlow<PcLibrary?>(null)
    val hosts: StateFlow<List<PcHost>> = online.asStateFlow()
    val library: StateFlow<PcLibrary?> = shelf.asStateFlow()
    @Volatile private var want: Want? = null
    /** PC and title of the game this phone opened there and left open when the transmission ended. */
    @Volatile internal var leftOpen: Pair<String, String>? = null

    private val incoming = MutableStateFlow<Transfer?>(null)
    /** Set from the moment a game is asked for until its picture is on screen: the transfer animation. */
    val transfer: StateFlow<Transfer?> = incoming.asStateFlow()

    /** Sets the trip off: its sound, and the PC's sound held back so the two do not echo each other. */
    private fun fly(t: Transfer) {
        incoming.value = t
        PrismSounds.play(Sfx.BURST)
        AudioOut.hushUntil = t.startedAt + 2000
    }

    fun endTransfer() {
        incoming.value = null
    }

    fun cancelTransfer() {
        incoming.value = null
        want = null
        shelf.value = shelf.value?.copy(opening = null)
    }

    private val art = ConcurrentHashMap<String, Bitmap>()
    /** The covers as they came (some 30 KB each); only the ones on screen are decoded, by [cover]. */
    private val covers = ConcurrentHashMap<String, ByteArray>()
    private val decoded = object : LruCache<String, Bitmap>(24 shl 20) {
        override fun sizeOf(key: String, value: Bitmap) = value.allocationByteCount
    }

    /** The cover of [g] if it is already decoded. */
    internal fun readyCover(g: PcTitle): Bitmap? = if (g.jpeg == null) null else decoded[g.artHash]

    /** Decodes the cover of [g]; not for the UI thread. */
    internal fun cover(g: PcTitle): Bitmap? = readyCover(g) ?: g.jpeg?.let { b ->
        runCatching { BitmapFactory.decodeByteArray(b, 0, b.size) }.getOrNull()?.also { decoded.put(g.artHash, it) }
    }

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
        if (users > 0 || live.value != null || want?.hold == true) return
        radar?.close()
        radar = null
        current.value = null
        incoming.value = null
        games.value = emptyList()
        // `online` stays: coming back shows the card at once, and it expires on its own.
        shelf.value = null
        want = null
    }

    /** A card was tapped: a paired PC connects on its own, any other one needs the code. */
    fun play(g: PcGame, from: Launchpad? = null) {
        if (!g.paired) return showCode()
        fly(Transfer(g.name, g.title, g.art, from = from))
        ask(Want(g.pc, library = false, game = null))
    }

    /** Back to a transmission left running: the same trip from the player, to the picture that is waiting. */
    fun resume(context: Context, art: Bitmap?, from: Launchpad?) {
        val s = live.value ?: return
        fly(Transfer(s.pcName, s.title, art, from = from))
        context.startActivity(Intent(context, StreamActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION))
    }

    fun openLibrary(host: PcHost) {
        shelf.value = PcLibrary(host.pc, host.name)
        ask(Want(host.pc, library = true, game = null))
    }

    fun playFromLibrary(id: String, from: Launchpad? = null) {
        val l = shelf.value ?: return
        shelf.value = l.copy(opening = id, error = "")
        val chosen = l.games?.find { it.id == id }
        fly(Transfer(l.name, chosen?.title.orEmpty(), chosen?.let(::readyCover), from = from))
        ask(Want(l.pc, library = false, game = id))
    }

    fun closeLibrary() {
        shelf.value = null
        decoded.evictAll()
        want = null
    }

    private fun ask(w: Want) {
        want = w
        radar?.sayHello()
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
        if (live.compareAndSet(s, null)) {
            incoming.value = null
            if (s.restarting) {
                // The elevated PrismHub takes a moment to appear; the call goes out with its first beacon.
                fly(Transfer(s.pcName, s.title, null))
                ask(Want(s.pcId, library = false, game = null, hold = true))
            }
            closeIfIdle()
        }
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
            expireHosts()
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
                online.value = online.value.filter { it.pc != pc }
                return
            }
            fun clean(k: String) = m.str(k).filter { !it.isISOControl() }.take(80)
            val now = System.currentTimeMillis()
            // Paired only while both sides remember it: the PC lists the phones it knows.
            val knows = (m["knows"] as? JsonArray)?.any { (it as? JsonPrimitive)?.content == store.phoneId } == true
            val paired = knows && store.pairedPc(pc) != null
            val idle = m.str("state") == "idle"
            if (idle && live.value == null && leftOpen?.first == pc) leftOpen = null
            val show = !idle && (store.prefs.value.discover || current.value != null)
            if (!show && games.value.any { it.pc == pc }) games.value = games.value.filter { it.pc != pc }
            if (!paired && !show) return
            if (from.size > 16 && !from.containsKey(pc)) return
            from[pc] = addr
            online.value = online.value.filter { it.pc != pc } +
                listOfNotNull(if (paired) PcHost(pc, clean("name").ifEmpty { "PC" }, now) else null)
            if (!show) {
                if (live.value == null) store.sawPc(m.pcScreen())
                hello(addr, pc, "")
                return
            }
            val hash = m.str("art").takeIf { it.length == 16 }.orEmpty()
            val old = games.value.find { it.pc == pc }
            val g = PcGame(
                pc, clean("name").ifEmpty { "PC" }, clean("title"), m.str("state") == "playing", art[hash], hash,
                since = old?.takeIf { it.title == clean("title") }?.since ?: now, seen = now, paired = paired
            )
            games.value = (games.value.filter { it.pc != pc } + g).sortedByDescending { it.since }
            // While playing, the PC on the screen tells its own.
            if (live.value == null && games.value.first().pc == pc) store.sawPc(m.pcScreen())
            hello(addr, pc, hash)
        }

        private fun tidy() {
            // The lock makes the Wi-Fi chip hand over everyone's broadcasts: not worth it during a game,
            // except while looking for the PC again.
            val wanted = live.value?.let { it.phase.value == StreamPhase.RECONNECTING } ?: true
            if (wanted != lock.isHeld) runCatching { if (wanted) lock.acquire() else lock.release() }
            val now = System.currentTimeMillis()
            if (games.value.any { now - it.seen > GONE_MS }) games.value = games.value.filter { now - it.seen <= GONE_MS }
            expireHosts()
            val w = want
            if (w != null && now - w.at > if (w.hold) REOPEN_MS else CALL_MS) {
                want = null
                incoming.value = null
                when {
                    // Nothing on screen asked: just let the radar go if no one else uses it.
                    w.hold -> closeIfIdle()
                    w.library || w.game != null -> shelf.value = shelf.value?.copy(opening = null, error = "O PC não respondeu.")
                    // It may have forgotten this phone: the code still works.
                    else -> showCode()
                }
            }
            val c = current.value
            if (c != null && now - c.bornMs > PairCode.LIFE_MS) showCode()
        }

        private fun expireHosts() {
            val now = System.currentTimeMillis()
            if (online.value.any { now - it.seen > HOST_GONE_MS }) online.value = online.value.filter { now - it.seen <= HOST_GONE_MS }
        }

        /** Tells the PCs right away that a code appeared or left. */
        fun sayHello() {
            Thread({ for ((pc, a) in from) hello(a, pc, "") }, "stream-hello").start()
        }

        private fun hello(to: InetSocketAddress, pc: String, hash: String) {
            val c = current.value
            val m = buildJsonObject {
                put("v", 1)
                put("phone", store.phoneId)
                put("name", name)
                put("tcp", server.localPort)
                put("want", if (hash.isEmpty() || art.containsKey(hash)) "" else hash)
                put("code", c != null)
                put("salt", c?.salt?.hex().orEmpty())
                if (want?.pc == pc) put("call", pc)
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
                "hi" -> answer(s, m)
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

        /** A paired PC connecting because this phone asked: both prove they hold the key. */
        private fun answer(s: Socket, m: JsonObject): Boolean {
            val pc = m.str("pc").take(64)
            fun say(v: JsonObject) = Wire.writeFrame(s.getOutputStream(), Wire.FRAME_PLAIN, v.toString().toByteArray())
            val link = store.pairedPc(pc)
            val key = link?.key?.unhex()
            val na = m.str("n").unhex()?.takeIf { it.size == 16 }
            // Nothing starts that was not asked for here.
            if (key == null || na == null || want?.pc != pc) {
                say(buildJsonObject { put("t", "no") })
                return false
            }
            val phone = store.phoneId
            val nb = randomBytes(16)
            say(buildJsonObject { put("t", "hi"); put("n", nb.hex()); put("c", linkProof(key, "phone", na, nb, pc, phone).hex()) })
            val (kind, body) = Wire.readFrame(s.getInputStream())
            val theirs = if (kind == Wire.FRAME_PLAIN) Wire.json(body)?.str("c")?.unhex() else null
            if (theirs == null || !java.security.MessageDigest.isEqual(theirs, linkProof(key, "pc", na, nb, pc, phone))) return false
            val w = synchronized(this) { want?.takeIf { it.pc == pc }?.also { want = null } } ?: return false
            val pcName = m.str("name").filter { !it.isISOControl() }.take(48).ifEmpty { link.name }
            store.keepPc(link.copy(name = pcName, last = System.currentTimeMillis()))
            val keys = linkSession(key, na, nb)
            if (w.library) {
                readLibrary(s, keys, pc)
                return false
            }
            val title = if (w.game == null) games.value.find { it.pc == pc }?.title.orEmpty()
            else shelf.value?.games?.find { it.id == w.game }?.title.orEmpty()
            shelf.value = null
            start(s, keys, pc, pcName, title, w.game)
            return true
        }

        /** The list, then the covers this phone does not have yet, then the end. */
        private fun readLibrary(s: Socket, keys: Keys, pc: String) {
            val down = keys.controlDown.copy()
            var heard = 0L
            fun open(b: ByteArray): JsonObject? {
                if (b.size < 8 + TAG_BYTES) return null
                val n = b.int(0).toLong() shl 32 or (b.int(4).toLong() and 0xffffffffL)
                val plain = ByteArray(b.size)
                val size = if (n > heard) down.open(n, b, 0, b, 8, b.size - 8, plain, 0) else -1
                if (size < 0) return null
                heard = n
                return Wire.json(plain, 0, size)
            }
            fun show(change: (PcLibrary) -> PcLibrary) {
                shelf.value = shelf.value?.takeIf { it.pc == pc }?.let(change) ?: shelf.value
            }
            runCatching {
                s.soTimeout = 15_000
                val ask = buildJsonObject {
                    put("t", "library")
                    putJsonArray("have") { covers.keys.forEach { add(it) } }
                }.toString().toByteArray()
                val b = ByteArray(8 + ask.size + TAG_BYTES)
                b.putInt(4, 1)
                keys.controlUp.seal(1, b, 0, ask, 0, ask.size, b, 8)
                Wire.writeFrame(s.getOutputStream(), Wire.FRAME_SEALED, b)
                val input = s.getInputStream().buffered()
                while (shelf.value?.pc == pc) {
                    val (kind, body) = Wire.readFrame(input)
                    if (kind == Wire.FRAME_ART) {
                        keepCover(body)?.let { (hash, jpeg) ->
                            show { l -> l.copy(games = l.games?.map { if (it.artHash == hash) it.copy(jpeg = jpeg) else it }) }
                        }
                        continue
                    }
                    val m = open(body) ?: throw IOException("not authentic")
                    if (m.str("t") == "end") break
                    val list = (m["games"] as? JsonArray).orEmpty().mapNotNull { e ->
                        val g = e as? JsonObject ?: return@mapNotNull null
                        val hash = g.str("art")
                        PcTitle(g.str("id"), g.str("title").filter { !it.isISOControl() }.take(80), hash, covers[hash])
                    }
                    show { it.copy(games = list, error = "") }
                }
            }.onFailure {
                Log.w(TAG, "library", it)
                show { l -> if (l.games == null) l.copy(error = "A biblioteca não chegou.") else l }
            }
        }

        private fun keepCover(b: ByteArray): Pair<String, ByteArray>? {
            if (b.size < 100) return null
            val hash = b.copyOfRange(0, 8).hex()
            val jpeg = b.copyOfRange(8, b.size)
            if (sha256(jpeg).copyOf(8).hex() != hash) return null
            val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size, o)
            if (o.outWidth !in 1..2048 || o.outHeight !in 1..2048) return null
            if (covers.size > 500) covers.clear()
            covers[hash] = jpeg
            return hash to jpeg
        }

        private fun start(s: Socket, keys: Keys, pc: String, pcName: String, title: String, game: String?, code: String? = null) {
            val asked = incoming.value
            live.value?.end()
            // Already set when it was asked for here; a pairing code arrives without it
            if (asked != null) incoming.value = asked else fly(Transfer(pcName, title, games.value.find { it.pc == pc }?.art, code = code))
            live.value = StreamSession(app, pc, pcName, title, keys, s, game, StreamHub::over)
            app.startActivity(Intent(app, StreamActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION))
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
            val pcName = m.str("name").filter { !it.isISOControl() }.take(48).ifEmpty { "PC" }
            store.keepPc(PairedPc(pc, pcName, linkKey(k.ke).hex(), System.currentTimeMillis()))
            start(s, Keys(k.ke), pc, pcName, games.value.find { it.pc == pc }?.title.orEmpty(), null, c.text)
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
