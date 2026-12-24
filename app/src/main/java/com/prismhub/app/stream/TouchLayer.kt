package com.prismhub.app.stream

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.text.InputType
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import kotlin.math.abs
import kotlin.math.hypot

/**
 * Everything the finger does over the picture: the on-screen gamepad, or the trackpad / direct
 * touch when it is hidden. A plain View, drawn only when something changes, so a touch reaches the
 * network without waiting for a composition.
 */
@SuppressLint("ViewConstructor")
internal class TouchLayer(context: Context, private val out: CommandQueue) : View(context) {
    /** Where the picture is on the screen. */
    val picture = RectF()
    var prefs = StreamPrefs()
        set(v) {
            field = v
            place()
        }
    var padVisible = false
        set(v) {
            if (field == v) return
            field = v
            letGo()
            invalidate()
        }

    /** Number of the on-screen pad: after the physical ones. */
    var padIndex = 0
    var onMouse: (MotionEvent) -> Unit = {}

    private val dp = resources.displayMetrics.density
    private val state = PadState()
    private var insetL = 0
    private var insetR = 0

    private class Key(val bit: Int, val label: String, val lt: Boolean = false, val rt: Boolean = false) {
        var x = 0f
        var y = 0f
        var w = 0f
        var h = 0f
        var on = 0
        fun hit(px: Float, py: Float, slack: Float) = abs(px - x) <= w / 2 + slack && abs(py - y) <= h / 2 + slack
    }

    private class Stick(val left: Boolean) {
        var restX = 0f
        var restY = 0f
        var x = 0f
        var y = 0f
        var dx = 0f
        var dy = 0f
        var pointer = -1
        var tapAt = 0L
        var downAt = 0L
        var moved = false
        var click = false
    }

    private val lt = Key(0, "LT", lt = true)
    private val rt = Key(0, "RT", rt = true)
    private val lb = Key(PadState.LB, "LB")
    private val rb = Key(PadState.RB, "RB")
    private val back = Key(PadState.BACK, "⧉")
    private val menu = Key(PadState.START, "☰")
    private val l3 = Key(PadState.L3, "L3")
    private val r3 = Key(PadState.R3, "R3")
    private val single = listOf(lt, rt, lb, rb, back, menu, l3, r3)
    private var face = emptyList<Key>()
    private val left = Stick(true)
    private val right = Stick(false)
    private var padX = 0f
    private var padY = 0f
    private var padR = 0f
    private var faceX = 0f
    private var faceY = 0f
    private var stickR = 0f

    private enum class Role { KEY, FACE, DPAD, STICK_L, STICK_R, MOUSE }

    private class Finger(var role: Role, var key: Key?, var x: Float, var y: Float) {
        var bits = 0
    }

