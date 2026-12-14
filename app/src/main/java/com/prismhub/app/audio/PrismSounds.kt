package com.prismhub.app.audio

import android.content.Context
import android.media.AudioAttributes
import android.media.SoundPool
import android.os.SystemClock
import java.io.File
import java.io.FileOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin
import kotlin.random.Random

/** The hub's interface sounds, in the spirit of console launchers: short, soft and tonal. */
enum class Sfx { MOVE, SELECT, BACK, SECTION, LAYOUT, OPEN }

/** Sound styles the user can pick in settings. */
enum class SoundTheme(val label: String, val description: String) {
    OFF("Desligado", "Sem sons"),
    MODERN("Moderno", "Tons graves e macios, como uma vogal: wuon, wân"),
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
    private const val VERSION = "v2"

    private var pool: SoundPool? = null
    private var appContext: Context? = null
    private val ids = java.util.concurrent.ConcurrentHashMap<Pair<SoundTheme, Sfx>, Int>()
    private val loaded = java.util.Collections.synchronizedSet(mutableSetOf<Int>())
    private val prepared = java.util.Collections.synchronizedSet(mutableSetOf<SoundTheme>())
    private var pendingPreview: Pair<SoundTheme, Sfx>? = null
    private var lastAccentMs = 0L
    private var lastMoveMs = 0L

    @Volatile var theme: SoundTheme = SoundTheme.MODERN
        private set

    fun setTheme(t: SoundTheme) {
        theme = t
        prepare(t)
    }

    /** Plays a short sample of the theme (used when picking it in settings). */
    fun preview(t: SoundTheme) {
        if (t == SoundTheme.OFF) return
        val id = ids[t to Sfx.SELECT]
        if (id != null && id in loaded) pool?.play(id, 0.6f, 0.6f, 1, 0, 1f)
        else { pendingPreview = t to Sfx.SELECT; prepare(t) }
    }

