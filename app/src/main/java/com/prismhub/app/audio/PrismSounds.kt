package com.prismhub.app.audio

import android.content.Context
import android.media.AudioAttributes
import android.media.SoundPool
import android.os.SystemClock
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import java.io.FileOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin
import kotlin.random.Random

/** The hub's interface sounds, in the spirit of console launchers: short, soft and tonal. */
enum class Sfx { MOVE, SELECT, BACK, SECTION, LAYOUT, OPEN, INTRO, ENTER, BURST }

/** Sound styles the user can pick in settings. */
enum class SoundTheme(val label: String, val description: String) {
    OFF("Desligado", "Sem sons"),
    MODERN("Moderno", "Tons macios com ar e ambiente: wuõn, zuãn"),
    NOTES("Notas", "Piano macio, sempre em harmonia"),
    FUN("Divertido", "Toques de vidro e sininhos"),
    RETRO("Retrô", "8 bits, como os consoles antigos")
}

/**
 * Interface sounds synthesised on the device (no third-party audio files): each one is
 * rendered once to a small WAV in the cache and played through a [SoundPool], so playing
 * costs nothing on the UI thread.
 */
object PrismSounds {
    private const val RATE = 44100
    private const val VERSION = "v9" // bump: regenerates the cached WAVs

    @Volatile private var pool: SoundPool? = null
    private var appContext: Context? = null
    private val ids = java.util.concurrent.ConcurrentHashMap<Pair<SoundTheme, Sfx>, Int>()
    private val loaded = java.util.Collections.synchronizedSet(mutableSetOf<Int>())
    private val prepared = java.util.Collections.synchronizedSet(mutableSetOf<SoundTheme>())
    private var pendingPreview: Pair<SoundTheme, Sfx>? = null
    private var lastAccentMs = 0L
    private var lastMoveMs = 0L

    @Volatile var theme: SoundTheme = SoundTheme.MODERN
        private set

    /** False until the saved theme was applied once (before that, [theme] is only the default). */
    @Volatile private var themeKnown = false

    /** Bumped whenever a sample finishes loading or the theme changes: [playWhenReady] waits on it. */
    private val readiness = MutableStateFlow(0)

    fun setTheme(t: SoundTheme) {
        theme = t
        themeKnown = true
        prepare(t)
        readiness.update { it + 1 }
    }

    /** Plays a short sample of the theme (used when picking it in settings). */
    fun preview(t: SoundTheme) {
        if (t == SoundTheme.OFF) return
        val id = ids[t to Sfx.SELECT]
        if (id != null && id in loaded) pool?.play(id, 0.6f, 0.6f, 1, 0, 1f)
        else { pendingPreview = t to Sfx.SELECT; prepare(t) }
    }

    private var users = 0

