package com.prismhub.app.input

import android.content.Context
import android.hardware.input.InputManager
import android.os.Handler
import android.os.Looper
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
    OPEN_SETTINGS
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

    private val _lastInputWasController = MutableStateFlow(false)
    val lastInputWasController: StateFlow<Boolean> = _lastInputWasController.asStateFlow()

    private val _actions = MutableSharedFlow<ControllerAction>(extraBufferCapacity = 24)
    val actions: SharedFlow<ControllerAction> = _actions.asSharedFlow()

    /**
     * When true, a Compose focus zone (top bar, action rows) owns navigation: D-pad / A / stick are handed to
     * the Compose focus system instead of the card selection model. Set from the UI on focus changes.
     */
    @Volatile
    var focusRoutingEnabled: Boolean = false

    private var lastAxisDirection: ControllerAction? = null

    /**
     * Holding the stick repeats the step (like a held D-pad key). Motion events only arrive when the axis value
     * changes, so a steady hold needs its own timer: first repeat after [AXIS_REPEAT_DELAY_MS], then every
     * [AXIS_REPEAT_INTERVAL_MS], until the stick returns to the deadzone or changes direction.
     */
    private val repeatHandler = Handler(Looper.getMainLooper())
    private val axisRepeat = object : Runnable {
        override fun run() {
            val dir = lastAxisDirection ?: return
            if (focusRoutingEnabled) return
            _actions.tryEmit(dir)
            repeatHandler.postDelayed(this, AXIS_REPEAT_INTERVAL_MS)
        }
    }

    private fun stopAxisRepeat() {
        lastAxisDirection = null
        repeatHandler.removeCallbacks(axisRepeat)
    }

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
        stopAxisRepeat()
        runCatching { inputManager.unregisterInputDeviceListener(deviceListener) }
    }

    fun notifyTouchInteraction() {
        _lastInputWasController.value = false
    }

    fun refreshConnectedControllers() {
        val ids = inputManager.inputDeviceIds
        var found: String? = null
        for (id in ids) {
            val dev = inputManager.getInputDevice(id) ?: continue
            val isGamepad = (dev.sources and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
                (dev.sources and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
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
        if (isGamepadSource(event.source) || event.keyCode in GAMEPAD_BUTTONS) {
            _lastInputWasController.value = true
        }
        if (event.keyCode != KeyEvent.KEYCODE_BUTTON_A) return event
        return KeyEvent(
            event.downTime, event.eventTime, event.action, KeyEvent.KEYCODE_DPAD_CENTER,
            event.repeatCount, event.metaState, event.deviceId, event.scanCode, event.flags, event.source
        )
    }

    private fun isGamepadSource(source: Int): Boolean =
        (source and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
            (source and InputDevice.SOURCE_DPAD) == InputDevice.SOURCE_DPAD ||
            (source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK

    fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val isGamepadSource = (event.source and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
            (event.source and InputDevice.SOURCE_DPAD) == InputDevice.SOURCE_DPAD ||
            (event.source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK

        val action = when (keyCode) {
            KeyEvent.KEYCODE_DPAD_LEFT -> ControllerAction.MOVE_LEFT
            KeyEvent.KEYCODE_DPAD_RIGHT -> ControllerAction.MOVE_RIGHT
            KeyEvent.KEYCODE_DPAD_UP -> ControllerAction.MOVE_UP
            KeyEvent.KEYCODE_DPAD_DOWN -> ControllerAction.MOVE_DOWN
            KeyEvent.KEYCODE_BUTTON_L1 -> ControllerAction.PREV_SECTION
            KeyEvent.KEYCODE_BUTTON_R1 -> ControllerAction.NEXT_SECTION
            KeyEvent.KEYCODE_BUTTON_L2, KeyEvent.KEYCODE_BUTTON_R2 -> ControllerAction.CYCLE_LAYOUT
            KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_DPAD_CENTER -> ControllerAction.PRIMARY_LAUNCH
            KeyEvent.KEYCODE_ENTER -> if (isGamepadSource) ControllerAction.PRIMARY_LAUNCH else null
            KeyEvent.KEYCODE_BUTTON_X -> ControllerAction.EDIT_STEAM_ARTWORK
            KeyEvent.KEYCODE_BUTTON_Y -> ControllerAction.ADD_GAME_APK
            KeyEvent.KEYCODE_BUTTON_B -> ControllerAction.BACK_OR_DISMISS
            KeyEvent.KEYCODE_BUTTON_START, KeyEvent.KEYCODE_MENU -> ControllerAction.OPEN_SETTINGS
            else -> null
        } ?: return false

        if (event.repeatCount > 0 && action !in setOf(
                ControllerAction.MOVE_LEFT,
                ControllerAction.MOVE_RIGHT,
                ControllerAction.MOVE_UP,
                ControllerAction.MOVE_DOWN
            )
        ) {
            return true
        }

        if (isGamepadSource || keyCode in setOf(
                KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_BUTTON_B, KeyEvent.KEYCODE_BUTTON_X,
                KeyEvent.KEYCODE_BUTTON_Y, KeyEvent.KEYCODE_BUTTON_L1, KeyEvent.KEYCODE_BUTTON_R1,
                KeyEvent.KEYCODE_BUTTON_L2, KeyEvent.KEYCODE_BUTTON_R2, KeyEvent.KEYCODE_BUTTON_START
            )
        ) {
            // The connected-controller name is kept current by the InputDeviceListener; no per-key device scan.
            _lastInputWasController.value = true
        }

        _actions.tryEmit(action)
        return true
    }

    fun onGenericMotionEvent(event: MotionEvent): Boolean {
        val isJoystick = (event.source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK ||
            (event.source and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
        if (!isJoystick || event.action != MotionEvent.ACTION_MOVE) return false
        if (focusRoutingEnabled) {
            // Unhandled joystick motion is turned into D-pad keys by the framework, which then reach Compose focus.
            _lastInputWasController.value = true
            stopAxisRepeat()
            return false
        }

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
            stopAxisRepeat()
            return false
        }
        // Same direction still held: the repeat timer drives further steps.
        if (dir == lastAxisDirection) return true

        repeatHandler.removeCallbacks(axisRepeat)
        lastAxisDirection = dir
        _lastInputWasController.value = true
        _actions.tryEmit(dir)
        repeatHandler.postDelayed(axisRepeat, AXIS_REPEAT_DELAY_MS)
        return true
    }
}

private const val AXIS_REPEAT_DELAY_MS = 360L
private const val AXIS_REPEAT_INTERVAL_MS = 130L

private val FOCUS_SYSTEM_KEYS = setOf(
    KeyEvent.KEYCODE_DPAD_LEFT,
    KeyEvent.KEYCODE_DPAD_RIGHT,
    KeyEvent.KEYCODE_DPAD_UP,
    KeyEvent.KEYCODE_DPAD_DOWN,
    KeyEvent.KEYCODE_DPAD_CENTER,
    KeyEvent.KEYCODE_ENTER,
    KeyEvent.KEYCODE_BUTTON_A
)

private val GAMEPAD_BUTTONS = setOf(
    KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_BUTTON_B, KeyEvent.KEYCODE_BUTTON_X,
    KeyEvent.KEYCODE_BUTTON_Y, KeyEvent.KEYCODE_BUTTON_L1, KeyEvent.KEYCODE_BUTTON_R1,
    KeyEvent.KEYCODE_BUTTON_L2, KeyEvent.KEYCODE_BUTTON_R2, KeyEvent.KEYCODE_BUTTON_START
)