    fun init(context: Context) {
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
            Sfx.entries.forEach { sfx ->
                val f = File(ctx.cacheDir, "sfx_${VERSION}_${t.name.lowercase()}_${sfx.name.lowercase()}.wav")
                if (!f.exists() || f.length() < 100) writeWav(f, render(t, sfx))
                ids[t to sfx] = p.load(f.absolutePath, 1)
            }
        }.start()
    }

    fun play(sfx: Sfx) {
        val t = theme
        if (t == SoundTheme.OFF) return
        val p = pool ?: return
        val id = ids[t to sfx]?.takeIf { it in loaded } ?: return
        val now = SystemClock.uptimeMillis()
        if (sfx == Sfx.MOVE) {
            // A section/layout change also resets the selection: let the accent sound alone
            if (now - lastAccentMs < 160 || now - lastMoveMs < 40) return
            lastMoveMs = now
        } else {
            lastAccentMs = now
        }
        val volume = when (sfx) {
            Sfx.MOVE -> if (t == SoundTheme.MODERN) 0.5f else 0.32f
            Sfx.SELECT -> 0.6f
            else -> 0.45f
        }
        p.play(id, volume, volume, 1, 0, 1f)
    }

    // ── synthesis ────────────────────────────────────────────────────────────

    private fun render(t: SoundTheme, sfx: Sfx): FloatArray = when (t) {
        SoundTheme.MODERN -> renderModern(sfx)
        SoundTheme.RETRO -> renderRetro(sfx)
        else -> renderFun(sfx)
    }

    // ── Moderno: a harmonic-rich voice through two moving formant filters, so each
    //    sound is a soft vowel ("wuon", "wân") instead of a bell ────────────────────

    private class Voice(val f0From: Double, val f0To: Double, val vowelFrom: Vowel, val vowelTo: Vowel)
    private class Vowel(val f1: Double, val f2: Double)
    private val U = Vowel(320.0, 800.0)
    private val O = Vowel(480.0, 900.0)
    private val A = Vowel(720.0, 1150.0)

    private fun renderModern(sfx: Sfx): FloatArray = when (sfx) {
        Sfx.MOVE -> vowel(0.16, attack = 0.012, decay = 0.045, gain = 1.0,
            Voice(311.0, 300.0, U, O))
        Sfx.SELECT -> vowel(0.6, attack = 0.02, decay = 0.17, gain = 0.9,
            Voice(220.0, 262.0, U, A), Voice(330.0, 392.0, U, A), delay2 = 0.06)
        Sfx.BACK -> vowel(0.3, attack = 0.012, decay = 0.08, gain = 1.0,
            Voice(294.0, 233.0, A, U))
        Sfx.SECTION -> {
            val v = vowel(0.36, attack = 0.03, decay = 0.1, gain = 0.85, Voice(196.0, 247.0, U, A))
            val rnd = Random(11)
            var lp = 0.0
            FloatArray(v.size) { i ->
                val t = i.toDouble() / RATE
                val c = 0.02 + 0.10 * sin(PI * (t / 0.36).coerceIn(0.0, 1.0))
                lp += c * ((rnd.nextDouble() * 2 - 1) - lp)
                (v[i] + lp * sin(PI * (t / 0.36).coerceIn(0.0, 1.0)) * 0.5).toFloat()
            }
        }
        Sfx.LAYOUT -> vowel(0.26, attack = 0.015, decay = 0.07, gain = 1.0,
            Voice(262.0, 330.0, O, A))
        Sfx.OPEN -> vowel(0.42, attack = 0.02, decay = 0.11, gain = 0.9,
            Voice(247.0, 262.0, U, A), Voice(370.0, 392.0, U, O), delay2 = 0.035)
    }

    private fun vowel(
        seconds: Double, attack: Double, decay: Double, gain: Double,
        v1: Voice, v2: Voice? = null, delay2: Double = 0.0
    ): FloatArray {
        val n = (seconds * RATE).toInt()
        val out = DoubleArray(n)
        listOfNotNull(v1 to 0.0, v2?.let { it to delay2 }).forEach { (v, delay) ->
            var phase = 0.0
            val f1 = Biquad(); val f2 = Biquad()
            for (i in 0 until n) {
                val t = i.toDouble() / RATE - delay
                if (t < 0) continue
                val k = (t / (seconds - delay)).coerceIn(0.0, 1.0)
                val glide = 1 - (1 - k) * (1 - k) // ease-out
                val f0 = v.f0From + (v.f0To - v.f0From) * glide
                phase += f0 / RATE
                phase -= kotlin.math.floor(phase)
                val saw = 2 * phase - 1
                val sub = sin(2 * PI * phase)
                f1.bandpass(v.vowelFrom.f1 + (v.vowelTo.f1 - v.vowelFrom.f1) * glide, 4.0)
                f2.bandpass(v.vowelFrom.f2 + (v.vowelTo.f2 - v.vowelFrom.f2) * glide, 6.0)
                val voiced = f1.process(saw) * 1.0 + f2.process(saw) * 0.55 + sub * 0.35
                out[i] += voiced * env(t, attack, decay) * (if (delay > 0) 0.7 else 1.0)
            }
        }
        val peak = out.maxOf { kotlin.math.abs(it) }.coerceAtLeast(1e-6)
        return buffer(seconds) { t -> out[(t * RATE).toInt().coerceAtMost(n - 1)] / peak * gain }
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

    // ── Retrô: 25 % pulse waves, stepped arpeggios ──────────────────────────────

    private fun renderRetro(sfx: Sfx): FloatArray = when (sfx) {
        Sfx.MOVE -> chiptune(listOf(1760.0 to 0.03), volume = 0.5)
        Sfx.SELECT -> chiptune(listOf(1046.5 to 0.05, 1318.5 to 0.05, 1568.0 to 0.05, 2093.0 to 0.12))
        Sfx.BACK -> chiptune(listOf(784.0 to 0.05, 523.25 to 0.08))
        Sfx.SECTION -> chiptune((0 until 8).map { 523.25 * Math.pow(2.0, it / 8.0) to 0.018 })
        Sfx.LAYOUT -> chiptune(listOf(659.25 to 0.045, 987.77 to 0.07))
        Sfx.OPEN -> chiptune(listOf(783.99 to 0.04, 1046.5 to 0.04, 1318.5 to 0.08))
    }

    private fun chiptune(notes: List<Pair<Double, Double>>, volume: Double = 0.6): FloatArray {
        val total = notes.sumOf { it.second } + 0.02
        val starts = notes.runningFold(0.0) { acc, n -> acc + n.second }
        return buffer(total) { t ->
            val idx = starts.indexOfLast { it <= t }.coerceAtMost(notes.size - 1)
            val (hz, len) = notes[idx]
            val local = t - starts[idx]
            if (local > len) 0.0 else {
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
                val cutoff = 0.04 + 0.22 * (t / 0.22)
                lp += cutoff * ((rnd.nextDouble() * 2 - 1) - lp)
                val swell = sin(PI * (t / 0.22).coerceIn(0.0, 1.0))
                lp * swell * 0.9 + env(t - 0.05, 0.004, 0.07) * tone(t, 1567.98) * 0.35
            }
        }
        // Rounded "pop" that rises
        Sfx.LAYOUT -> buffer(0.14) { t -> env(t, 0.002, 0.035) * tone(t, 660.0 + 900.0 * (t / 0.14)) * 0.9 }
        // Light two-tone opening
        Sfx.OPEN -> buffer(0.26) { t ->
            env(t, 0.004, 0.06) * tone(t, 880.0) * 0.6 + env(t - 0.05, 0.004, 0.08) * tone(t - 0.05, 1318.5) * 0.6
        }
    }

    private inline fun buffer(seconds: Double, f: (Double) -> Double): FloatArray {
        val n = (seconds * RATE).toInt()
        val out = FloatArray(n)
        for (i in 0 until n) {
            val fade = ((n - i) / (RATE * 0.004)).coerceAtMost(1.0) // click-free ending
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
