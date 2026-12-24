package com.prismhub.app.stream

import android.content.Context
import android.hardware.display.DisplayManager
import android.provider.Settings
import android.view.Display
import android.view.InputDevice

/** What is plugged into this phone, and its screen. */
internal object Devices {
    private fun all() = InputDevice.getDeviceIds().toList().mapNotNull(InputDevice::getDevice).filter { !it.isVirtual && it.isEnabled }

    fun isPad(d: InputDevice): Boolean =
        d.supportsSource(InputDevice.SOURCE_GAMEPAD) && d.hasKeys(android.view.KeyEvent.KEYCODE_BUTTON_A)[0] ||
            d.supportsSource(InputDevice.SOURCE_JOYSTICK) && d.getMotionRange(android.view.MotionEvent.AXIS_X, InputDevice.SOURCE_JOYSTICK) != null

    /** Physical gamepads, in the order they got their number. */
    fun pads(): List<InputDevice> = all().filter(::isPad).sortedBy { it.controllerNumber.let { n -> if (n == 0) 99 else n } }

    fun hasMouse(): Boolean = all().any { it.isExternal && it.supportsSource(InputDevice.SOURCE_MOUSE) }

    fun hasKeyboard(): Boolean = all().any {
        it.isExternal && it.keyboardType == InputDevice.KEYBOARD_TYPE_ALPHABETIC && it.supportsSource(InputDevice.SOURCE_KEYBOARD) && !isPad(it)
    }

    class Screen(val w: Int, val h: Int, val hz: Int)

    /** In landscape, at the fastest rate the panel has. */
    fun screen(c: Context): Screen {
        val d = (c.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager).getDisplay(Display.DEFAULT_DISPLAY)
            ?: return Screen(1920, 1080, 60)
        val m = d.mode
        val hz = d.supportedModes.maxOf { it.refreshRate }
        return Screen(maxOf(m.physicalWidth, m.physicalHeight), minOf(m.physicalWidth, m.physicalHeight), Math.round(hz))
    }

    fun name(c: Context): String =
        Settings.Global.getString(c.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: android.os.Build.MODEL
}
