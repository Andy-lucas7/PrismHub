package com.prismhub.app.stream

import android.os.CombinedVibration
import android.os.VibrationEffect
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import kotlin.math.abs

/** Gamepads, mouse and keyboard plugged into the phone, turned into commands for the PC. */
internal class PhysicalInput(private val out: CommandQueue, private val openMenu: () -> Unit) {
    private class Pad(val device: Int, val slot: Int, d: InputDevice) {
        val state = PadState()

        /** Right stick on RX/RY only when Z/RZ are the triggers (older DualShock mappings). */
        val rxry = d.getMotionRange(MotionEvent.AXIS_RX) != null && d.getMotionRange(MotionEvent.AXIS_RY) != null &&
            d.getMotionRange(MotionEvent.AXIS_LTRIGGER) == null && d.getMotionRange(MotionEvent.AXIS_BRAKE) == null
        var hat = 0
        var keys = 0
        var ltKey = false
        var rtKey = false
    }

    private val pads = HashMap<Int, Pad>()
    private val held = HashSet<Int>()
    private var buttons = 0
    private var wheel = 0f

    val padCount get() = pads.size

    fun sync() {
        val now = Devices.pads().take(4)
        for (p in pads.values.toList()) if (now.none { it.id == p.device }) {
            pads.remove(p.device)
            out.padGone(p.slot)
        }
        for (d in now) if (d.id !in pads) {
            val slot = (0..3).first { s -> pads.values.none { it.slot == s } }
            // The slot may have been the on-screen pad's; a real one is always an Xbox pad on the PC.
            out.padKind(slot, false)
            pads[d.id] = Pad(d.id, slot, d).also { out.pad(slot, it.state) }
        }
    }

    /** Everything up: a menu opened or the player lost the focus. */
    fun letGo() {
        for (k in held) out.key(k, false)
        held.clear()
        for (b in 1..5) if (buttons and (1 shl b) != 0) out.mouseButton(b, false)
        buttons = 0
        for (p in pads.values) {
            p.keys = 0
            p.hat = 0
            p.state.clear()
            out.pad(p.slot, p.state)
        }
    }

    fun rumble(r: Rumble): Boolean {
        val p = pads.values.find { it.slot == r.pad } ?: return false
        val vm = InputDevice.getDevice(p.device)?.vibratorManager ?: return false
        val ids = vm.vibratorIds
        if (ids.isEmpty()) return false
        if (r.low == 0 && r.high == 0) {
            vm.cancel()
            return true
        }
        val fx = CombinedVibration.startParallel()
        var any = false
        ids.forEachIndexed { i, id ->
            // Two motors: the heavy one takes the low frequencies. One motor takes the stronger.
            val v = if (ids.size == 1) maxOf(r.low, r.high) else if (i == 0) r.low else if (i == 1) r.high else 0
            if (v > 0) {
                any = true
                fx.addVibrator(id, VibrationEffect.createOneShot(5000, v.coerceIn(1, 255)))
            }
        }
        if (any) vm.vibrate(fx.combine())
        return true
    }

    fun key(e: KeyEvent): Boolean {
        val d = e.device
        if (d != null && Devices.isPad(d) && !(e.keyCode == KeyEvent.KEYCODE_BACK && e.scanCode == 0)) {
            sync()
            val p = pads[d.id] ?: return false
            return padKey(p, e)
        }
        if (e.isSystem && e.keyCode != KeyEvent.KEYCODE_BACK || e.keyCode in LOCAL) return false
        if (e.isFromSource(InputDevice.SOURCE_MOUSE)) return true
        // Android's own back, and not a key of a keyboard
        if (e.keyCode == KeyEvent.KEYCODE_BACK) return false
        val down = e.action == KeyEvent.ACTION_DOWN
        if (down && e.keyCode == KeyEvent.KEYCODE_Q && e.isCtrlPressed && e.isAltPressed && e.isShiftPressed) {
            letGo()
            openMenu()
            return true
        }
        // The place of the key travels, not its letter: WASD stays put on any layout.
        val code = e.scanCode.takeIf { it in 1..255 } ?: FALLBACK[e.keyCode] ?: return false
        if (down) held.add(code) else held.remove(code)
        out.key(code, down)
        return true
    }

