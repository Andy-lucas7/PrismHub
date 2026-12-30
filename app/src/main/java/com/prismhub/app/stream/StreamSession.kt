package com.prismhub.app.stream

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Process
import android.util.Log
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.SynchronousQueue
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject

enum class StreamPhase { LAUNCHING, LIVE, PAUSED, RECONNECTING, ENDED }

data class StreamInfo(
    val codec: String, val w: Int, val h: Int, val fps: Int, val kbps: Int, val pad: Boolean, val limits: List<String>,
    /** This PC knows the command that picks the kind of pad. */
    val ds4: Boolean = false
)

/** Where the install or removal of the PC's virtual monitor stands. */
data class DriverStep(val step: String, val why: String)

data class StreamStats(
    val received: Int, val shown: Int, val mbps: Float, val hostMs: Float, val netMs: Float,
    val decodeMs: Float, val loss: Float, val lostFrames: Int
) {
    /** Capture on the PC until the picture is handed to the screen. */
    val totalMs: Float get() = hostMs + netMs + decodeMs
}

data class Rumble(val pad: Int, val low: Int, val high: Int)

/** A paired PC: control connection, media in, commands out. Lives apart from the player's screen. */
class StreamSession internal constructor(
    context: Context,
    val pcId: String,
    val pcName: String,
    val title: String,
    private val keys: Keys,
    first: Socket,
    /** A game picked from the PC's library; null joins what is open. */
    private val game: String?,
    private val onOver: (StreamSession) -> Unit
) {
    private val app = context.applicationContext
    private val store = StreamStore.get(app)
    private val pcAddress: InetAddress = first.inetAddress
    internal val id = keys.session

    val phase = MutableStateFlow(StreamPhase.LAUNCHING)
    val reason = MutableStateFlow("")
    val info = MutableStateFlow<StreamInfo?>(null)
    val stats = MutableStateFlow<StreamStats?>(null)
    val pictureSize = MutableStateFlow(16 to 9)
    val textFocus = MutableStateFlow(false)
    val rumble = MutableSharedFlow<Rumble>(extraBufferCapacity = 32)
    /** The game in front on the PC runs as administrator, so mouse and keys do not reach it. Its title. */
    val admin = MutableStateFlow<String?>(null)
    val adminRefused = MutableStateFlow(false)
    val driverStep = MutableStateFlow<DriverStep?>(null)
    private var dismissedAdmin: String? = null
    /** PrismHub on the PC is giving way to an elevated copy: this phone asks for the picture again. */
    @Volatile internal var restarting = false
        private set

    internal val commands = CommandQueue()
    @Volatile private var over = false
    @Volatile private var video: VideoOut? = null
    /** What the player's screen is doing, to match the PC's log with what the person saw. */
    @Volatile internal var menuOpen = false
    private val udp = DatagramSocket(null).apply {
        receiveBufferSize = 8 shl 20
        // Voice class: goes ahead of other traffic on Wi-Fi.
        runCatching { trafficClass = 0xB8 }
        // A known port helps whoever opens ports by hand; any other one works too.
        runCatching { bind(InetSocketAddress(Wire.PORT + 1)) }.onFailure { bind(InetSocketAddress(0)) }
    }
    private val sender = CommandSender(commands, keys.input, keys.session, ::send)
    private val outbox = LinkedBlockingQueue<JsonObject>()
    private val back = SynchronousQueue<Socket>()
    @Volatile private var audio: AudioOut? = null
    @Volatile private var hasPad = false
    @Volatile private var askKey = false
    /**
     * Where the PC sends from. The socket itself is never connected: that would tie it to one of the phone's
     * networks, and a VPN or a second network would silence the video.
     */
    @Volatile private var peer: java.net.SocketAddress? = null
    private val wifi = (app.getSystemService(Context.WIFI_SERVICE) as WifiManager)
        .createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "PrismHub:stream").apply { setReferenceCounted(false) }

    init {
        runCatching { wifi.acquire() }
        hasPad = Devices.pads().isNotEmpty()
        sayConfig("client")
        Thread({ control(first) }, "stream-control").start()
        Thread({ receive() }, "stream-receive").start()
        sender.start()
    }

    // ---- What the player asks for

    /** Sends the current options. The PC changes only what is different. */
    fun reconfigure() = sayConfig("config")

    fun padPlugged(on: Boolean) {
        if (hasPad != on) {
            hasPad = on
            sayConfig("config")
        }
    }

    private val alarm = android.os.Handler(android.os.Looper.getMainLooper())

    /** The player left the screen: the PC stops sending and the session waits for a minute. */
    fun pause() {
        away = true
        sayPause()
        countdown()
    }

    /** [left] tells the PC the person is gone, not just in the editor of the controls. */
    private fun sayPause() = outbox.add(buildJsonObject { put("t", "pause"); put("left", !editing) })

    /** A minute away ends the transmission and closes the game this phone opened. */
    private fun countdown() {
        alarm.removeCallbacksAndMessages(null)
        if (!editing) alarm.postDelayed({ end(canCloseGame) }, 60_000)
    }

    private var away = false

    /** The editor of the on-screen controls is open over the player: it takes as long as it needs. */
    internal var editing = false
        set(on) {
            field = on
            if (!away || phase.value == StreamPhase.ENDED) return
            sayPause()
            countdown()
        }

    fun resume() {
        away = false
        alarm.removeCallbacksAndMessages(null)
        say("resume")
        askKey = true
    }

    /**
     * This phone opened the game on the PC from its library, now or in an earlier transmission that
     * left it open: ending may close it too, so the person is asked.
     */
    val canCloseGame = game != null || StreamHub.leftOpen == pcId to title

    private var closingGame = false

    /** Ends for both sides. [closeGame]: the game closes on the PC too. */
    fun end(closeGame: Boolean = false) {
        closingGame = closeGame
        if (closeGame) outbox.add(buildJsonObject { put("t", "bye"); put("close", true) })
        else say("bye")
        finish("")
    }

    internal fun attach(v: VideoOut?) {
        video = v
        if (v != null) {
            info.value?.let { v.fps = it.fps; v.width = it.w; v.height = it.h }
            askKey = true
        }
    }

    private fun sayConfig(kind: String) {
        val p = store.effective()
        val screen = Devices.screen(app)
        outbox.add(buildJsonObject {
            put("t", kind)
            if (kind == "client" && game != null) put("game", game)
            put("udp", udp.localPort)
            putJsonArray("codecs") { Decoders.names(p.codec).forEach { add(it) } }
            put("height", p.height)
            put("wide", p.widens(screen.w, screen.h))
            put("fps", p.fps)
            put("kbps", p.kbpsFor(screen.w, screen.h))
            put("fec", p.fec)
            put("audio", p.audio)
            put("mute", p.mutePc)
            put("pad", hasPad)
            putJsonObject("screen") { put("w", screen.w); put("h", screen.h); put("hz", screen.hz) }
        })
    }

    /** Asks the PC to install the virtual monitor of ultrawide; [driverStep] follows it. */
    fun installDriver() = driver("install")

    fun removeDriver() = driver("remove")

    private fun driver(what: String) {
        driverStep.value = DriverStep("waiting", "")
        val screen = Devices.screen(app)
        outbox.add(buildJsonObject {
            put("t", "vdd")
            put("do", what)
            // The driver only learns modes when it starts: this screen's go in with the install.
            putJsonObject("screen") { put("w", screen.w); put("h", screen.h) }
        })
    }

    /** Asks the PC to reopen PrismHub as administrator. */
    fun elevate() {
        dismissAdmin()
        adminRefused.value = false
        say("elevate")
    }

    fun dismissAdmin() {
        dismissedAdmin = admin.value ?: return
        admin.value = null
    }

    private fun say(t: String) {
        outbox.add(JsonObject(mapOf("t" to JsonPrimitive(t))))
    }

    private fun finish(why: String) {
        synchronized(this) {
            if (over) return
            over = true
        }
        alarm.removeCallbacksAndMessages(null)
        store.game.value = null
        if (canCloseGame) StreamHub.leftOpen = if (closingGame) null else pcId to title
        reason.value = why
        phase.value = StreamPhase.ENDED
        sender.stop()
        audio?.stop()
        // The last message still goes out before the connection closes.
        Thread({
            Thread.sleep(150)
            udp.close()
            outbox.add(JsonObject(emptyMap()))
        }, "stream-end").start()
        runCatching { wifi.release() }
        onOver(this)
    }

    // ---- Control connection

    /** A connection that says it is this session coming back. False when nobody waits for it. */
    internal fun rejoin(s: Socket): Boolean {
        if (over) return false
        // The PC gave up on the old connection; here it may still look open (the Wi-Fi dropped) and
        // the reader would sit on it forever.
        runCatching { link?.close() }
        return back.offer(s, 2, TimeUnit.SECONDS)
    }

    @Volatile private var link: Socket? = null

    private fun control(first: Socket) {
        val up = keys.controlUp.copy()
        val down = keys.controlDown.copy()
        var sent = 0L
        var heard = 0L
        var sock = first
        while (!over) {
            val s = sock
            link = s
            val alive = java.util.concurrent.atomic.AtomicBoolean(true)
            s.tcpNoDelay = true
            s.soTimeout = 0
            val writer = Thread({
                try {
                    while (alive.get()) {
                        val m = outbox.poll(1, TimeUnit.SECONDS) ?: continue
                        if (m.isEmpty()) break
                        val text = m.toString().toByteArray()
                        val b = ByteArray(8 + text.size + TAG_BYTES)
                        val n = ++sent
                        b.putInt(0, (n ushr 32).toInt())
                        b.putInt(4, n.toInt())
                        up.seal(n, b, 0, text, 0, text.size, b, 8)
                        Wire.writeFrame(s.getOutputStream(), Wire.FRAME_SEALED, b)
                    }
                } catch (_: IOException) {
                }
                if (over) runCatching { s.close() }
            }, "stream-control-out").apply { start() }
            try {
                val input = s.getInputStream().buffered()
                while (!over) {
                    val (kind, b) = Wire.readFrame(input)
                    if (kind != Wire.FRAME_SEALED || b.size < 8 + TAG_BYTES) throw IOException("unexpected frame")
                    val n = b.int(0).toLong() shl 32 or (b.int(4).toLong() and 0xffffffffL)
                    val plain = ByteArray(b.size)
                    val size = if (n > heard) down.open(n, b, 0, b, 8, b.size - 8, plain, 0) else -1
                    if (size < 0) throw IOException("not authentic")
                    heard = n
                    Wire.json(plain, 0, size)?.let(::handle)
                }
            } catch (_: IOException) {
            }
            alive.set(false)
            if (over) {
                writer.join(2000)
                runCatching { s.close() }
                return
            }
            runCatching { s.close() }
            // The PC dials the same port again for 60 s, with the same keys.
            phase.value = StreamPhase.RECONNECTING
            writer.join()
            val until = System.nanoTime() + 60_000_000_000L
            var fresh: Socket? = null
            while (!over && fresh == null && System.nanoTime() < until) fresh = back.poll(500, TimeUnit.MILLISECONDS)
            if (fresh == null) return finish("A conexão com o PC caiu.")
            sock = fresh
            askKey = true
        }
        runCatching { sock.close() }
    }

    private fun handle(m: JsonObject) {
        when (m.str("t")) {
            "stream" -> {
                val i = StreamInfo(
                    m.str("codec"), m.int("w").coerceIn(16, 8192), m.int("h").coerceIn(16, 8192), m.int("fps").coerceIn(1, 240),
                    m.int("kbps"), m.bool("pad"),
                    (m["limits"] as? kotlinx.serialization.json.JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.content }.orEmpty(),
                    m.bool("ds4")
                )
                commands.padKinds = i.ds4
                store.sawPc(m.pcScreen())
                store.sawDriver(m.str("vdd"))
                video?.let { it.fps = i.fps; it.width = i.w; it.height = i.h }
                pictureSize.value = i.w to i.h
                info.value = i
                if (phase.value == StreamPhase.RECONNECTING) phase.value = StreamPhase.LAUNCHING
            }
            "state" -> when (m.str("s")) {
                "launching" -> phase.value = StreamPhase.LAUNCHING
                "live" -> phase.value = StreamPhase.LIVE
                "paused" -> phase.value = StreamPhase.PAUSED
                "ended" -> finish(m.str("why"))
            }
            "game" -> store.game.value = m.str("id").takeIf { it.isNotEmpty() }?.let { ShownGame(it.take(200), m.str("title").take(80), m.str("platform").take(20)) }
            "rumble" -> rumble.tryEmit(Rumble(m.int("pad"), m.int("low"), m.int("high")))
            "text" -> textFocus.value = m.bool("on")
            "admin" -> {
                if (m.bool("refused")) {
                    dismissedAdmin = null
                    adminRefused.value = true
                }
                admin.value = m.str("game").takeIf { m.bool("on") && it != dismissedAdmin }
            }
            "vdd" -> {
                store.sawDriver(m.str("vdd"))
                driverStep.value = DriverStep(m.str("s"), m.str("why").take(300))
            }
            "restart" -> {
                restarting = true
                finish("")
            }
            "bye" -> finish("")
        }
    }

    // ---- Media

    private fun send(b: ByteArray, len: Int) {
        val to = peer ?: return
        runCatching { udp.send(DatagramPacket(b, len, to)) }
    }

    private fun receive() {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_DISPLAY)
        val media = keys.media.copy()
        val small = PacketSeal(media, id)
        val back = PacketSeal(keys.input.copy(), id)
        val inbox = Inbox(udp)
        Thread({
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            inbox.read()
        }, "stream-socket").start()
        val plain = ByteArray(2048)
        val body = ByteArray(1300)
        val out = ByteArray(1400)

        var stamp = 0
        var hostTenths = 0
        var arrived = 0L
        var arrivalGap = 0L
        val frames = Assembler(id, keys.media.copy()) { f, n, isKey, us, host, _ ->
            val t = System.nanoTime()
            if (arrived != 0L) arrivalGap = maxOf(arrivalGap, t - arrived)
            arrived = t
            stamp = us
            hostTenths = host
            // Without a screen (app in the background) frames are read and dropped.
            video?.feed(f, n, isKey, arrived) ?: true
        }

        val start = System.nanoTime()
        fun us(now: Long) = ((now - start) / 1000).toInt()
        var beat = 0L
        var lastPacket = System.nanoTime()
        var second = lastPacket
        var bytes = 0L
        var loss = 0
        var echo = 0
        var offset: Long? = null
        var hostSum = 0L
        var netSum = 0L
        var timed = 0
        var frameSeen = 0
        val heardAudio = HashSet<Int>()
        var silent = false

        while (!over) {
            // Short waits only while something is missing; otherwise the thread sleeps until a packet comes.
            val now: Long
            if (inbox.take(if (frames.waiting) 1_000_000L else 20_000_000L)) {
                now = inbox.time
                val buf = inbox.buf
                val n = inbox.size
                if (n < 6 || buf.int(2) != id) continue
                // The first packet of this session tells the port the PC sends from.
                if (peer == null) {
                    val from = inbox.sender as? InetSocketAddress
                    if (from == null || from.address != pcAddress) continue
                    peer = from
                }
                lastPacket = now
                bytes += n
                when (buf.u8(0)) {
                    Wire.VIDEO -> frames.packet(buf, n, now)
                    Wire.AUDIO -> {
                        val c = buf.int(6)
                        if (n == 10 + 4 + AudioOut.BLOCK + TAG_BYTES && c !in heardAudio && small.open(0, buf, n, plain) > 0) {
                            if (heardAudio.size > 64) heardAudio.clear()
                            heardAudio.add(c)
                            val a = audio ?: AudioOut().also { audio = it; it.start() }
                            a.push(c, plain, 4)
                        }
                    }
                    Wire.CLOCK -> if (small.open(Wire.SPACE_CLOCK, buf, n, plain) == 12) {
                        // Proven to be the PC: its port may have changed after a drop.
                        inbox.sender?.let { peer = it }
                        commands.confirm(plain.int(0))
                        val e = plain.int(4)
                        if (e != echo && e != 0) {
                            echo = e
                            val d = us(now) - e
                            if (d in 0..500_000) {
                                frames.rttNs = (frames.rttNs * 7 + d * 1000L) / 8
                                val o = plain.int(8).toLong() - us(now) + d / 2
                                // The quickest round trips give the truest clock.
                                val old = offset
                                offset = if (old == null || d * 1000L < frames.rttNs) o else (old * 31 + o) / 32
                            }
                        }
                    }
                }
            } else now = System.nanoTime()

            if (frames.frames != frameSeen) {
                frameSeen = frames.frames
                offset?.let { o ->
                    val net = us(arrived) + o - stamp - hostTenths * 100L
                    hostSum += hostTenths * 100L
                    netSum += net.coerceIn(0, 1_000_000)
                    timed++
                }
            }

            if (askKey) {
                askKey = false
                frames.needKey()
            }
            info.value?.let { frames.patienceNs = maxOf(2_000_000_000L / it.fps, 14_000_000L + frames.rttNs) }
            var len = 7
            var group = -1
            frames.missing(now) { frame, shard ->
                if (group < 0 || body.int(group) != frame || body.u8(group + 4) == 255) {
                    if (len + 7 > body.size) return@missing
                    group = len
                    body.putInt(group, frame)
                    body[group + 4] = 0
                    len += 5
                }
                if (len + 2 <= body.size) {
                    body.putShort(len, shard)
                    len += 2
                    body[group + 4] = (body.u8(group + 4) + 1).toByte()
                }
            }
            val key = frames.wantsKey(now)
            if (len > 7 || key || now - beat > 50_000_000L) {
                beat = now
                body.putInt(0, us(now).coerceAtLeast(1))
                body[4] = if (key) 1 else 0
                body.putShort(5, loss)
                send(out, back.seal(Wire.FEEDBACK, Wire.SPACE_FEEDBACK, body, len, out))
            }

            if (now - second >= 1_000_000_000L) {
                val t = (now - second) / 1e9f
                second = now
                loss = frames.takeLoss()
                val v = video
                val dec = v?.decoded ?: 0
                stats.value = StreamStats(
                    received = (frames.frames - lastFrames).also { lastFrames = frames.frames },
                    shown = v?.shown ?: 0,
                    mbps = bytes * 8e-6f / t,
                    hostMs = if (timed > 0) hostSum / 1000f / timed else 0f,
                    netMs = if (timed > 0) netSum / 1000f / timed else 0f,
                    decodeMs = if (dec > 0) (v?.decodeUs ?: 0L) / 1000f / dec else 0f,
                    loss = loss / 10f,
                    lostFrames = frames.lost
                )
                if (Log.isLoggable(TAG, Log.DEBUG)) Log.d(TAG, "${stats.value} total ${stats.value?.totalMs} repaired ${frames.repaired}")
                report(v, stats.value!!, arrivalGap / 1_000_000)
                arrivalGap = 0
                v?.let { it.shown = 0; it.decoded = 0; it.decodeUs = 0L; it.rendered = 0; it.renderGapMs = 0; it.dropped = 0 }
                bytes = 0
                hostSum = 0
                netSum = 0
                timed = 0
            }
            val quiet = now - lastPacket
            if (quiet > 60_000_000_000L) return finish("O PC parou de responder.")
            if (quiet > 3_000_000_000L && !silent && phase.value == StreamPhase.LIVE) {
                silent = true
                phase.value = StreamPhase.RECONNECTING
            } else if (silent && quiet < 1_000_000_000L) {
                silent = false
                askKey = true
                if (phase.value == StreamPhase.RECONNECTING) phase.value = StreamPhase.LIVE
            }
        }
    }

    /** One line a second in the PC's log, next to what the PC measured. */
    private fun report(v: VideoOut?, s: StreamStats, arrivalGapMs: Long) {
        if (v == null) return
        outbox.add(buildJsonObject {
            put("t", "stats")
            put("recebidos", s.received)
            put("entregues", s.shown)
            put("na_tela", v.rendered)
            put("intervalo_chegada_max", arrivalGapMs)
            put("intervalo_tela_max", v.renderGapMs)
            put("descartados_decod", v.dropped)
            put("perdidos_total", s.lostFrames)
            put("decod_ms", s.decodeMs.toInt())
            put("rede_ms", s.netMs.toInt())
            put("perda", s.loss)
            put("tela_hz", screenHz())
            put("menu", menuOpen)
            put("preencher", store.prefs.value.fill)
            put("cor", v.colorPass)
            put("decod_abertos", v.opened)
            put("cor_travou", v.colorStalls)
        })
    }

    private fun screenHz(): Int =
        app.getSystemService(android.hardware.display.DisplayManager::class.java)
            .getDisplay(android.view.Display.DEFAULT_DISPLAY)?.refreshRate?.toInt() ?: 0

    private var lastFrames = 0

    private companion object {
        const val TAG = "PrismStream"
    }
}
