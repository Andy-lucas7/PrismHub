package com.prismhub.app.stream

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

enum class StreamQuality(val label: String) {
    MAX("Máxima"), BALANCED("Equilibrada"), ECONOMY("Econômica"), CUSTOM("Personalizada")
}

enum class PadShow(val label: String) { AUTO("Automático"), ALWAYS("Sempre"), NEVER("Nunca") }

enum class TouchMode(val label: String) { TRACKPAD("Trackpad"), DIRECT("Toque direto") }

/** A PC that typed this phone's code once: from then on it connects without one. */
@Serializable
data class PairedPc(val id: String, val name: String, val key: String, val last: Long)

/** The PC's monitor as it is now: the most the stream can carry. */
@Serializable
data class PcScreen(val w: Int, val h: Int, val hz: Int)

/** What one game keeps for itself; null follows the general choice. */
@Serializable
data class GamePad(val style: PadStyle? = null, val layout: List<PadElement>? = null, val playStation: Boolean? = null)

/** Places and sizes saved under a name, to be brought into other games. */
@Serializable
data class PadProfile(val name: String, val layout: List<PadElement>)

@Serializable
data class StreamPrefs(
    val quality: StreamQuality = StreamQuality.BALANCED,
    val height: Int = 1080,
    val fps: Int = 60,
    /** 0 = automatic. */
    val mbps: Int = 0,
    /** "auto", "hevc" or "h264". */
    val codec: String = "auto",
    val smooth: Boolean = false,
    /** Screen at the video's own rate and decoder without spare speed: a few milliseconds for less battery. */
    val saver: Boolean = false,
    val fec: Int = 10,
    val fill: Boolean = false,
    /** Beta: the PC draws the game on a virtual monitor shaped like this screen. */
    val wide: Boolean = false,
    val audio: Boolean = true,
    val mutePc: Boolean = false,
    val pad: PadShow = PadShow.AUTO,
    val padScale: Float = 1f,
    val padAlpha: Float = 0.55f,
    /** The cat button while a physical gamepad plays; with the on-screen pad it follows [padAlpha]. */
    val menuAlpha: Float = 0.55f,
    val haptics: Boolean = true,
    val touch: TouchMode = TouchMode.TRACKPAD,
    val cursor: Float = 1f,
    /** Before [style] existed; read once to migrate. */
    val swapAB: Boolean = false,
    /** The drawings when the PC names no game; a game uses its console's or the one picked in it. */
    val style: PadStyle = PadStyle.XBOX,
    /** The on-screen pad leaves after 5 s without a touch. */
    val padAutoHide: Boolean = true,
    val games: Map<String, GamePad> = emptyMap(),
    val profiles: List<PadProfile> = emptyList(),
    /** With the PS5 look outside a game: what the PC sees. See [playStationFor]. */
    val playStation: Boolean? = null,
    /** With the on-screen pad: the right stick stays put and the finger off it is the mouse. */
    val mouseMode: Boolean = false,
    val stats: Boolean = false,
    /** Where the performance panel was dragged to, as a part of the screen; negative = its own corner. */
    val statsX: Float = -1f,
    val statsY: Float = -1f,
    val statsCompact: Boolean = false,
    /** The on-screen controls as edited; null = the layout made for the screen. */
    val layout: List<PadElement>? = null,
    /** [layout] already had its chance to receive the menu and mouse buttons. */
    val systemButtons: Boolean = false,
    /** The same for the button of the PC's overlay. */
    val overlayButton: Boolean = false,
    val discover: Boolean = true,
    /** Colour of the picture on this phone, in percent; the PC's own picture is not touched. */
    val saturation: Int = 100,
    val contrast: Int = 100,
    val gamma: Int = 100
) {
    internal val grade: ColorGrade get() = ColorGrade(saturation, contrast, gamma)

    fun styleFor(game: ShownGame?): PadStyle =
        if (game == null) style else games[game.id]?.style ?: PadStyle.ofPlatform(game.platform)

    /**
     * Whether the PC plugs the on-screen pad as a DualShock 4. Only with the PS5 look; unless said
     * otherwise, when it was picked by hand. A look that came from the console stays an Xbox pad, which
     * is what emulators are usually set up for.
     */
    fun playStationFor(game: ShownGame?): Boolean {
        if (styleFor(game) != PadStyle.PS5) return false
        val g = game?.let { games[it.id] } ?: return if (game == null) playStation ?: true else false
        return g.playStation ?: (g.style == PadStyle.PS5)
    }

    fun withPlayStation(game: ShownGame?, on: Boolean) =
        if (game == null) copy(playStation = on) else withGame(game) { it.copy(playStation = on) }

    /** The game's own controls, else the general ones; null = the layout made for the screen. */
    fun layoutFor(game: ShownGame?): List<PadElement>? = game?.let { games[it.id]?.layout } ?: layout

    /** Picked by hand: in a game it stays with that game. */
    fun withStyle(game: ShownGame?, s: PadStyle?) =
        if (game == null) copy(style = s ?: PadStyle.XBOX) else withGame(game) { it.copy(style = s) }

    fun withLayout(game: ShownGame?, l: List<PadElement>?) =
        if (game == null) copy(layout = l) else withGame(game) { it.copy(layout = l) }

    private fun withGame(game: ShownGame, change: (GamePad) -> GamePad): StreamPrefs {
        val g = change(games[game.id] ?: GamePad())
        return copy(games = if (g == GamePad()) games - game.id else games + (game.id to g))
    }

    internal fun migrated(): StreamPrefs {
        var p = this
        if (!p.systemButtons) p = p.copy(layout = p.layout?.withSystemButtons(), systemButtons = true)
        if (!p.overlayButton) p = p.copy(layout = p.layout?.withOverlayButton(), overlayButton = true)
        if (p.swapAB) p = p.copy(style = PadStyle.SWITCH, swapAB = false)
        return p
    }

    val kbps: Int get() = if (mbps > 0) mbps * 1000 else autoMbps(height, fps, codec == "h264") * 1000

    /** Whether ultrawide adds anything on this screen: it has to be wider than 16:9. */
    fun widens(w: Int, h: Int) = wide && w * 9 > h * 16

    /** With ultrawide the automatic bitrate grows with the picture, so each pixel keeps its share. */
    fun kbpsFor(w: Int, h: Int): Int =
        if (mbps == 0 && widens(w, h)) (kbps.toLong() * w * 9 / (h * 16)).toInt().coerceAtMost(MAX_MBPS * 1000) else kbps

    /** The presets write the same three values the custom screen edits. */
    fun with(q: StreamQuality, screenHeight: Int, screenHz: Int, pc: PcScreen? = null): StreamPrefs = when (q) {
        StreamQuality.MAX -> {
            val h = heights(pc).let { l -> l.lastOrNull { it <= screenHeight.coerceAtLeast(1080) } ?: l.first() }
            val f = rates(pc).let { l -> l.lastOrNull { it <= screenHz.coerceAtLeast(60) } ?: l.first() }
            copy(quality = q, height = h, fps = f, mbps = (autoMbps(h, f, codec == "h264") * 3 / 2).coerceAtMost(MAX_MBPS))
        }
        StreamQuality.BALANCED -> copy(quality = q, height = 1080, fps = 60, mbps = 0)
        StreamQuality.ECONOMY -> copy(quality = q, height = 720, fps = 60, mbps = 15)
        StreamQuality.CUSTOM -> copy(quality = q)
    }

    /**
     * What is really asked of this PC: never more than its monitor shows now. The saved choice stays,
     * so a better monitor gives it back.
     */
    fun forPc(pc: PcScreen?, screenHeight: Int, screenHz: Int): StreamPrefs {
        val p = if (quality == StreamQuality.MAX) with(quality, screenHeight, screenHz, pc) else this
        return if (pc == null) p else p.copy(height = minOf(p.height, pc.h), fps = minOf(p.fps, pc.hz))
    }

    companion object {
        val HEIGHTS = listOf(360, 480, 720, 900, 1080, 1440, 2160)
        val RATES = listOf(15, 30, 60, 90, 120)
        const val MAX_MBPS = 300

        /** 0 = automatic. Fine steps where the difference shows. */
        val BITRATES = listOf(0) + (2..10) + (15..50 step 5) + (60..150 step 10) + (175..MAX_MBPS step 25)

        /** Up to the monitor's own resolution, which is always the last one. */
        fun heights(pc: PcScreen?) = if (pc == null) HEIGHTS else HEIGHTS.filter { it < pc.h } + pc.h

        /** Up to the monitor's own rate, such as 144. */
        fun rates(pc: PcScreen?) = if (pc == null) RATES else RATES.filter { it < pc.hz } + pc.hz

        fun heightLabel(h: Int) = when (h) {
            720 -> "HD 720p"
            1080 -> "Full HD 1080p"
            1440 -> "2K 1440p"
            2160 -> "4K 2160p"
            else -> "${h}p"
        }

        fun autoMbps(height: Int, fps: Int, h264: Boolean): Int {
            val base = when {
                height <= 360 -> 8
                height <= 480 -> 12
                height <= 720 -> 30
                height <= 900 -> 45
                height <= 1080 -> 65
                height <= 1440 -> 100
                else -> 180
            }
            val rate = when {
                fps <= 15 -> 0.4f
                fps <= 30 -> 0.6f
                fps <= 60 -> 1f
                fps <= 90 -> 1.3f
                else -> 1.6f
            }
            return (base * rate * if (h264) 1.4f else 1f).toInt().coerceIn(2, MAX_MBPS)
        }
    }
}