    private var menuAt = 0L

    private fun padKey(p: Pad, e: KeyEvent): Boolean {
        val down = e.action == KeyEvent.ACTION_DOWN
        if (e.repeatCount > 0) return true
        when (e.keyCode) {
            KeyEvent.KEYCODE_BUTTON_L2 -> p.ltKey = down
            KeyEvent.KEYCODE_BUTTON_R2 -> p.rtKey = down
            else -> {
                val bit = PAD_KEYS[e.keyCode] ?: return false
                p.keys = if (down) p.keys or bit else p.keys and bit.inv()
            }
        }
        // The middle button is the PC's (its overlay). The phone's menu: Menu + View held together.
        val both = PadState.START or PadState.BACK
        if (p.keys and both == both) {
            if (menuAt == 0L) menuAt = e.eventTime
        } else {
            if (menuAt != 0L && e.eventTime - menuAt > 500) {
                menuAt = 0L
                letGo()
                openMenu()
                return true
            }
            menuAt = 0L
        }
        push(p)
        return true
    }

    private fun push(p: Pad) {
        val s = p.state
        s.buttons = p.keys or p.hat
        // Pads without analog triggers only send the key
        if (!p.analog) {
            s.lt = if (p.ltKey) 255 else 0
            s.rt = if (p.rtKey) 255 else 0
        }
        out.pad(p.slot, s)
    }

    private val Pad.analog: Boolean
        get() = InputDevice.getDevice(device)?.let {
            it.getMotionRange(MotionEvent.AXIS_LTRIGGER) != null || it.getMotionRange(MotionEvent.AXIS_BRAKE) != null || rxry
        } ?: false

    fun motion(e: MotionEvent): Boolean {
        if (!e.isFromSource(InputDevice.SOURCE_JOYSTICK) || e.action != MotionEvent.ACTION_MOVE) return false
        val d = e.device ?: return false
        if (d.id !in pads) sync()
        val p = pads[d.id] ?: return false
        fun stick(a: Int): Int {
            val v = e.getAxisValue(a)
            // Only the noise the device itself reports is cut: the game has its own dead zone.
            val flat = d.getMotionRange(a, e.source)?.flat ?: 0f
            return if (abs(v) <= flat * 0.5f) 0 else (v * 32767).toInt().coerceIn(-32767, 32767)
        }
        val s = p.state
        s.axes[0] = stick(MotionEvent.AXIS_X)
        s.axes[1] = -stick(MotionEvent.AXIS_Y)
        s.axes[2] = stick(if (p.rxry) MotionEvent.AXIS_RX else MotionEvent.AXIS_Z)
        s.axes[3] = -stick(if (p.rxry) MotionEvent.AXIS_RY else MotionEvent.AXIS_RZ)
        if (p.rxry) {
            // Here the triggers rest at -1
            s.lt = ((e.getAxisValue(MotionEvent.AXIS_Z) + 1) * 127.5f).toInt().coerceIn(0, 255)
            s.rt = ((e.getAxisValue(MotionEvent.AXIS_RZ) + 1) * 127.5f).toInt().coerceIn(0, 255)
        } else {
            fun trigger(a: Int, b: Int) = (maxOf(e.getAxisValue(a), e.getAxisValue(b)) * 255).toInt().coerceIn(0, 255)
            s.lt = trigger(MotionEvent.AXIS_LTRIGGER, MotionEvent.AXIS_BRAKE)
            s.rt = trigger(MotionEvent.AXIS_RTRIGGER, MotionEvent.AXIS_GAS)
        }
        val hx = e.getAxisValue(MotionEvent.AXIS_HAT_X)
        val hy = e.getAxisValue(MotionEvent.AXIS_HAT_Y)
        p.hat = (if (hx < -0.5f) PadState.LEFT else if (hx > 0.5f) PadState.RIGHT else 0) or
            (if (hy < -0.5f) PadState.UP else if (hy > 0.5f) PadState.DOWN else 0)
        push(p)
        return true
    }

