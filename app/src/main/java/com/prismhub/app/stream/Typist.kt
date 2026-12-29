package com.prismhub.app.stream

import android.view.View

/**
 * What the phone's keyboard writes, typed on the PC as a plugged keyboard would: one key at a time, held
 * long enough for a game to see it. What has no key (accents, symbols, emoji) goes as text.
 */
internal class Typist(private val view: View, private val out: CommandQueue) {
    private val steps = ArrayDeque<() -> Unit>()
    private var running = false

    private val next = object : Runnable {
        override fun run() {
            val step = steps.removeFirstOrNull()
            if (step == null) {
                running = false
                return
            }
            step()
            view.postDelayed(this, HOLD_MS)
        }
    }

    fun tap(code: Int, shift: Boolean = false) {
        steps.add {
            if (shift) out.key(SHIFT, true)
            out.key(code, true)
        }
        steps.add {
            out.key(code, false)
            if (shift) out.key(SHIFT, false)
        }
        start()
    }

    /** A key held by the finger, in line with what is still being typed. */
    fun hold(code: Int, down: Boolean) {
        steps.add { out.key(code, down) }
        start()
    }

    fun type(text: String) {
        val other = StringBuilder()
        fun flush() {
            if (other.isEmpty()) return
            val t = other.toString()
            other.clear()
            steps.add { out.text(t) }
        }
        for (c in text) {
            val code = codeOf(c)
            if (code == null) {
                other.append(c)
            } else {
                flush()
                tap(code, c in 'A'..'Z')
            }
        }
        flush()
        start()
    }

    private fun start() {
        if (running || steps.isEmpty()) return
        running = true
        view.post(next)
    }

    private fun codeOf(c: Char): Int? = when (c) {
        in 'a'..'z', in 'A'..'Z' -> PhysicalInput.FALLBACK[android.view.KeyEvent.KEYCODE_A + (c.lowercaseChar() - 'a')]
        in '1'..'9' -> 2 + (c - '1')
        '0' -> 11
        ' ' -> 57
        '\n' -> 28
        '\b' -> 14
        '\t' -> 15
        else -> null
    }

    private companion object {
        /** Longer than a frame at 30 fps. */
        const val HOLD_MS = 35L
        const val SHIFT = 42
    }
}