    fun init(context: Context) {
        users++
        if (pool != null) return
        appContext = context.applicationContext
        val p = SoundPool.Builder()
            .setMaxStreams(4)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_GAME)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
            )
            .build()
        p.setOnLoadCompleteListener { sp, sampleId, status ->
            if (status != 0) return@setOnLoadCompleteListener
            loaded += sampleId
            readiness.update { it + 1 }
            val pending = pendingPreview
            if (pending != null && ids[pending] == sampleId) {
                pendingPreview = null
                sp.play(sampleId, 0.6f, 0.6f, 1, 0, 1f)
            }
        }
        pool = p
        prepare(theme)
    }

    private fun prepare(t: SoundTheme) {
        if (t == SoundTheme.OFF || !prepared.add(t)) return
        val ctx = appContext ?: return
        val p = pool ?: return
        Thread {
            // The intro plays first on every launch: render and load it before the others
            (listOf(Sfx.INTRO) + Sfx.entries.filter { it != Sfx.INTRO }).forEach { sfx ->
                if (pool !== p) return@Thread // the hub closed meanwhile
                val f = File(ctx.cacheDir, "sfx_${VERSION}_${t.name.lowercase()}_${sfx.name.lowercase()}.wav")
                // Full disk, or the pool released right now: that sound stays mute, the hub goes on
                runCatching {
                    if (!f.exists() || f.length() < 100) writeWav(f, render(t, sfx))
                    ids[t to sfx] = p.load(f.absolutePath, 1)
                }.onFailure {
                    f.delete()
                    Log.w("PrismSounds", "$sfx", it)
                }
            }
        }.start()
    }

    /** Frees the sound pool once no screen uses it (the hub closed after launching a game). */
    fun release() {
        users = (users - 1).coerceAtLeast(0)
        if (users > 0) return
        val p = pool ?: return
        pool = null
        pendingPreview = null
        ids.clear()
        loaded.clear()
        prepared.clear()
        themeKnown = false
        p.release()
    }

    /** Stops a stream started by [play] (e.g. the intro when it is skipped). */
    fun stop(streamId: Int) {
        if (streamId != 0) pool?.stop(streamId)
    }

    private fun isReady(sfx: Sfx): Boolean {
        if (!themeKnown) return false
        val t = theme
        return t == SoundTheme.OFF || ids[t to sfx]?.let { it in loaded } == true
    }

    /**
     * Waits (at most [timeoutMs]) until the saved theme is known and [sfx] is loaded in it, then
     * plays it. SoundPool loads asynchronously and silently drops a play() of a sample that is
     * not loaded yet, which is what left the intro mute on cold starts and right after the saved
     * theme replaced the default one. Returns the stream id (0 when nothing played).
     */
    suspend fun playWhenReady(sfx: Sfx, timeoutMs: Long): Int {
        if (!isReady(sfx)) withTimeoutOrNull(timeoutMs) { readiness.first { isReady(sfx) } }
        return play(sfx)
    }

    /** Plays [sfx] in the current style; returns the stream id (0 when nothing played). */
    fun play(sfx: Sfx): Int {
        val t = theme
        if (t == SoundTheme.OFF) return 0
        val p = pool ?: return 0
        val id = ids[t to sfx]?.takeIf { it in loaded } ?: return 0
        val now = SystemClock.uptimeMillis()
        if (sfx == Sfx.MOVE) {
            // A section/layout change also resets the selection: let the accent sound alone
            if (now - lastAccentMs < 160 || now - lastMoveMs < 40) return 0
            lastMoveMs = now
        } else {
            lastAccentMs = now
        }
        val volume = when (sfx) {
            Sfx.MOVE -> if (t == SoundTheme.MODERN) 0.5f else 0.32f
            Sfx.SELECT -> 0.6f
            Sfx.INTRO -> 0.75f
            Sfx.ENTER -> 0.6f
            Sfx.BURST -> 0.8f
            else -> 0.45f
        }
        return p.play(id, volume, volume, 1, 0, 1f)
    }

    // ── synthesis ────────────────────────────────────────────────────────────

    private fun render(t: SoundTheme, sfx: Sfx): FloatArray = if (sfx == Sfx.BURST) burst() else when (t) {
        SoundTheme.MODERN -> renderModern(sfx)
        SoundTheme.RETRO -> renderRetro(sfx)
        SoundTheme.NOTES -> renderNotes(sfx)
        else -> renderFun(sfx)
    }

    /**
     * The sound of a game crossing from the PC: a breath in while the light gathers (0,28 s), then a deep
     * thump, a shimmer and air that fade as the wave spreads. The same in every style; the PC renders it too.
     */
    private fun burst(): FloatArray {
        val n = (1.6 * RATE).toInt()
        val hit = 0.28
        val dry = DoubleArray(n)
        var seed = 0x2545F491L
        var air = 0.0
        var rise = 0.0
        var low = 0.0
        for (i in 0 until n) {
            val t = i.toDouble() / RATE
            seed = (seed * 1103515245L + 12345L) and 0x7FFFFFFFL
            val noise = seed / 1073741823.5 - 1.0
            val u = t - hit
            if (u < 0) {
                val k = t / hit
                rise += (220.0 + 440.0 * k * k) / RATE
                air += (0.02 + 0.22 * k) * (noise - air)
                dry[i] = k * k * (sin(2 * PI * rise) * 0.22 + air * 0.35)
            } else {
                low += (52.0 + 110.0 * exp(-u / 0.06)) / RATE
                var v = sin(2 * PI * low) * exp(-u / 0.22) * 0.9
                for ((k, hz) in doubleArrayOf(880.0, 1318.5, 1760.0, 2637.0).withIndex()) {
                    val w = u - k * 0.035
                    if (w > 0) v += (sin(2 * PI * hz * w) + sin(2 * PI * hz * 1.003 * w)) *
                        (w / 0.004).coerceAtMost(1.0) * exp(-w / 0.42) * 0.07 / (1 + 0.4 * k)
                }
                air += (0.02 + 0.33 * exp(-u / 0.25)) * (noise - air)
                dry[i] = v + air * exp(-u / 0.3) * 0.45
            }
        }
        val wet = roomReverb(dry)
        val mix = DoubleArray(n) { dry[it] + wet[it] * 0.3 }
        val peak = mix.maxOf { kotlin.math.abs(it) }.coerceAtLeast(1e-6)
        return finish(mix, 0.9 / peak)
    }

    // ── Moderno: soft triangle/sine voices, slightly detuned (lush, no buzz), a low-pass
    //    that opens and closes ("wuõ", "wân"), a breath of air for "zuã" and a room
    //    reverb tail, in the spirit of modern console launchers ─────────────────────

    private class Pad(
        val notes: List<Double>,       // Hz, played together
        val glideSemis: Double = 0.0,  // pitch slide over the attack (+ up / − down)
        val attack: Double,
        val decay: Double,
        val cutFrom: Double, val cutPeak: Double, val cutTo: Double, // low-pass sweep, Hz
        val start: Double = 0.0,
        val level: Double = 1.0
    )

    private fun renderModern(sfx: Sfx): FloatArray = when (sfx) {
        Sfx.BURST -> burst()
        // Muted soft "tuõ"
        Sfx.MOVE -> modern(0.32, reverb = 0.16,
            pads = listOf(Pad(listOf(523.25, 784.0), glideSemis = -0.6, attack = 0.006, decay = 0.05,
                cutFrom = 2200.0, cutPeak = 2600.0, cutTo = 700.0, level = 0.9)),
            air = 0.0)
        // "wuõõn" opening, rising and bright
        Sfx.SELECT -> modern(1.1, reverb = 0.32,
            pads = listOf(
                Pad(listOf(220.0, 329.63, 440.0), glideSemis = 1.0, attack = 0.035, decay = 0.32,
                    cutFrom = 350.0, cutPeak = 2600.0, cutTo = 900.0),
                Pad(listOf(659.25, 880.0), attack = 0.04, decay = 0.28,
                    cutFrom = 600.0, cutPeak = 3200.0, cutTo = 1200.0, start = 0.07, level = 0.55)
            ),
            air = 0.0)
        // "wõn" descending and closing
        Sfx.BACK -> modern(0.6, reverb = 0.24,
            pads = listOf(Pad(listOf(329.63, 493.88), glideSemis = -3.0, attack = 0.02, decay = 0.13,
                cutFrom = 2000.0, cutPeak = 2200.0, cutTo = 400.0)),
            air = 0.0)
        // "zuãn": a purely tonal swoosh. It used to be band-passed white noise ("air") over a
        // weak two-note pad; peak normalisation then pushed the noise up into a loud hiss.
        // Now the swoosh is the filter sweep of a gliding chord, so it is clean.
        Sfx.SECTION -> modern(0.7, reverb = 0.26,
            pads = listOf(
                Pad(listOf(293.66, 440.0), glideSemis = 2.0, attack = 0.07, decay = 0.16,
                    cutFrom = 250.0, cutPeak = 2000.0, cutTo = 650.0),
                Pad(listOf(587.33, 880.0), glideSemis = 2.0, attack = 0.09, decay = 0.12,
                    cutFrom = 400.0, cutPeak = 2400.0, cutTo = 900.0, start = 0.02, level = 0.4)
            ),
            air = 0.0)
        // "wân": quick open
        Sfx.LAYOUT -> modern(0.6, reverb = 0.24,
            pads = listOf(Pad(listOf(392.0, 587.33), glideSemis = 0.7, attack = 0.025, decay = 0.13,
                cutFrom = 400.0, cutPeak = 2600.0, cutTo = 800.0)),
            air = 0.0)
        // Boot: a low swell that blooms into "wuõõn" as the P ignites (0.2 s), a shimmer
        // under the light sweep and a soft chord as the phrase appears (1.2 s)
        Sfx.INTRO -> modern(2.6, reverb = 0.34,
            pads = listOf(
                Pad(listOf(130.81, 196.0), attack = 0.2, decay = 0.5,
                    cutFrom = 180.0, cutPeak = 1100.0, cutTo = 450.0, start = 0.04, level = 0.75),
                Pad(listOf(261.63, 392.0, 523.25), glideSemis = 1.0, attack = 0.05, decay = 0.6,
                    cutFrom = 300.0, cutPeak = 2800.0, cutTo = 850.0, start = 0.21),
                Pad(listOf(659.25, 987.77), attack = 0.3, decay = 0.5,
                    cutFrom = 500.0, cutPeak = 2300.0, cutTo = 1100.0, start = 0.62, level = 0.45),
                Pad(listOf(523.25, 783.99, 1046.5), glideSemis = 0.5, attack = 0.05, decay = 0.5,
                    cutFrom = 600.0, cutPeak = 3000.0, cutTo = 1200.0, start = 1.21, level = 0.6)
            ),
            air = 0.25, airFrom = 250.0, airTo = 1400.0)
        // Entering: rising "zuããn" with the portal
        Sfx.ENTER -> modern(1.4, reverb = 0.32,
            pads = listOf(Pad(listOf(196.0, 293.66, 392.0), glideSemis = 2.0, attack = 0.2, decay = 0.35,
                cutFrom = 250.0, cutPeak = 3000.0, cutTo = 1000.0)),
            air = 0.4, airFrom = 300.0, airTo = 1800.0)
        // Gentle swell for menus
        Sfx.OPEN -> modern(0.8, reverb = 0.3,
            pads = listOf(Pad(listOf(261.63, 392.0, 523.25), glideSemis = 0.5, attack = 0.06, decay = 0.2,
                cutFrom = 300.0, cutPeak = 2000.0, cutTo = 800.0)),
            air = 0.0)
    }

    private fun modern(
        seconds: Double, reverb: Double, pads: List<Pad>,
        air: Double, airFrom: Double = 1000.0, airTo: Double = 1000.0
    ): FloatArray {
        val n = (seconds * RATE).toInt()
        val dry = DoubleArray(n)
        val detune = doubleArrayOf(-0.07, 0.0, 0.065) // semitones: 3 voices per note
        for (pad in pads) {
            for (note in pad.notes) for (d in detune) {
                var phase = Random((note * 100 + d * 1000).toInt()).nextDouble()
                var lp1 = 0.0; var lp2 = 0.0
                for (i in 0 until n) {
                    val t = i.toDouble() / RATE - pad.start
                    if (t < 0) continue
                    val a = (t / pad.attack).coerceAtMost(1.0)
                    val glide = pad.glideSemis * (1 - (1 - a) * (1 - a))
                    val hz = note * Math.pow(2.0, (d + glide - pad.glideSemis) / 12.0)
                    phase += hz / RATE
                    phase -= kotlin.math.floor(phase)
                    // Triangle + sine: only soft odd harmonics
                    val tri = 1 - 4 * kotlin.math.abs(phase - 0.5)
                    val src = tri * 0.6 + sin(2 * PI * phase) * 0.4
                    // Filter envelope: opens over the attack, then settles
                    val cut = if (t < pad.attack) pad.cutFrom + (pad.cutPeak - pad.cutFrom) * a
                        else pad.cutTo + (pad.cutPeak - pad.cutTo) * exp(-(t - pad.attack) / (pad.decay * 0.8))
                    val g = 1 - exp(-2 * PI * cut / RATE)
                    lp1 += g * (src - lp1); lp2 += g * (lp1 - lp2) // 12 dB/oct, smooth
                    dry[i] += lp2 * envSoft(t, pad.attack, pad.decay) * pad.level / (pad.notes.size * 3)
                }
            }
        }
        if (air > 0) {
            val rnd = Random(29)
            val bp = Biquad()
            var airLp = 0.0
            for (i in 0 until n) {
                val k = (i.toDouble() / n).coerceIn(0.0, 1.0)
                bp.bandpass(airFrom * Math.pow(airTo / airFrom, k), 1.2)
                val swell = sin(PI * (k * 1.6).coerceAtMost(1.0))
                airLp += 0.2 * (bp.process(rnd.nextDouble() * 2 - 1) - airLp)
                dry[i] += airLp * swell * air * 0.6
            }
        }
        val wet = roomReverb(dry)
        val mix = DoubleArray(n) { dry[it] + wet[it] * reverb }
        val peak = mix.maxOf { kotlin.math.abs(it) }.coerceAtLeast(1e-6)
        return finish(mix, 0.9 / peak)
    }

    /** Raised-cosine attack ("w" onset) then exponential release. */
    private fun envSoft(t: Double, attack: Double, decay: Double): Double = when {
        t < 0 -> 0.0
        t < attack -> 0.5 - 0.5 * kotlin.math.cos(PI * t / attack)
        else -> exp(-(t - attack) / decay)
    }

    /** Small Schroeder room: 4 damped combs in parallel, 2 all-passes in series. */
    private fun roomReverb(x: DoubleArray): DoubleArray {
        val combs = intArrayOf(1116, 1188, 1277, 1356)
        val out = DoubleArray(x.size)
        for (len in combs) {
            val buf = DoubleArray(len); var idx = 0; var damp = 0.0
            for (i in x.indices) {
                val y = buf[idx]
                damp = y * 0.6 + damp * 0.4
                buf[idx] = x[i] + damp * 0.78
                idx = (idx + 1) % len
                out[i] += y / combs.size
            }
        }
        for (len in intArrayOf(556, 441)) {
            val buf = DoubleArray(len); var idx = 0
            for (i in out.indices) {
                val b = buf[idx]
                val y = -out[i] + b
                buf[idx] = out[i] + b * 0.5
                idx = (idx + 1) % len
                out[i] = y
            }
        }
        return out
    }

    /** RBJ band-pass biquad whose centre can move every sample. */
    private class Biquad {
        private var b0 = 0.0; private var b2 = 0.0; private var a1 = 0.0; private var a2 = 0.0
        private var x1 = 0.0; private var x2 = 0.0; private var y1 = 0.0; private var y2 = 0.0
        fun bandpass(hz: Double, q: Double) {
            val w = 2 * PI * hz / RATE
            val alpha = sin(w) / (2 * q)
            val a0 = 1 + alpha
            b0 = alpha / a0; b2 = -alpha / a0
            a1 = -2 * kotlin.math.cos(w) / a0; a2 = (1 - alpha) / a0
        }
        fun process(x: Double): Double {
            val y = b0 * x + b2 * x2 - a1 * y1 - a2 * y2
            x2 = x1; x1 = x; y2 = y1; y1 = y
            return y
        }
    }

    // ── Notas: soft piano. Each note is additive partials with a touch of string
    //    stiffness, higher partials dying first, two strings per note a hair apart
    //    (the slow shimmer of a real piano), a felt hammer and the room reverb.
    //    Everything sits in C major, so sounds always agree with each other. ─────

    private fun renderNotes(sfx: Sfx): FloatArray = when (sfx) {
        Sfx.BURST -> burst()
        Sfx.MOVE -> piano(0.7, listOf(784.0 to 0.0), velocity = 0.35, level = 0.75)            // G5
        Sfx.SELECT -> piano(1.6, listOf(523.25 to 0.0, 659.25 to 0.045, 783.99 to 0.09, 1046.5 to 0.135), velocity = 0.6)
        Sfx.BACK -> piano(1.0, listOf(783.99 to 0.0, 659.25 to 0.09), velocity = 0.45)        // G5 → E5
        Sfx.SECTION -> piano(1.3, listOf(440.0 to 0.0, 523.25 to 0.03, 659.25 to 0.06), velocity = 0.5) // Am
        Sfx.LAYOUT -> piano(1.0, listOf(659.25 to 0.0, 880.0 to 0.07), velocity = 0.45)      // E5 → A5
        Sfx.OPEN -> piano(1.2, listOf(523.25 to 0.0, 783.99 to 0.0), velocity = 0.45)        // C5 + G5
        // Low C as the P ignites, an arpeggio climbing with the word, a full chord with the button
        Sfx.INTRO -> piano(3.0, listOf(
            130.81 to 0.21, 261.63 to 0.21,
            392.0 to 0.38, 523.25 to 0.47, 659.25 to 0.56, 783.99 to 0.66, 987.77 to 0.77,
            261.63 to 1.21, 523.25 to 1.23, 659.25 to 1.27, 783.99 to 1.31, 1046.5 to 1.35
        ), velocity = 0.5)
        Sfx.ENTER -> piano(1.8, listOf(523.25 to 0.0, 659.25 to 0.03, 783.99 to 0.06, 1046.5 to 0.09, 1318.5 to 0.12), velocity = 0.55)
    }

    private fun piano(seconds: Double, notes: List<Pair<Double, Double>>, velocity: Double, level: Double = 1.0): FloatArray {
        val n = (seconds * RATE).toInt()
        val dry = DoubleArray(n)
        val stiffness = 0.00035
        for ((hz, start) in notes) {
            val s0 = (start * RATE).toInt()
            val sustain = 1.1 * Math.sqrt(440.0 / hz) // lower notes ring longer
            for (k in 1..9) {
                val fk = k * hz * Math.sqrt(1 + stiffness * k * k)
                if (fk > 9000) break
                // Soft touch: upper partials are quieter and fade faster
                val amp = Math.pow(k.toDouble(), -1.7) * exp(-(k - 1) * (1 - velocity) * 0.45)
                val tau = sustain / (1 + 0.45 * (k - 1))
                for (string in 0..1) {
                    val f = fk * (if (string == 0) 1.0 else 1.0006)
                    val ph0 = (k * 0.37 + string * 0.21)
                    val end = minOf(n, s0 + (tau * 9.2 * RATE).toInt()) // stop once below -80 dB
                    for (i in s0 until end) {
                        val t = (i - s0).toDouble() / RATE
                        val attack = (t / 0.004).coerceAtMost(1.0)
                        dry[i] += sin(2 * PI * (f * t + ph0)) * amp * attack * exp(-t / tau) * 0.5
                    }
                }
            }
            // Felt hammer: a few ms of muffled noise
            val rnd = Random((hz * 10).toInt())
            var lp = 0.0
            for (i in s0 until minOf(n, s0 + (0.012 * RATE).toInt())) {
                val t = (i - s0).toDouble() / RATE
                lp += 0.15 * ((rnd.nextDouble() * 2 - 1) - lp)
                dry[i] += lp * exp(-t / 0.003) * 0.25 * velocity
            }
        }
        val wet = roomReverb(dry)
        val mix = DoubleArray(n) { dry[it] + wet[it] * 0.22 }
        val peak = mix.maxOf { kotlin.math.abs(it) }.coerceAtLeast(1e-6)
        return finish(mix, 0.9 * level / peak)
    }

    // ── Retrô: 25 % pulse waves, stepped arpeggios ──────────────────────────────

    private fun renderRetro(sfx: Sfx): FloatArray = when (sfx) {
        Sfx.BURST -> burst()
        Sfx.MOVE -> chiptune(listOf(1760.0 to 0.03), volume = 0.5)
        Sfx.SELECT -> chiptune(listOf(1046.5 to 0.05, 1318.5 to 0.05, 1568.0 to 0.05, 2093.0 to 0.12))
        Sfx.BACK -> chiptune(listOf(784.0 to 0.05, 523.25 to 0.08))
        Sfx.SECTION -> chiptune((0 until 8).map { 523.25 * Math.pow(2.0, it / 8.0) to 0.018 })
        Sfx.LAYOUT -> chiptune(listOf(659.25 to 0.045, 987.77 to 0.07))
        Sfx.OPEN -> chiptune(listOf(783.99 to 0.04, 1046.5 to 0.04, 1318.5 to 0.08))
        Sfx.INTRO -> chiptune(listOf(
            0.0 to 0.21, 523.25 to 0.09, 659.25 to 0.09, 783.99 to 0.09, 1046.5 to 0.35,
            0.0 to 0.37, 783.99 to 0.07, 1046.5 to 0.07, 1568.0 to 0.25
        ))
        Sfx.ENTER -> chiptune((0 until 12).map { 392.0 * Math.pow(2.0, it / 6.0) to 0.03 })
    }

    private fun chiptune(notes: List<Pair<Double, Double>>, volume: Double = 0.6): FloatArray {
        val total = notes.sumOf { it.second } + 0.02
        val starts = notes.runningFold(0.0) { acc, n -> acc + n.second }
        return buffer(total) { t ->
            val idx = starts.indexOfLast { it <= t }.coerceAtMost(notes.size - 1)
            val (hz, len) = notes[idx]
            val local = t - starts[idx]
            if (local > len || hz <= 0.0) 0.0 else {
                val ph = (t * hz) % 1.0
                val square = if (ph < 0.25) 1.0 else -1.0
                // Stepped volume like a 4-bit envelope
                val stepEnv = kotlin.math.floor((1 - local / len * 0.6) * 8) / 8
                square * stepEnv * volume
            }
        }
    }

    // ── Divertido ───────────────────────────────────────────────────────────────

    private fun renderFun(sfx: Sfx): FloatArray = when (sfx) {
        Sfx.BURST -> burst()
        // Soft glassy tick
        Sfx.MOVE -> buffer(0.045) { t -> env(t, 0.0015, 0.009) * (tone(t, 2093.0) * 0.7 + tone(t, 3136.0) * 0.3) }
        // Rising two-note confirm chime (E6 → B6)
        Sfx.SELECT -> buffer(0.42) { t ->
            env(t, 0.003, 0.09) * bell(t, 1318.5) * 0.8 + env(t - 0.075, 0.003, 0.14) * bell(t - 0.075, 1975.5)
        }
        // Short descending note
        Sfx.BACK -> buffer(0.16) { t -> env(t, 0.002, 0.045) * tone(t, 1046.5 - 320.0 * (t / 0.16)) }
        // Airy swish with a soft tonal tail
        Sfx.SECTION -> {
            val rnd = Random(7)
            var lp = 0.0
            buffer(0.22) { t ->
                // Dark, quiet noise (low cutoff) so the swish never turns into hiss
                val cutoff = 0.01 + 0.04 * (t / 0.22)
                lp += cutoff * ((rnd.nextDouble() * 2 - 1) - lp)
                val swell = sin(PI * (t / 0.22).coerceIn(0.0, 1.0))
                lp * swell * 0.8 + env(t - 0.05, 0.004, 0.07) * tone(t, 1567.98) * 0.4
            }
        }
        // Rounded "pop" that rises
        Sfx.LAYOUT -> buffer(0.14) { t -> env(t, 0.002, 0.035) * tone(t, 660.0 + 900.0 * (t / 0.14)) * 0.9 }
        // Light two-tone opening
        Sfx.OPEN -> buffer(0.26) { t ->
            env(t, 0.004, 0.06) * tone(t, 880.0) * 0.6 + env(t - 0.05, 0.004, 0.08) * tone(t - 0.05, 1318.5) * 0.6
        }
        // Sparkles rising with the word, a bright chime with the button
        Sfx.INTRO -> chimes(2.6, listOf(
            1046.5 to 0.21, 1318.5 to 0.41, 1568.0 to 0.53, 2093.0 to 0.66, 2637.0 to 0.78,
            1568.0 to 1.21, 2093.0 to 1.29, 2637.0 to 1.37
        ))
        Sfx.ENTER -> chimes(1.0, listOf(1318.5 to 0.0, 1568.0 to 0.05, 2093.0 to 0.1, 2637.0 to 0.15, 3136.0 to 0.2))
    }

    /** Scales a rendered signal sample by sample (no time→index round trip) with a click-free tail. */
    private fun finish(x: DoubleArray, gain: Double): FloatArray {
        val fadeOutN = RATE * 0.004
        val fadeInN = RATE * 0.002
        return FloatArray(x.size) { i ->
            val fade = (i / fadeInN).coerceAtMost(1.0) * ((x.size - i) / fadeOutN).coerceAtMost(1.0)
            (x[i] * gain * fade).toFloat()
        }
    }

    private fun chimes(seconds: Double, notes: List<Pair<Double, Double>>): FloatArray =
        buffer(seconds) { t -> notes.sumOf { (hz, at) -> env(t - at, 0.003, 0.18) * bell(t - at, hz) } * 0.45 }

    private inline fun buffer(seconds: Double, f: (Double) -> Double): FloatArray {
        val n = (seconds * RATE).toInt()
        val out = FloatArray(n)
        for (i in 0 until n) {
            // click-free start and ending
            val fade = (i / (RATE * 0.002)).coerceAtMost(1.0) * ((n - i) / (RATE * 0.004)).coerceAtMost(1.0)
            out[i] = (f(i.toDouble() / RATE) * fade).toFloat()
        }
        return out
    }

    /** Fast attack, exponential decay; silent before 0. */
    private fun env(t: Double, attack: Double, decay: Double): Double = when {
        t < 0 -> 0.0
        t < attack -> t / attack
        else -> exp(-(t - attack) / decay)
    }

    private fun tone(t: Double, hz: Double): Double = if (t < 0) 0.0 else sin(2 * PI * hz * t)

    private fun bell(t: Double, hz: Double): Double =
        if (t < 0) 0.0 else sin(2 * PI * hz * t) * 0.75 + sin(2 * PI * hz * 2.0 * t) * 0.18 + sin(2 * PI * hz * 3.01 * t) * 0.07

    private fun writeWav(file: File, samples: FloatArray) {
        val data = ByteBuffer.allocate(samples.size * 2).order(ByteOrder.LITTLE_ENDIAN)
        samples.forEach { data.putShort((it.coerceIn(-1f, 1f) * 32767 * 0.9f).toInt().toShort()) }
        val header = ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN).apply {
            put("RIFF".toByteArray()); putInt(36 + data.capacity()); put("WAVE".toByteArray())
            put("fmt ".toByteArray()); putInt(16); putShort(1); putShort(1)
            putInt(RATE); putInt(RATE * 2); putShort(2); putShort(16)
            put("data".toByteArray()); putInt(data.capacity())
        }
        runCatching {
            FileOutputStream(file).use { it.write(header.array()); it.write(data.array()) }
        }
    }
}