    /** Mouse: relative while captured, position over the picture otherwise. */
    fun mouse(e: MotionEvent, captured: Boolean, at: (Float, Float) -> Unit) {
        if (captured) {
            var x = e.x
            var y = e.y
            for (h in 0 until e.historySize) {
                x += e.getHistoricalX(h)
                y += e.getHistoricalY(h)
            }
            if (x != 0f || y != 0f) out.mouseMove(x, y)
        } else {
            at(e.x, e.y)
        }
        if (e.actionMasked == MotionEvent.ACTION_SCROLL) {
            wheel += e.getAxisValue(MotionEvent.AXIS_VSCROLL) * 120
            val v = wheel.toInt()
            wheel -= v
            out.wheel(v, (e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 120).toInt())
        }
        for ((mask, b) in MOUSE_KEYS) {
            val down = e.buttonState and mask != 0
            if (down != (buttons and (1 shl b) != 0)) {
                buttons = buttons xor (1 shl b)
                out.mouseButton(b, down)
            }
        }
    }

    companion object {
        private val MOUSE_KEYS = listOf(
            MotionEvent.BUTTON_PRIMARY to 1, MotionEvent.BUTTON_SECONDARY to 2, MotionEvent.BUTTON_TERTIARY to 3,
            MotionEvent.BUTTON_BACK to 4, MotionEvent.BUTTON_FORWARD to 5
        )
        private val PAD_KEYS = mapOf(
            KeyEvent.KEYCODE_DPAD_UP to PadState.UP, KeyEvent.KEYCODE_DPAD_DOWN to PadState.DOWN,
            KeyEvent.KEYCODE_DPAD_LEFT to PadState.LEFT, KeyEvent.KEYCODE_DPAD_RIGHT to PadState.RIGHT,
            KeyEvent.KEYCODE_BUTTON_START to PadState.START, KeyEvent.KEYCODE_MENU to PadState.START,
            KeyEvent.KEYCODE_BUTTON_MODE to PadState.GUIDE,
            KeyEvent.KEYCODE_BUTTON_SELECT to PadState.BACK, KeyEvent.KEYCODE_BACK to PadState.BACK,
            KeyEvent.KEYCODE_BUTTON_THUMBL to PadState.L3, KeyEvent.KEYCODE_BUTTON_THUMBR to PadState.R3,
            KeyEvent.KEYCODE_BUTTON_L1 to PadState.LB, KeyEvent.KEYCODE_BUTTON_R1 to PadState.RB,
            KeyEvent.KEYCODE_BUTTON_A to PadState.A, KeyEvent.KEYCODE_BUTTON_B to PadState.B,
            KeyEvent.KEYCODE_BUTTON_X to PadState.X, KeyEvent.KEYCODE_BUTTON_Y to PadState.Y
        )
        private val LOCAL = setOf(
            KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_VOLUME_MUTE,
            KeyEvent.KEYCODE_POWER, KeyEvent.KEYCODE_HOME
        )

        /** Keyboards that do not report the physical position. */
        val FALLBACK: Map<Int, Int> = buildMap {
            fun row(first: Int, letters: String) = letters.forEachIndexed { i, c -> put(KeyEvent.KEYCODE_A + (c - 'a'), first + i) }
            row(16, "qwertyuiop")
            row(30, "asdfghjkl")
            row(44, "zxcvbnm")
            for (i in 1..9) put(KeyEvent.KEYCODE_0 + i, 1 + i)
            put(KeyEvent.KEYCODE_0, 11)
            put(KeyEvent.KEYCODE_ESCAPE, 1)
            put(KeyEvent.KEYCODE_DEL, 14)
            put(KeyEvent.KEYCODE_TAB, 15)
            put(KeyEvent.KEYCODE_ENTER, 28)
            put(KeyEvent.KEYCODE_CTRL_LEFT, 29)
            put(KeyEvent.KEYCODE_SHIFT_LEFT, 42)
            put(KeyEvent.KEYCODE_ALT_LEFT, 56)
            put(KeyEvent.KEYCODE_SPACE, 57)
            put(KeyEvent.KEYCODE_DPAD_UP, 103)
            put(KeyEvent.KEYCODE_DPAD_LEFT, 105)
            put(KeyEvent.KEYCODE_DPAD_RIGHT, 106)
            put(KeyEvent.KEYCODE_DPAD_DOWN, 108)
        }
    }
}
