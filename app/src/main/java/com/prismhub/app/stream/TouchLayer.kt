package com.prismhub.app.stream

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.RectF
import android.text.InputType
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.KeyEvent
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
            if (v.mouseMode != field.mouseMode) letGo()
            val hiding = v.padAutoHide != field.padAutoHide
            field = v
            place()
            if (hiding) wake()
        }
    /** Its console and what was picked in it decide the drawings and the layout. */
    var game: ShownGame? = null
        set(v) {
            if (field == v) return
            field = v
            place()
            wake()
        }
    var padVisible = false
        set(v) {
            if (field == v) return
            field = v
            letGo()
            wake()
        }

    // ---- Leaving the screen alone

    /** 1 = the pad is there; 0 = it left after [AWAY_MS] without a touch. The menu's cat stays. */
    private var shade = 1f
    private var asleep = false
    /** The touch that brought the pad back presses nothing. */
    private var waking = false
    private var fade: ValueAnimator? = null
    private val sleep = Runnable {
        asleep = true
        fadeTo(0f, 400)
    }

    private fun fadeTo(to: Float, ms: Long) {
        fade?.cancel()
        fade = ValueAnimator.ofFloat(shade, to).apply {
            duration = ms
            addUpdateListener {
                shade = it.animatedValue as Float
                invalidate()
            }
            start()
        }
    }

    /** Brings the pad back and starts counting again. */
    fun wake() {
        if (asleep) {
            asleep = false
            fadeTo(1f, 120)
        }
        arm()
        invalidate()
    }

    private fun arm() {
        removeCallbacks(sleep)
        if (padVisible && prefs.padAutoHide && fingers.isEmpty()) postDelayed(sleep, AWAY_MS)
    }

    /** Without the pad, its menu button alone: what a physical gamepad leaves on the screen. */
    var menuShown = false
        set(v) {
            if (field == v) return
            field = v
            invalidate()
        }
    /** The lone menu button under the finger: it owns that gesture, even if it hides meanwhile. */
    private var menuHeld: Item? = null

    /** Number of the on-screen pad: after the physical ones. */
    var padIndex = 0
    var onMouse: (MotionEvent) -> Unit = {}
    /** The mouse toggle of the pad was touched. */
    var onMouseMode: () -> Unit = {}
    /** The pad's menu button was tapped. */
    var onMenu: () -> Unit = {}
    /** The button of the PC's overlay was tapped. */
    var onOverlay: () -> Unit = {}

    private val dp = resources.displayMetrics.density
    private val painter = PadPainter(context)
    private val state = PadState()
    private var insetL = 0
    private var insetR = 0

    /** A control on the screen, placed. */
    private class Item(val el: PadElement, val x: Float, val y: Float, val w: Float, val h: Float) {
        var on = 0
        /** Its keys and mouse buttons are down on the PC. */
        var sent = false
        // Sticks: where it was born, how far it is pushed
        var sx = x
        var sy = y
        var dx = 0f
        var dy = 0f
        var pointer = -1
        var tapAt = 0L
        var downAt = 0L
        var moved = false
        var click = false
        fun hit(px: Float, py: Float, slack: Float) = abs(px - x) <= w / 2 + slack && abs(py - y) <= h / 2 + slack
    }

    private var items = emptyList<Item>()

    private enum class Role { KEY, FACE, DPAD, STICK, MOUSE }

    private class Finger(val role: Role, val item: Item?) {
        var bits = 0
        var faces = emptyList<Item>()
        // Where a mouse finger is, and where a mouse or stick finger was born
        var x = 0f
        var y = 0f
        var startX = 0f
        var startY = 0f
        var moved = false
    }

    /** Mouse mode: the most fingers of this gesture, when it began and whether none of them moved. */
    private var mouseMost = 0
    private var mouseSince = 0L
    private var mouseStill = true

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
        val w = width.toFloat()
        val h = height.toFloat()
        val u = dp * prefs.padScale
        val elements = prefs.layoutFor(game) ?: defaultLayout(w, h, insetL, insetR, dp, prefs.padScale)
        painter.style = prefs.styleFor(game)
        val next = elements.map { Item(it, it.x * w, it.y * h, it.w * u, it.h * u) }
        // Settings that do not move anything must not drop what is being held.
        if (next.map { listOf(it.el, it.x, it.y, it.w, it.h) } != items.map { listOf(it.el, it.x, it.y, it.w, it.h) }) {
            letGo()
            items = next
        }
        invalidate()
    }

    // ---- Drawing

    override fun onDraw(c: Canvas) {
        for (i in items) if (padVisible || menuShown && i.el.kind == PadKind.MENU) {
            painter.alpha = if (!padVisible) prefs.menuAlpha else if (i.el.kind == PadKind.MENU) prefs.padAlpha else prefs.padAlpha * shade
            if (painter.alpha <= 0f) continue
            when (i.el.kind) {
                PadKind.BUTTON -> painter.control(c, i.x, i.y, i.w, i.h, i.el, i.on > 0)
                PadKind.MENU -> painter.menu(c, i.x, i.y, i.w, i.h, i.on > 0)
                PadKind.OVERLAY -> painter.overlay(c, i.x, i.y, i.w, i.h, i.on > 0)
                PadKind.MOUSE_MODE -> painter.mouse(c, i.x, i.y, i.w, i.h, prefs.mouseMode)
                PadKind.DPAD -> painter.dpad(c, i.x, i.y, i.w / 2, state.buttons)
                else -> painter.stick(c, i.sx, i.sy, i.w / 2, i.dx, i.dy, i.pointer >= 0, i.click)
            }
        }
    }

    // ---- Touch

    /** Releases everything: the pad left the screen, or a menu opened over it. */
    fun letGo() {
        menuHeld?.on = 0
        menuHeld = null
        fingers.clear()
        for (i in items) {
            i.on = 0
            i.pointer = -1
            i.dx = 0f
            i.dy = 0f
            i.click = false
            i.sx = i.x
            i.sy = i.y
            press(i)
        }
        val was = !state.same(PadState())
        state.clear()
        if (was) out.pad(padIndex, state)
        if (dragging) out.mouseButton(1, false)
        dragging = false
        waking = false
        arm()
        invalidate()
    }

    /** Keys and mouse buttons of a button go down with the first finger and up with the last. */
    private fun press(i: Item) {
        val down = i.on > 0
        if (i.sent == down) return
        i.sent = down
        for (a in i.el.actions) when (a.type) {
            ActionType.KEY -> out.key(a.code, down)
            ActionType.MOUSE -> out.mouseButton(a.code, down)
            else -> {}
        }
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
            if (loneMenu(e)) return true
            if (prefs.touch == TouchMode.DIRECT) direct(e) else trackpad(e)
            return true
        }
        val end = e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL
        if (e.actionMasked == MotionEvent.ACTION_DOWN) {
            removeCallbacks(sleep)
            // The cat never left, so it answers at once.
            waking = asleep && items.none { it.el.kind == PadKind.MENU && it.hit(e.x, e.y, 8 * dp) }
            if (asleep) wake()
        }
        if (waking) {
            if (end) {
                waking = false
                arm()
            }
            return true
        }
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val i = e.actionIndex
                begin(e.getPointerId(i), e.getX(i), e.getY(i), e.eventTime)
            }
            MotionEvent.ACTION_MOVE -> for (i in 0 until e.pointerCount) move(e.getPointerId(i), e.getX(i), e.getY(i))
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP ->
                finish(e.getPointerId(e.actionIndex), e.getX(e.actionIndex), e.getY(e.actionIndex), e.eventTime)
            // ACTION_CANCEL drops the mouse button too, inside letGo.
            MotionEvent.ACTION_CANCEL -> letGo()
        }
        commit()
        // With every finger up, the count starts.
        if (end) arm() else removeCallbacks(sleep)
        return true
    }

    private fun loneMenu(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) {
            menuHeld = if (menuShown) items.firstOrNull { it.el.kind == PadKind.MENU && it.hit(e.x, e.y, 8 * dp) } else null
            menuHeld?.let {
                it.on = 1
                tick()
                invalidate()
            }
        }
        val held = menuHeld ?: return false
        if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) {
            menuHeld = null
            held.on = 0
            invalidate()
            if (e.actionMasked == MotionEvent.ACTION_UP && held.hit(e.x, e.y, 8 * dp)) onMenu()
        }
        return true
    }

    private fun begin(id: Int, x: Float, y: Float, at: Long) {
        val slack = 8 * dp
        fun far(i: Item) = hypot(i.x - x, i.y - y)
        // It takes no finger with it: the change of mode lets go of everything.
        if (items.any { it.el.kind == PadKind.MOUSE_MODE && it.hit(x, y, slack) }) {
            tick()
            onMouseMode()
            return
        }
        val button = items.filter {
            (it.el.kind == PadKind.BUTTON && !it.el.face || it.el.kind == PadKind.MENU || it.el.kind == PadKind.OVERLAY) && it.hit(x, y, slack)
        }.minByOrNull(::far)
        val f = when {
            button != null -> Finger(Role.KEY, button).also {
                button.on++
                press(button)
                tick()
            }
            items.any { it.el.face && far(it) < it.w } -> Finger(Role.FACE, null)
            else -> {
                val dpad = items.filter { it.el.kind == PadKind.DPAD && far(it) < it.w / 2 * 1.3f }.minByOrNull(::far)
                if (dpad != null) Finger(Role.DPAD, dpad) else {
                    // In mouse mode the right stick stays where it is: it answers only to a finger on it, and
                    // the rest of that half is the mouse.
                    fun fixed(i: Item) = prefs.mouseMode && i.el.kind == PadKind.STICK_R
                    val sticks = items.filter { it.el.kind == PadKind.STICK_L || it.el.kind == PadKind.STICK_R }
                    // On a stick, that one; elsewhere, the one of this half of the screen.
                    val half = if (x < width / 2f) PadKind.STICK_L else PadKind.STICK_R
                    val s = sticks.filter { far(it) < it.w / 2 * 1.2f }.minByOrNull(::far)
                        ?: sticks.firstOrNull { it.el.kind == half && !fixed(it) }
                        ?: if (prefs.mouseMode) null else return
                    if (s == null) mouseDown(x, y, at) ?: return
                    else {
                        if (s.pointer >= 0) return
                        s.pointer = id
                        // A floating stick is born under the thumb.
                        s.sx = if (fixed(s)) s.x else x
                        s.sy = if (fixed(s)) s.y else y
                        s.moved = false
                        s.downAt = at
                        s.click = at - s.tapAt < 280
                        if (s.click) tick()
                        Finger(Role.STICK, s).also {
                            it.startX = x
                            it.startY = y
                        }
                    }
                }
            }
        }
        fingers[id] = f
        move(id, x, y)
    }

    /**
     * The free screen as a mouse, with the gestures of the screen without the pad: a second finger is
     * the right button (tap) or the wheel (drag); in direct touch it clicks at once.
     */
    private fun mouseDown(x: Float, y: Float, at: Long): Finger? {
        val others = fingers.values.count { it.role == Role.MOUSE }
        if (others > 0 && prefs.touch == TouchMode.DIRECT) {
            mouseStill = false
            out.mouseButton(2, true)
            out.mouseButton(2, false)
            tick()
            return null
        }
        mouseMost = others + 1
        return Finger(Role.MOUSE, null).also {
            it.x = x
            it.y = y
            it.startX = x
            it.startY = y
            if (others > 0) return@also
            mouseSince = at
            mouseStill = true
            wheel = 0f
            if (prefs.touch == TouchMode.DIRECT) pointAt(x, y)
            // Tap and hold again: drag with the left button.
            if (at - tapAt < 250) {
                dragging = true
                out.mouseButton(1, true)
            }
        }
    }

    private fun scroll(dy: Float) {
        wheel += dy / (36 * dp) * 120
        val v = wheel.toInt()
        if (abs(v) < 12) return
        wheel -= v
        out.wheel(v, 0)
    }

    private fun pointAt(x: Float, y: Float) = out.mouseAt(
        (x - picture.left) / picture.width().coerceAtLeast(1f),
        (y - picture.top) / picture.height().coerceAtLeast(1f)
    )

    private fun move(id: Int, x: Float, y: Float) {
        val f = fingers[id] ?: return
        val before = f.bits
        when (f.role) {
            Role.FACE -> {
                // Between two buttons both are pressed: sliding from one to the other never lets go.
                val now = items.filter { it.el.face && hypot(it.x - x, it.y - y) < it.w * 0.72f }
                for (i in f.faces) if (i !in now) i.on--
                for (i in now) if (i !in f.faces) i.on++
                f.faces = now
                f.bits = now.flatMap { it.el.actions }.fold(0) { b, a -> b or a.code }
            }
            Role.DPAD -> {
                val pad = f.item ?: return
                val dx = x - pad.x
                val dy = y - pad.y
                val d = hypot(dx, dy)
                f.bits = 0
                if (d > pad.w / 2 * 0.22f) {
                    if (dx > d * 0.38f) f.bits = f.bits or PadState.RIGHT
                    if (dx < -d * 0.38f) f.bits = f.bits or PadState.LEFT
                    if (dy > d * 0.38f) f.bits = f.bits or PadState.DOWN
                    if (dy < -d * 0.38f) f.bits = f.bits or PadState.UP
                }
            }
            Role.STICK -> {
                val s = f.item ?: return
                var dx = (x - s.sx) / (s.w / 2)
                var dy = (y - s.sy) / (s.w / 2)
                val d = hypot(dx, dy)
                // From where the finger landed: on a fixed stick that can be far from its middle.
                if (hypot(x - f.startX, y - f.startY) > s.w / 2 * 0.18f) s.moved = true
                if (d > 1f) {
                    dx /= d
                    dy /= d
                }
                s.dx = dx
                s.dy = dy
            }
            Role.KEY -> {}
            Role.MOUSE -> {
                if (!f.moved && hypot(x - f.startX, y - f.startY) < 8 * dp) return
                f.moved = true
                mouseStill = false
                if (prefs.touch == TouchMode.DIRECT) pointAt(x, y)
                else if (mouseMost >= 2) scroll((y - f.y) / fingers.values.count { it.role == Role.MOUSE })
                else {
                    val k = prefs.cursor * 2.2f / dp
                    out.mouseMove((x - f.x) * k, (y - f.y) * k)
                }
                f.x = x
                f.y = y
            }
        }
        if (f.bits and before.inv() != 0) tick()
    }

    private fun finish(id: Int, x: Float, y: Float, at: Long) {
        val f = fingers.remove(id) ?: return
        for (i in f.faces) i.on--
        if (f.role == Role.MOUSE) {
            // The gesture ends with its last finger.
            if (fingers.values.any { it.role == Role.MOUSE }) return
            if (dragging) {
                dragging = false
                out.mouseButton(1, false)
            } else if (mouseStill && at - mouseSince < 300) {
                val b = if (mouseMost >= 2) 2 else 1
                out.mouseButton(b, true)
                out.mouseButton(b, false)
                if (b == 1) tapAt = at
                tick()
            }
            return
        }
        val s = f.item ?: return
        if (f.role == Role.KEY) {
            s.on--
            press(s)
            // As any button of the app, on release over it: sliding away gives up.
            if (s.el.kind == PadKind.MENU && s.hit(x, y, 8 * dp)) onMenu()
            if (s.el.kind == PadKind.OVERLAY && s.hit(x, y, 8 * dp)) onOverlay()
        }
        if (f.role != Role.STICK) return
        // Two quick taps click the stick; the second one can be held.
        s.tapAt = if (!s.moved && !s.click && at - s.downAt < 220) at else 0
        s.pointer = -1
        s.dx = 0f
        s.dy = 0f
        s.click = false
        s.sx = s.x
        s.sy = s.y
    }

    private fun commit() {
        var b = fingers.values.fold(0) { a, f -> a or f.bits }
        var lt = 0
        var rt = 0
        for (i in items) if (i.on > 0) for (a in i.el.actions) when (a.type) {
            ActionType.PAD -> b = b or a.code
            ActionType.LT -> lt = 255
            ActionType.RT -> rt = 255
            else -> {}
        }
        fun axis(v: Float) = (v * 32767).toInt().coerceIn(-32767, 32767)
        state.axes.fill(0)
        for (i in items) {
            val at = when (i.el.kind) {
                PadKind.STICK_L -> 0
                PadKind.STICK_R -> 2
                else -> continue
            }
            if (i.click) b = b or if (at == 0) PadState.L3 else PadState.R3
            state.axes[at] = axis(i.dx)
            state.axes[at + 1] = axis(-i.dy)
        }
        state.buttons = b
        state.lt = lt
        state.rt = rt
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

    internal val typist = Typist(this, out)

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
                typist.type("\b".repeat(gone) + new.substring(same.length))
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
                if (before > 0) typist.type("\b".repeat(before.coerceAtMost(200)))
                return true
            }

            /** Some keyboards send Enter, Delete and digits as keys instead of text. */
            override fun sendKeyEvent(e: KeyEvent): Boolean {
                if (e.action == KeyEvent.ACTION_DOWN) {
                    val code = PhysicalInput.FALLBACK[e.keyCode]
                    if (code != null) typist.tap(code, e.isShiftPressed)
                    else if (e.unicodeChar != 0) typist.type(e.unicodeChar.toChar().toString())
                }
                return true
            }

            override fun performEditorAction(action: Int): Boolean {
                typist.type("\n")
                return true
            }
        }
    }
}

private const val AWAY_MS = 5_000L
