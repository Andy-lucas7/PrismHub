package com.prismhub.app.audio

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.pow
import kotlin.math.sin

/**
 * Intro easter egg: a live "saber" hum that follows the finger or the stick.
 * Soft detuned voices (D3 · A3 · D4) through a low-pass and two vowel formants, so a
 * swing to the left sounds "won", the centre "wan" and the right "wen". Moving faster
 * makes it louder and brighter; pushing up raises the pitch. Synthesised in real time
 * on its own thread and written to a streaming [AudioTrack].
 */
object SaberHum {
    private const val RATE = 44100
    private const val BLOCK = 256

    @Volatile private var running = false
    @Volatile private var targetGain = 0.0
    @Volatile private var targetVowel = 0.0 // -1 "o" · 0 "a" · +1 "e"
    @Volatile private var targetPitch = 0.0 // -1..1 → ±4 semitones

    fun start() {
        if (running || PrismSounds.theme == SoundTheme.OFF) return
        running = true
        Thread(::loop, "SaberHum").apply { priority = Thread.MAX_PRIORITY }.start()
    }

    fun stop() {
        running = false
    }

    /** [gain] 0..1, [vowel] -1..1 (left to right), [pitch] -1..1 (down to up). */
    fun update(gain: Float, vowel: Float, pitch: Float) {
        targetGain = gain.toDouble().coerceIn(0.0, 1.0)
        targetVowel = vowel.toDouble().coerceIn(-1.0, 1.0)
        targetPitch = pitch.toDouble().coerceIn(-1.0, 1.0)
    }

    private fun loop() {
        val minBuf = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val track = runCatching {
            AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build()
                )
                .setAudioFormat(
                    AudioFormat.Builder()
                        .setSampleRate(RATE)
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                        .build()
                )
                .setBufferSizeInBytes(maxOf(minBuf, BLOCK * 2 * 4))
                .setTransferMode(AudioTrack.MODE_STREAM)
                .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                .build()
        }.getOrNull() ?: run { running = false; return }

        val notes = doubleArrayOf(146.83, 220.0, 293.66)
        val detune = doubleArrayOf(-0.08, 0.0, 0.07)
        val phases = DoubleArray(notes.size * detune.size) { it * 0.13 }
        var g = 0.0; var v = 0.0; var p = 0.0
        var lp1 = 0.0; var lp2 = 0.0
        val f1 = Formant(); val f2 = Formant()
        var t = 0.0
        val buf = ShortArray(BLOCK)

        track.play()
        try {
            while (running || g > 0.0005) {
                val tg = if (running) targetGain else 0.0
                val tv = targetVowel
                val tp = targetPitch
                // Formants follow the vowel once per block (cheap and smooth enough)
                val vow = v
                val fo1 = if (vow < 0) lerp(700.0, 450.0, -vow) else lerp(700.0, 500.0, vow)
                val fo2 = if (vow < 0) lerp(1200.0, 820.0, -vow) else lerp(1200.0, 1900.0, vow)
                f1.set(fo1, 3.5); f2.set(fo2, 5.0)
                for (i in 0 until BLOCK) {
                    g += (tg - g) * (if (tg > g) 0.0016 else 0.00018)
                    v += (tv - v) * 0.0009
                    p += (tp - p) * 0.0009
                    val vibrato = 1 + 0.0045 * sin(2 * PI * 5.2 * t)
                    val mul = 2.0.pow(p * 4.0 / 12.0) * vibrato
                    var src = 0.0
                    var k = 0
                    for (n in notes) for (d in detune) {
                        val hz = n * mul * 2.0.pow(d / 12.0)
                        phases[k] += hz / RATE
                        phases[k] -= floor(phases[k])
                        val ph = phases[k]
                        src += (1 - 4 * abs(ph - 0.5)) * 0.55 + sin(2 * PI * ph) * 0.45
                        k++
                    }
                    src /= phases.size
                    val cut = 280.0 + 2300.0 * g
                    val a = 1 - exp(-2 * PI * cut / RATE)
                    lp1 += a * (src - lp1); lp2 += a * (lp1 - lp2)
                    val y = lp2 * 0.75 + f1.process(src) * 0.55 + f2.process(src) * 0.35 * g
                    buf[i] = (y * g * 0.9 * 32767).coerceIn(-32767.0, 32767.0).toInt().toShort()
                    t += 1.0 / RATE
                }
                track.write(buf, 0, BLOCK)
            }
        } finally {
            runCatching { track.stop() }
            track.release()
        }
    }

    private fun lerp(a: Double, b: Double, k: Double) = a + (b - a) * k

    /** RBJ band-pass biquad. */
    private class Formant {
        private var b0 = 0.0; private var b2 = 0.0; private var a1 = 0.0; private var a2 = 0.0
        private var x1 = 0.0; private var x2 = 0.0; private var y1 = 0.0; private var y2 = 0.0
        fun set(hz: Double, q: Double) {
            val w = 2 * PI * hz / RATE
            val alpha = sin(w) / (2 * q)
            val a0 = 1 + alpha
            b0 = alpha / a0; b2 = -alpha / a0
            a1 = -2 * cos(w) / a0; a2 = (1 - alpha) / a0
        }
        fun process(x: Double): Double {
            val y = b0 * x + b2 * x2 - a1 * y1 - a2 * y2
            x2 = x1; x1 = x; y2 = y1; y1 = y
            return y
        }
    }
}
