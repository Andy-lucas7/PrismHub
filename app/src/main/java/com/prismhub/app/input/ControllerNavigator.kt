package com.prismhub.app.input

import android.content.Context
import android.hardware.input.InputManager
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlin.math.abs

/** Last input device the user touched; drives focus rings and the key hints on buttons. */
enum class InputMode { TOUCH, GAMEPAD, KEYBOARD }

enum class ControllerAction {
    MOVE_LEFT,
    MOVE_RIGHT,
    MOVE_UP,
    MOVE_DOWN,
    PREV_SECTION,
    NEXT_SECTION,
    CYCLE_LAYOUT,
    CYCLE_LAYOUT_BACK,
    PRIMARY_LAUNCH,
    EDIT_STEAM_ARTWORK,
    ADD_GAME_APK,
    BACK_OR_DISMISS,
    OPEN_SETTINGS,
    TOGGLE_FAVORITE,
    OPEN_SEARCH
}

object ControllerNavigationMath {
    fun stepGridIndex(current: Int, action: ControllerAction, count: Int, columns: Int): Int {
        if (count <= 0) return 0
        val cols = columns.coerceAtLeast(1)
        val clamped = current.coerceIn(0, count - 1)
        return when (action) {
            ControllerAction.MOVE_LEFT -> (clamped - 1).coerceAtLeast(0)
            ControllerAction.MOVE_RIGHT -> (clamped + 1).coerceAtMost(count - 1)
            ControllerAction.MOVE_UP -> (clamped - cols).coerceAtLeast(0)
            ControllerAction.MOVE_DOWN -> (clamped + cols).coerceAtMost(count - 1)
            else -> clamped
        }
    }

    fun stepLinearIndex(current: Int, action: ControllerAction, count: Int): Int {
        if (count <= 0) return 0
        val clamped = current.coerceIn(0, count - 1)
        return when (action) {
            ControllerAction.MOVE_LEFT -> (clamped - 1).coerceAtLeast(0)
            ControllerAction.MOVE_RIGHT -> (clamped + 1).coerceAtMost(count - 1)
            else -> clamped
        }
    }

    fun <T> cycleEnum(current: T, entries: List<T>, forward: Boolean): T {
        if (entries.isEmpty()) return current
        val idx = entries.indexOf(current).coerceAtLeast(0)
        val next = if (forward) (idx + 1) % entries.size else (idx - 1 + entries.size) % entries.size
        return entries[next]
    }
}

class ControllerNavigator(context: Context) {
    private val inputManager = context.getSystemService(Context.INPUT_SERVICE) as InputManager

    private val _connectedControllerName = MutableStateFlow<String?>(null)
    val connectedControllerName: StateFlow<String?> = _connectedControllerName.asStateFlow()

    /** Raw left stick (x right, y down), -1..1 with a small dead zone: the intro easter egg. */
    private val _stick = MutableStateFlow(0f to 0f)
    val stick: StateFlow<Pair<Float, Float>> = _stick.asStateFlow()

    private val _inputMode = MutableStateFlow(InputMode.TOUCH)
    val inputMode: StateFlow<InputMode> = _inputMode.asStateFlow()

    /**
     * True while a text field of the main window (hub search) has focus: keyboard keys then
     * belong to the field (typing, arrows to move the cursor) except Esc, which closes it.
     */
    @Volatile
    var textInputFocused: Boolean = false

    /**
     * When true, a Compose focus zone (nav rail, top bar) owns navigation: D-pad / A / stick go to the
     * Compose focus system (so the focused button lights up and A presses it) instead of the card selection.
     */
    @Volatile
    var focusRoutingEnabled: Boolean = false

    private val _actions = MutableSharedFlow<ControllerAction>(extraBufferCapacity = 24)
    val actions: SharedFlow<ControllerAction> = _actions.asSharedFlow()

    // One move repeater shared by the d-pad keys, the hat and the stick, like a console:
    // the first step is immediate, holding waits ~0.4 s and then repeats steadily.
    private var heldMove: ControllerAction? = null
    private var heldSinceMs = 0L
    private var lastMoveMs = 0L
    private var axisMove: ControllerAction? = null
    private var leftTriggerDown = false
    private var rightTriggerDown = false

