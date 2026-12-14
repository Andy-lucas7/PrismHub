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

    private val _inputMode = MutableStateFlow(InputMode.TOUCH)
    val inputMode: StateFlow<InputMode> = _inputMode.asStateFlow()

    /**
     * True while a text field of the main window (hub search) has focus: keyboard keys then
     * belong to the field (typing, arrows to move the cursor) except Esc, which closes it.
     */
    @Volatile
    var textInputFocused: Boolean = false

    private val _actions = MutableSharedFlow<ControllerAction>(extraBufferCapacity = 24)
    val actions: SharedFlow<ControllerAction> = _actions.asSharedFlow()

    private var lastAxisStepMs = 0L
    private var lastAxisDirection: ControllerAction? = null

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
        KeyEvent.KEYCODE_BUTTON_L2, KeyEvent.KEYCODE_BUTTON_R2 -> ControllerAction.CYCLE_LAYOUT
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
            KeyEvent.KEYCODE_TAB -> ControllerAction.CYCLE_LAYOUT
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

        val hatX = event.getAxisValue(MotionEvent.AXIS_HAT_X)
        val hatY = event.getAxisValue(MotionEvent.AXIS_HAT_Y)
        val stickX = event.getAxisValue(MotionEvent.AXIS_X)
        val stickY = event.getAxisValue(MotionEvent.AXIS_Y)

        val x = if (abs(hatX) > 0.45f) hatX else stickX
        val y = if (abs(hatY) > 0.45f) hatY else stickY
        val deadzone = 0.45f

        val dir = when {
            abs(x) >= abs(y) && x <= -deadzone -> ControllerAction.MOVE_LEFT
            abs(x) >= abs(y) && x >= deadzone -> ControllerAction.MOVE_RIGHT
            abs(y) > abs(x) && y <= -deadzone -> ControllerAction.MOVE_UP
            abs(y) > abs(x) && y >= deadzone -> ControllerAction.MOVE_DOWN
            else -> null
        }

        if (dir == null) {
            lastAxisDirection = null
            return false
        }

        val now = SystemClock.uptimeMillis()
        // First step is immediate; holding the stick repeats every 175 ms
        if (dir == lastAxisDirection && (now - lastAxisStepMs) < 175L) return true

        lastAxisDirection = dir
        lastAxisStepMs = now
        _inputMode.value = InputMode.GAMEPAD
        _actions.tryEmit(dir)
        return true
    }

    private companion object {
        val MOVES = setOf(
            ControllerAction.MOVE_LEFT, ControllerAction.MOVE_RIGHT,
            ControllerAction.MOVE_UP, ControllerAction.MOVE_DOWN
        )

        fun Int.has(source: Int): Boolean = (this and source) == source
    }
}