/** Kept in one JSON value, so a new option only needs its default. */
class StreamStore private constructor(context: Context) {
    private val file: SharedPreferences = context.applicationContext.getSharedPreferences("stream", Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true; coerceInputValues = true }
    private val state = MutableStateFlow(
        (file.getString("prefs", null)?.let { runCatching { json.decodeFromString<StreamPrefs>(it) }.getOrNull() } ?: StreamPrefs()).migrated()
    )
    val prefs: StateFlow<StreamPrefs> = state.asStateFlow()

    /** The game on the stream right now; not kept. */
    val game = MutableStateFlow<ShownGame?>(null)

    private val pc = MutableStateFlow(
        file.getString("monitor", null)?.let { runCatching { json.decodeFromString<PcScreen>(it) }.getOrNull() }
    )

    /** The last PC seen; null until the first one shows up. */
    val pcScreen: StateFlow<PcScreen?> = pc.asStateFlow()

    fun sawPc(s: PcScreen?) {
        if (s == null || s == pc.value) return
        pc.value = s
        file.edit().putString("monitor", json.encodeToString(PcScreen.serializer(), s)).apply()
    }

    private val app = context.applicationContext

    private val vdd = MutableStateFlow(file.getString("vdd", "").orEmpty())

    /** The virtual monitor on the last PC seen: "none", "ours", "other", "stale" (ours, without this screen's size) or "" while unknown. */
    val driver: StateFlow<String> = vdd.asStateFlow()