    private val deviceListener = object : InputManager.InputDeviceListener {
        override fun onInputDeviceAdded(deviceId: Int) = refreshConnectedControllers()
        override fun onInputDeviceRemoved(deviceId: Int) = refreshConnectedControllers()
        override fun onInputDeviceChanged(deviceId: Int) = refreshConnectedControllers()
    }

    init {
        refreshConnectedControllers()
        inputManager.registerInputDeviceListener(deviceListener, null)
    }

    fun dispose() {
        runCatching { inputManager.unregisterInputDeviceListener(deviceListener) }
    }

    fun notifyTouchInteraction() {
        _inputMode.value = InputMode.TOUCH
    }

    fun refreshConnectedControllers() {
        var found: String? = null
        for (id in inputManager.inputDeviceIds) {
            val dev = inputManager.getInputDevice(id) ?: continue
            val isGamepad = dev.sources.has(InputDevice.SOURCE_GAMEPAD) || dev.sources.has(InputDevice.SOURCE_JOYSTICK)
            if (isGamepad && !dev.isVirtual) {
                found = dev.name?.takeIf { it.isNotBlank() } ?: "Gamepad"
                break
            }
        }
        _connectedControllerName.value = found
    }

    /** True if this key must go to the Compose focus system (see [focusRoutingEnabled]). */
    fun shouldRouteToFocusSystem(event: KeyEvent): Boolean =
        focusRoutingEnabled && event.keyCode in FOCUS_SYSTEM_KEYS

    /** Maps the gamepad confirm button to DPAD_CENTER, which Compose clickables understand. */
    fun toFocusSystemEvent(event: KeyEvent): KeyEvent {
        val src = event.source
        val alphabetic = event.device?.keyboardType == InputDevice.KEYBOARD_TYPE_ALPHABETIC
        val fromGamepad = src.has(InputDevice.SOURCE_GAMEPAD) || src.has(InputDevice.SOURCE_JOYSTICK) ||
            (src.has(InputDevice.SOURCE_DPAD) && !alphabetic)
        _inputMode.value = if (fromGamepad) InputMode.GAMEPAD else InputMode.KEYBOARD
        if (event.keyCode != KeyEvent.KEYCODE_BUTTON_A) return event
        return KeyEvent(
            event.downTime, event.eventTime, event.action, KeyEvent.KEYCODE_DPAD_CENTER,
            event.repeatCount, event.metaState, event.deviceId, event.scanCode, event.flags, event.source
        )
    }

    fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val src = event.source
        // Gamepads and TV remotes (SOURCE_DPAD) vs. hardware keyboards
        // Full keyboards often also report SOURCE_DPAD for their arrow keys, so an alphabetic
        // keyboard always counts as a keyboard.
        val alphabetic = event.device?.keyboardType == InputDevice.KEYBOARD_TYPE_ALPHABETIC
        val fromGamepad = src.has(InputDevice.SOURCE_GAMEPAD) || src.has(InputDevice.SOURCE_JOYSTICK) ||
            (src.has(InputDevice.SOURCE_DPAD) && !alphabetic)

        val action = (if (fromGamepad) gamepadAction(keyCode) else keyboardAction(keyCode, event))
            ?: return false

        // While typing in the search field the keyboard belongs to it (Esc still closes it)
        if (!fromGamepad && textInputFocused && action != ControllerAction.BACK_OR_DISMISS) return false

        if (event.repeatCount > 0 && action !in MOVES) return true
        if (action in MOVES) {
            _inputMode.value = if (fromGamepad) InputMode.GAMEPAD else InputMode.KEYBOARD
            stepMove(action, fresh = event.repeatCount == 0)
            return true
        }