    private val fingers = HashMap<Int, Finger>()

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        setOnApplyWindowInsetsListener { _, i ->
            val c = i.getInsets(android.view.WindowInsets.Type.displayCutout())
            insetL = c.left
            insetR = c.right
            place()
            i
        }
    }

    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) = place()

    private fun place() {
        if (width == 0) return
        val u = dp * prefs.padScale
        val w = width.toFloat()
        val h = height.toFloat()
        val l = insetL + 14 * dp
        val r = w - insetR - 14 * dp
        fun Key.at(cx: Float, cy: Float, kw: Float, kh: Float) {
            x = cx; y = cy; this.w = kw; this.h = kh
        }
        lt.at(l + 38 * u, 34 * u, 76 * u, 44 * u)
        lb.at(l + 122 * u, 34 * u, 76 * u, 44 * u)
        rt.at(r - 38 * u, 34 * u, 76 * u, 44 * u)
        rb.at(r - 122 * u, 34 * u, 76 * u, 44 * u)
        l3.at(l + 24 * u, 92 * u, 44 * u, 44 * u)
        r3.at(r - 24 * u, 92 * u, 44 * u, 44 * u)
        back.at(w / 2 - 76 * u, 28 * u, 48 * u, 32 * u)
        menu.at(w / 2 + 76 * u, 28 * u, 48 * u, 32 * u)
        faceX = r - 92 * u
        faceY = h - 112 * u
        val s = 54 * u
        val d = 56 * u
        // Nintendo's order swaps what each place sends, and the letters with it.
        val sw = prefs.swapAB
        face = listOf(
            Key(if (sw) PadState.B else PadState.A, if (sw) "B" else "A").apply { at(faceX, faceY + s, d, d) },
            Key(if (sw) PadState.A else PadState.B, if (sw) "A" else "B").apply { at(faceX + s, faceY, d, d) },
            Key(if (sw) PadState.Y else PadState.X, if (sw) "Y" else "X").apply { at(faceX - s, faceY, d, d) },
            Key(if (sw) PadState.X else PadState.Y, if (sw) "X" else "Y").apply { at(faceX, faceY - s, d, d) }
        )
        stickR = 60 * u
        left.restX = l + 92 * u
        left.restY = h - 112 * u
        right.restX = faceX - 178 * u
        right.restY = h - 82 * u
        padX = left.restX + 178 * u
        padY = h - 82 * u
        padR = 60 * u
        for (k in listOf(left, right)) if (k.pointer < 0) {
            k.x = k.restX
            k.y = k.restY
        }
        invalidate()
    }

    // ---- Drawing: flat fill and a thin line, like the rest of the app

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.DEFAULT, 600, false)
    }
    private val box = RectF()

    private fun white(a: Float) = ((255 * a * prefs.padAlpha).toInt().coerceIn(0, 255) shl 24) or 0xffffff

    private fun shape(c: Canvas, x: Float, y: Float, w: Float, h: Float, on: Boolean, label: String) {
        box.set(x - w / 2, y - h / 2, x + w / 2, y + h / 2)
        val r = minOf(w, h) / 2
        fill.color = if (on) white(1.6f) else white(0.22f)
        c.drawRoundRect(box, r, r, fill)
        line.color = white(0.6f)
        line.strokeWidth = 1.3f * dp
        c.drawRoundRect(box, r, r, line)
        text.color = if (on) 0xff000000.toInt() else white(1.7f)
        text.textSize = minOf(h * 0.38f, 20 * dp)
        c.drawText(label, x, y - (text.ascent() + text.descent()) / 2, text)
    }

    override fun onDraw(c: Canvas) {
        if (!padVisible) return
        for (k in single) shape(c, k.x, k.y, k.w, k.h, k.on > 0, k.label)
        for (k in face) shape(c, k.x, k.y, k.w, k.h, state.buttons and k.bit != 0, k.label)
        val arm = padR * 0.62f
        val side = padR * 0.68f
        shape(c, padX, padY - arm, side, side, state.buttons and PadState.UP != 0, "▲")
        shape(c, padX, padY + arm, side, side, state.buttons and PadState.DOWN != 0, "▼")
        shape(c, padX - arm, padY, side, side, state.buttons and PadState.LEFT != 0, "◀")
        shape(c, padX + arm, padY, side, side, state.buttons and PadState.RIGHT != 0, "▶")
        for (s in listOf(left, right)) {
            line.color = white(if (s.pointer >= 0) 0.8f else 0.4f)
            line.strokeWidth = 1.3f * dp
            c.drawCircle(s.x, s.y, stickR, line)
            fill.color = white(if (s.click) 1.6f else if (s.pointer >= 0) 0.7f else 0.28f)
            c.drawCircle(s.x + s.dx * stickR * 0.7f, s.y + s.dy * stickR * 0.7f, stickR * 0.42f, fill)
        }
    }

    // ---- Touch

    /** Releases everything: the pad left the screen, or a menu opened over it. */
    fun letGo() {
        fingers.clear()
        for (k in single) k.on = 0
        for (s in listOf(left, right)) {
            s.pointer = -1
            s.dx = 0f
            s.dy = 0f
            s.click = false
            s.x = s.restX
            s.y = s.restY
        }
        val was = !state.same(PadState())
        state.clear()
        if (was) out.pad(padIndex, state)
        if (dragging) out.mouseButton(1, false)
        dragging = false
        invalidate()
    }

    private fun tick() {
        if (prefs.haptics) performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.isFromSource(InputDevice.SOURCE_MOUSE)) {
            onMouse(e)
            return true
        }
        if (e.actionMasked == MotionEvent.ACTION_DOWN) requestUnbufferedDispatch(e)
        if (!padVisible) {
            if (prefs.touch == TouchMode.DIRECT) direct(e) else trackpad(e)
            return true
        }
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val i = e.actionIndex
                begin(e.getPointerId(i), e.getX(i), e.getY(i), e.eventTime)
            }
            MotionEvent.ACTION_MOVE -> for (i in 0 until e.pointerCount) move(e.getPointerId(i), e.getX(i), e.getY(i))
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> finish(e.getPointerId(e.actionIndex), e.eventTime)
            MotionEvent.ACTION_CANCEL -> letGo()
        }
        commit()
        return true
    }

    private fun begin(id: Int, x: Float, y: Float, at: Long) {
        val slack = 8 * dp
        val key = single.filter { it.hit(x, y, slack) }.minByOrNull { hypot(it.x - x, it.y - y) }
        val reach = 54 * dp * prefs.padScale
        val f = when {
            key != null -> Finger(Role.KEY, key, x, y).also { key.on++; tick() }
            hypot(x - faceX, y - faceY) < reach * 1.75f -> Finger(Role.FACE, null, x, y)
            hypot(x - padX, y - padY) < padR * 1.3f -> Finger(Role.DPAD, null, x, y)
            else -> {
                val s = if (x < width / 2f) left else right
                if (s.pointer >= 0) return
                s.pointer = id
                // The stick is born under the thumb.
                s.x = x
                s.y = y
                s.moved = false
                s.downAt = at
                s.click = at - s.tapAt < 280
                if (s.click) tick()
                Finger(if (s.left) Role.STICK_L else Role.STICK_R, null, x, y)
            }
        }
        fingers[id] = f
        move(id, x, y)
    }

    private fun move(id: Int, x: Float, y: Float) {
        val f = fingers[id] ?: return
        val before = f.bits
        when (f.role) {
            Role.FACE -> {
                // Between two buttons both are pressed: sliding from one to the other never lets go.
                val r = face[0].w * 0.72f
                f.bits = face.filter { hypot(it.x - x, it.y - y) < r }.fold(0) { b, k -> b or k.bit }
            }
            Role.DPAD -> {
                val dx = x - padX
                val dy = y - padY
                val d = hypot(dx, dy)
                f.bits = 0
                if (d > padR * 0.22f) {
                    if (dx > d * 0.38f) f.bits = f.bits or PadState.RIGHT
                    if (dx < -d * 0.38f) f.bits = f.bits or PadState.LEFT
                    if (dy > d * 0.38f) f.bits = f.bits or PadState.DOWN
                    if (dy < -d * 0.38f) f.bits = f.bits or PadState.UP
                }
            }
            Role.STICK_L, Role.STICK_R -> {
                val s = if (f.role == Role.STICK_L) left else right
                var dx = (x - s.x) / stickR
                var dy = (y - s.y) / stickR
                val d = hypot(dx, dy)
                if (d > 0.18f) s.moved = true
                if (d > 1f) {
                    dx /= d
                    dy /= d
                }
                s.dx = dx
                s.dy = dy
            }
            else -> {}
        }
        if (f.bits and before.inv() != 0) tick()
    }

    private fun finish(id: Int, at: Long) {
        val f = fingers.remove(id) ?: return
        f.key?.let { it.on-- }
        val s = when (f.role) {
            Role.STICK_L -> left
            Role.STICK_R -> right
            else -> return
        }
        // Two quick taps click the stick; the second one can be held.
        s.tapAt = if (!s.moved && !s.click && at - s.downAt < 220) at else 0
        s.pointer = -1
        s.dx = 0f
        s.dy = 0f
        s.click = false
        s.x = s.restX
        s.y = s.restY
    }

    private fun commit() {
        var b = fingers.values.fold(0) { a, f -> a or f.bits }
        for (k in single) if (k.on > 0) b = b or k.bit
        if (left.click) b = b or PadState.L3
        if (right.click) b = b or PadState.R3
        state.buttons = b
        state.lt = if (lt.on > 0) 255 else 0
        state.rt = if (rt.on > 0) 255 else 0
        fun axis(v: Float) = (v * 32767).toInt().coerceIn(-32767, 32767)
        state.axes[0] = axis(left.dx)
        state.axes[1] = axis(-left.dy)
        state.axes[2] = axis(right.dx)
        state.axes[3] = axis(-right.dy)
        out.pad(padIndex, state)
        invalidate()
    }

    // ---- Finger as a mouse

    private var fx = 0f
    private var fy = 0f
    private var startX = 0f
    private var startY = 0f
    private var downAt = 0L
    private var tapAt = 0L
    private var most = 0
    private var still = true
    private var dragging = false
    private var wheel = 0f

    /** Captured touchpads of a keyboard cover also land here. */
    fun trackpad(e: MotionEvent) {
        val n = e.pointerCount - if (e.actionMasked == MotionEvent.ACTION_POINTER_UP) 1 else 0
        // The middle of the fingers, without the one that is leaving
        var x = 0f
        var y = 0f
        for (i in 0 until e.pointerCount) {
            if (e.actionMasked == MotionEvent.ACTION_POINTER_UP && i == e.actionIndex) continue
            x += e.getX(i) / n
            y += e.getY(i) / n
        }
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                startX = x
                startY = y
                downAt = e.eventTime
                still = true
                most = 1
                wheel = 0f
                if (e.eventTime - tapAt < 250) {
                    dragging = true
                    out.mouseButton(1, true)
                }
            }
            MotionEvent.ACTION_POINTER_DOWN -> most = maxOf(most, n)
            MotionEvent.ACTION_MOVE -> {
                if (still && most == 1 && hypot(x - startX, y - startY) < 6 * dp) {
                    fx = x
                    fy = y
                    return
                }
                if (still && most > 1 && abs(y - fy) < 3 * dp && wheel == 0f) return
                still = false
                if (most >= 2) {
                    wheel += (y - fy) / (36 * dp) * 120
                    val v = wheel.toInt()
                    if (abs(v) >= 12) {
                        wheel -= v
                        out.wheel(v, 0)
                        if (wheel == 0f) wheel = 0.01f
                    }
                } else {
                    val k = prefs.cursor * 2.2f / dp
                    out.mouseMove((x - fx) * k, (y - fy) * k)
                }
            }
            MotionEvent.ACTION_UP -> {
                if (dragging) {
                    dragging = false
                    out.mouseButton(1, false)
                } else if (still && e.eventTime - downAt < 260) {
                    val b = if (most >= 2) 2 else 1
                    out.mouseButton(b, true)
                    out.mouseButton(b, false)
                    if (b == 1) tapAt = e.eventTime
                    tick()
                }
            }
            MotionEvent.ACTION_CANCEL -> letGo()
        }
        fx = x
        fy = y
    }

    private fun direct(e: MotionEvent) {
        val x = (e.x - picture.left) / picture.width().coerceAtLeast(1f)
        val y = (e.y - picture.top) / picture.height().coerceAtLeast(1f)
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                most = 1
                downAt = e.eventTime
                out.mouseAt(x, y)
                out.mouseButton(1, true)
                dragging = true
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                // Second finger: right click where the first one is.
                if (dragging) out.mouseButton(1, false)
                dragging = false
                if (++most == 2) {
                    out.mouseButton(2, true)
                    out.mouseButton(2, false)
                }
            }
            MotionEvent.ACTION_MOVE -> out.mouseAt(x, y)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                if (dragging) out.mouseButton(1, false)
                dragging = false
            }
        }
    }

    override fun onCapturedPointerEvent(e: MotionEvent): Boolean {
        if (e.isFromSource(InputDevice.SOURCE_TOUCHPAD)) trackpad(e) else onMouse(e)
        return true
    }

    // ---- Android's keyboard typing on the PC

    override fun onCheckIsTextEditor() = true

    override fun onCreateInputConnection(a: EditorInfo): InputConnection {
        a.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
        a.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_ACTION_DONE
        return object : BaseInputConnection(this, false) {
            private var open = ""

            /** Only the difference goes to the PC: what changed is erased and typed again. */
            private fun replace(new: String) {
                val same = open.commonPrefixWith(new)
                val gone = open.codePointCount(same.length, open.length)
                val s = "\b".repeat(gone) + new.substring(same.length)
                if (s.isNotEmpty()) out.text(s)
            }

            override fun setComposingText(t: CharSequence, pos: Int): Boolean {
                replace(t.toString())
                open = t.toString()
                return true
            }

            override fun finishComposingText(): Boolean {
                open = ""
                return true
            }

            override fun commitText(t: CharSequence, pos: Int): Boolean {
                replace(t.toString())
                open = ""
                return true
            }

            override fun deleteSurroundingText(before: Int, after: Int): Boolean {
                if (before > 0) out.text("\b".repeat(before.coerceAtMost(200)))
                return true
            }

            override fun performEditorAction(action: Int): Boolean {
                out.text("\n")
                return true
            }
        }
    }
}