    fun sawDriver(state: String) {
        if (state.isEmpty() || state == vdd.value) return
        vdd.value = state
        file.edit().putString("vdd", state).apply()
    }

    private val listOfPcs = kotlinx.serialization.builtins.ListSerializer(PairedPc.serializer())
    private val links = MutableStateFlow(
        file.getString("paired", null)?.let { runCatching { json.decodeFromString(listOfPcs, it) }.getOrNull() }.orEmpty()
    )

    /** Most recently used first. */
    val paired: StateFlow<List<PairedPc>> = links.asStateFlow()

    fun pairedPc(id: String) = links.value.find { it.id == id }

    @Synchronized
    fun keepPc(pc: PairedPc) = savePcs((listOf(pc) + links.value.filter { it.id != pc.id }).take(16))

    @Synchronized
    fun forgetPc(id: String) = savePcs(links.value.filter { it.id != id })

    private fun savePcs(all: List<PairedPc>) {
        links.value = all
        file.edit().putString("paired", json.encodeToString(listOfPcs, all)).apply()
    }

    /** The choices, within what the PC's monitor and this screen allow. */
    fun effective(): StreamPrefs = Devices.screen(app).let { state.value.forPc(pc.value, it.h, it.hz) }

    /** Random and made once: tells phones apart on the network without saying whose they are. */
    val phoneId: String = file.getString("phone", null)
        ?: randomBytes(16).hex().also { file.edit().putString("phone", it).apply() }

    fun update(change: (StreamPrefs) -> StreamPrefs) {
        state.value = change(state.value)
        file.edit().putString("prefs", json.encodeToString(StreamPrefs.serializer(), state.value)).apply()
    }

    companion object {
        @Volatile private var one: StreamStore? = null
        fun get(context: Context): StreamStore = one ?: synchronized(this) { one ?: StreamStore(context).also { one = it } }
    }
}