        _inputMode.value = if (fromGamepad) InputMode.GAMEPAD else InputMode.KEYBOARD
        if (fromGamepad) refreshConnectedControllers()
        _actions.tryEmit(action)
        return true
    }

    private fun gamepadAction(keyCode: Int): ControllerAction? = when (keyCode) {
        KeyEvent.KEYCODE_DPAD_LEFT -> ControllerAction.MOVE_LEFT
        KeyEvent.KEYCODE_DPAD_RIGHT -> ControllerAction.MOVE_RIGHT
        KeyEvent.KEYCODE_DPAD_UP -> ControllerAction.MOVE_UP
        KeyEvent.KEYCODE_DPAD_DOWN -> ControllerAction.MOVE_DOWN
        KeyEvent.KEYCODE_BUTTON_L1 -> ControllerAction.PREV_SECTION
        KeyEvent.KEYCODE_BUTTON_R1 -> ControllerAction.NEXT_SECTION
        KeyEvent.KEYCODE_BUTTON_L2 -> ControllerAction.CYCLE_LAYOUT_BACK
        KeyEvent.KEYCODE_BUTTON_R2 -> ControllerAction.CYCLE_LAYOUT
        KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER -> ControllerAction.PRIMARY_LAUNCH
        KeyEvent.KEYCODE_BUTTON_X -> ControllerAction.EDIT_STEAM_ARTWORK
        KeyEvent.KEYCODE_BUTTON_Y -> ControllerAction.ADD_GAME_APK
        KeyEvent.KEYCODE_BUTTON_B -> ControllerAction.BACK_OR_DISMISS
        KeyEvent.KEYCODE_BUTTON_START, KeyEvent.KEYCODE_MENU -> ControllerAction.OPEN_SETTINGS
        KeyEvent.KEYCODE_BUTTON_SELECT -> ControllerAction.TOGGLE_FAVORITE
        KeyEvent.KEYCODE_BUTTON_THUMBL -> ControllerAction.OPEN_SEARCH
        else -> null
    }

    private fun keyboardAction(keyCode: Int, event: KeyEvent): ControllerAction? {
        if (event.isCtrlPressed) {
            return if (keyCode == KeyEvent.KEYCODE_F) ControllerAction.OPEN_SEARCH else null
        }
        if (event.isAltPressed || event.isMetaPressed) return null
        return when (keyCode) {
            KeyEvent.KEYCODE_DPAD_LEFT -> ControllerAction.MOVE_LEFT
            KeyEvent.KEYCODE_DPAD_RIGHT -> ControllerAction.MOVE_RIGHT
            KeyEvent.KEYCODE_DPAD_UP -> ControllerAction.MOVE_UP
            KeyEvent.KEYCODE_DPAD_DOWN -> ControllerAction.MOVE_DOWN
            KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER, KeyEvent.KEYCODE_SPACE -> ControllerAction.PRIMARY_LAUNCH
            KeyEvent.KEYCODE_ESCAPE -> ControllerAction.BACK_OR_DISMISS
            KeyEvent.KEYCODE_Q, KeyEvent.KEYCODE_PAGE_UP -> ControllerAction.PREV_SECTION
            KeyEvent.KEYCODE_E, KeyEvent.KEYCODE_PAGE_DOWN -> ControllerAction.NEXT_SECTION
            KeyEvent.KEYCODE_TAB -> if (event.isShiftPressed) ControllerAction.CYCLE_LAYOUT_BACK else ControllerAction.CYCLE_LAYOUT
            KeyEvent.KEYCODE_X -> ControllerAction.EDIT_STEAM_ARTWORK
            KeyEvent.KEYCODE_N -> ControllerAction.ADD_GAME_APK
            KeyEvent.KEYCODE_F -> ControllerAction.TOGGLE_FAVORITE
            KeyEvent.KEYCODE_SLASH -> ControllerAction.OPEN_SEARCH
            KeyEvent.KEYCODE_M, KeyEvent.KEYCODE_MENU -> ControllerAction.OPEN_SETTINGS
            else -> null
        }
    }

    fun onGenericMotionEvent(event: MotionEvent): Boolean {
        val isJoystick = event.source.has(InputDevice.SOURCE_JOYSTICK) || event.source.has(InputDevice.SOURCE_GAMEPAD)
        if (!isJoystick || event.action != MotionEvent.ACTION_MOVE) return false

        // Analog triggers (controllers that report L2/R2 only as axes)
        val lt = maxOf(event.getAxisValue(MotionEvent.AXIS_LTRIGGER), event.getAxisValue(MotionEvent.AXIS_BRAKE))
        val rt = maxOf(event.getAxisValue(MotionEvent.AXIS_RTRIGGER), event.getAxisValue(MotionEvent.AXIS_GAS))
        if (!leftTriggerDown && lt > 0.6f) { leftTriggerDown = true; emit(ControllerAction.CYCLE_LAYOUT_BACK) }
        else if (leftTriggerDown && lt < 0.3f) leftTriggerDown = false
        if (!rightTriggerDown && rt > 0.6f) { rightTriggerDown = true; emit(ControllerAction.CYCLE_LAYOUT) }
        else if (rightTriggerDown && rt < 0.3f) rightTriggerDown = false

        val hatX = event.getAxisValue(MotionEvent.AXIS_HAT_X)
        val hatY = event.getAxisValue(MotionEvent.AXIS_HAT_Y)
        val stickX = event.getAxisValue(MotionEvent.AXIS_X)
        val stickY = event.getAxisValue(MotionEvent.AXIS_Y)
        _stick.value = (if (abs(stickX) > 0.12f) stickX else 0f) to (if (abs(stickY) > 0.12f) stickY else 0f)
        if (focusRoutingEnabled) {
            // Stick and hat are left to the framework, which turns them into D-pad keys for Compose focus
            _inputMode.value = InputMode.GAMEPAD
            if (axisMove != null && heldMove == axisMove) heldMove = null
            axisMove = null
            return false
        }
        val x = if (abs(hatX) > 0.5f) hatX else stickX
        val y = if (abs(hatY) > 0.5f) hatY else stickY

        // Hysteresis: engage past 0.6, stay engaged until the stick is back under 0.3,
        // so a stick bouncing back through the centre or a diagonal never adds a step.
        val held = axisMove
        val magnitude = when (held) {
            ControllerAction.MOVE_LEFT -> -x
            ControllerAction.MOVE_RIGHT -> x
            ControllerAction.MOVE_UP -> -y
            ControllerAction.MOVE_DOWN -> y
            else -> 0f
        }
        val dir = if (held != null && magnitude > 0.3f) held else when {
            abs(x) >= abs(y) && x <= -0.6f -> ControllerAction.MOVE_LEFT
            abs(x) >= abs(y) && x >= 0.6f -> ControllerAction.MOVE_RIGHT
            abs(y) > abs(x) && y <= -0.6f -> ControllerAction.MOVE_UP
            abs(y) > abs(x) && y >= 0.6f -> ControllerAction.MOVE_DOWN
            else -> null
        }

        if (dir == null) {
            if (axisMove != null && heldMove == axisMove) heldMove = null
            axisMove = null
            return lt > 0f || rt > 0f
        }
        _inputMode.value = InputMode.GAMEPAD
        stepMove(dir, fresh = dir != axisMove)
        axisMove = dir
        return true
    }

    /**
     * A fresh press steps once (unless the same direction just stepped from the other
     * channel: many pads send the d-pad both as keys and as the hat). Holding repeats
     * after [REPEAT_DELAY_MS], then every [REPEAT_EVERY_MS].
     */
    private fun stepMove(dir: ControllerAction, fresh: Boolean) {
        val now = SystemClock.uptimeMillis()
        if (fresh) {
            if (dir == heldMove && now - lastMoveMs < DUPLICATE_WINDOW_MS) return
            heldMove = dir
            heldSinceMs = now
            lastMoveMs = now
            _actions.tryEmit(dir)
            return
        }
        if (dir != heldMove) return
        if (now - heldSinceMs < REPEAT_DELAY_MS || now - lastMoveMs < REPEAT_EVERY_MS) return
        lastMoveMs = now
        _actions.tryEmit(dir)
    }

    private fun emit(action: ControllerAction) {
        _inputMode.value = InputMode.GAMEPAD
        _actions.tryEmit(action)
    }

    private companion object {
        val FOCUS_SYSTEM_KEYS = setOf(
            KeyEvent.KEYCODE_DPAD_LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT,
            KeyEvent.KEYCODE_DPAD_UP,
            KeyEvent.KEYCODE_DPAD_DOWN,
            KeyEvent.KEYCODE_DPAD_CENTER,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER,
            KeyEvent.KEYCODE_BUTTON_A
        )

        val MOVES = setOf(
            ControllerAction.MOVE_LEFT, ControllerAction.MOVE_RIGHT,
            ControllerAction.MOVE_UP, ControllerAction.MOVE_DOWN
        )

        const val REPEAT_DELAY_MS = 400L
        const val REPEAT_EVERY_MS = 130L
        const val DUPLICATE_WINDOW_MS = 90L

        fun Int.has(source: Int): Boolean = (this and source) == source
    }
}
