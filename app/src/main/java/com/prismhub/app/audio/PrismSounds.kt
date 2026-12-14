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

/**
 * Interface sounds synthesised on the device (no third-party audio files): each one is
 * rendered once to a small WAV in the cache and played through a [SoundPool], so playing
 * costs nothing on the UI thread.
 */
object PrismSounds {
    private const val RATE = 44100
    private const val VERSION = "v1"

    private var pool: SoundPool? = null
    private val ids = mutableMapOf<Sfx, Int>()
    private var lastAccentMs = 0L
    private var lastMoveMs = 0L

    @Volatile var enabled: Boolean = true

    fun init(context: Context) {
        if (pool != null) return
        val p = SoundPool.Builder()
            .setMaxStreams(4)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_GAME)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
            )
            .build()
        pool = p
        Thread {
            Sfx.entries.forEach { sfx ->
                val f = File(context.cacheDir, "sfx_${VERSION}_${sfx.name.lowercase()}.wav")
                if (!f.exists() || f.length() < 100) writeWav(f, render(sfx))
                ids[sfx] = p.load(f.absolutePath, 1)
            }
        }.start()
    }

    fun play(sfx: Sfx) {
        if (!enabled) return
        val p = pool ?: return
        val id = ids[sfx] ?: return
        val now = SystemClock.uptimeMillis()
        if (sfx == Sfx.MOVE) {
            // A section/layout change also resets the selection: let the accent sound alone
            if (now - lastAccentMs < 160 || now - lastMoveMs < 40) return
            lastMoveMs = now
        } else {
            lastAccentMs = now
        }
        val volume = when (sfx) {
            Sfx.MOVE -> 0.32f
            Sfx.SELECT -> 0.55f
            else -> 0.42f
        }
        p.play(id, volume, volume, 1, 0, 1f)
    }

    // ── synthesis ────────────────────────────────────────────────────────────

    private fun render(sfx: Sfx): FloatArray = when (sfx) {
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
