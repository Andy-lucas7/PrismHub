package com.prismhub.app.stream

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.net.wifi.WifiManager
import android.os.Bundle
import android.os.VibrationEffect
import android.os.VibratorManager
import android.view.Gravity
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.addCallback
import androidx.compose.ui.platform.ComposeView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.lifecycleScope
import com.prismhub.app.ui.theme.PrismHubTheme
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch

/** What the player's overlay shows. */
internal data class PlayerUi(
    val menu: Boolean = false,
    val notice: String? = null,
    val padShown: Boolean = false,
    /** Android's keyboard is up. */
    val typing: Boolean = false,
    /** A physical gamepad is connected. */
    val gamepad: Boolean = false,
    /** Asking whether the game closes with the transmission. */
    val confirmQuit: Boolean = false,
    /** The colour panel is open over the live picture. */
    val color: Boolean = false,
    /** The on-screen controls are being moved over the live picture. */
    val editing: Boolean = false
)

/** Full-screen player: picture, touch controls and commands of one [StreamSession]. */
class StreamActivity : ComponentActivity(), SurfaceHolder.Callback, android.hardware.input.InputManager.InputDeviceListener {
    private lateinit var session: StreamSession
    private lateinit var store: StreamStore
    private lateinit var picture: SurfaceView
    private lateinit var blur: VideoBlur
    private var blurJob: Job? = null
    private lateinit var touch: TouchLayer
    private lateinit var physical: PhysicalInput
    private val ui = MutableStateFlow(PlayerUi())
    private var video: VideoOut? = null
    /** [video] was made with the colour pass. */
    private var colorPass = false
    /** Times the colour pass died. After a few, the picture goes on without it rather than freeze. */
    private var colorStalls = 0
    /** The surface is being replaced: it comes back as soon as the old one is gone. */
    private var renewing = false
    private var renewedAt = 0L
    private var liveAt = 0L
    private var noticeJob: Job? = null
    private var backAt = 0L
    private var visible = false
    /** The keyboard was asked for while the menu still had the focus. */
    private var keyboardPending = false
    /** Opened by the person: the PC does not close it. */
    private var keyboardAsked = false
    private var keyboardUp = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val s = StreamHub.session.value
        if (s == null) {
            finish()
            return
        }
        session = s
        store = StreamStore.get(this)
        StreamHub.enter(this)
        visible = true

        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        window.attributes = window.attributes.apply { preferMinimalPostProcessing = true }
        WindowCompat.setDecorFitsSystemWindows(window, false)

        picture = SurfaceView(this).apply { holder.addCallback(this@StreamActivity) }
        blur = VideoBlur(this, picture)
        touch = TouchLayer(this, session.commands)
        touch.onMouse = ::mouse
        touch.onMenu = { openMenu(true) }
        touch.onOverlay = ::guide
        touch.onMouseMode = { store.update { it.copy(mouseMode = !it.mouseMode) } }
        physical = PhysicalInput(session.commands) { openMenu(true) }
        val overlay = ComposeView(this).apply {
            setContent {
                PrismHubTheme { PlayerOverlay(session, ui, store, ::openMenu, ::openColor, ::editPad, ::askKeyboard, touch.typist::hold, ::quit, ::pictureReady, ::end) }
            }
        }
        val full = FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            addView(picture, FrameLayout.LayoutParams(1, 1, Gravity.CENTER))
            addView(blur, FrameLayout.LayoutParams(1, 1, Gravity.CENTER))
            addView(touch, full)
            addView(overlay, full)
            androidx.core.view.ViewCompat.setOnApplyWindowInsetsListener(this) { _, i ->
                val up = i.isVisible(WindowInsetsCompat.Type.ime())
                if (keyboardUp && !up) keyboardAsked = false
                keyboardUp = up
                if (ui.value.typing != up) ui.value = ui.value.copy(typing = up)
                i
            }
            addOnLayoutChangeListener { _, l, t, r, b, ol, ot, or, ob ->
                if (r - l != or - ol || b - t != ob - ot) post(::fit)
            }
        }
        setContentView(root)
        // The transfer animation is already on screen in the hub: the window must not slide over it.
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
        touch.requestFocus()
        // Sticks and mouse come as they are read, not grouped by screen refresh.
        root.requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_JOYSTICK or InputDevice.SOURCE_CLASS_POINTER or InputDevice.SOURCE_CLASS_TRACKBALL)

        inputs().registerInputDeviceListener(this, null)
        onBackPressedDispatcher.addCallback(this) { back() }
        watch()
    }

    /** The first frame is on screen; some decoders never say so, so a live stream counts after a moment. */
    private fun pictureReady(): Boolean {
        if (session.phase.value != StreamPhase.LIVE) return false
        val now = android.os.SystemClock.uptimeMillis()
        if (liveAt == 0L) liveAt = now
        return video?.hasPicture == true || now - liveAt > 1500
    }

    private fun inputs() = getSystemService(Context.INPUT_SERVICE) as android.hardware.input.InputManager

    private fun watch() {
        devicesChanged()
        lifecycleScope.launch {
            session.pictureSize.collect {
                sizeSurface()
                fit()
            }
        }
        lifecycleScope.launch {
            session.phase.collect {
                if (it == StreamPhase.ENDED) over()
                // The waiting screen covered it: its 3 s start with the picture.
                if (it == StreamPhase.LIVE) {
                    showMenuButton()
                    touch.wake()
                }
            }
        }
        lifecycleScope.launch {
            session.info.filterNotNull().collect { i ->
                // The size may have arrived before it, when the buffers could not be fixed yet.
                sizeSurface()
                matchRate(i.fps)
                refreshPad()
                when {
                    !i.pad && ui.value.padShown -> notice("O PC está sem o driver de controle virtual (ViGEmBus). Mouse e teclado funcionam.", 7000)
                    !i.ds4 && ui.value.padShown && store.prefs.value.playStationFor(store.game.value) ->
                        notice("O PrismHub do PC é de outra versão: o controle vai como Xbox. Feche-o e abra de novo, ou atualize.", 7000)
                    "fps" in i.limits -> notice("O monitor do PC vai até ${i.fps} Hz: transmitindo a ${i.fps} fps.")
                    "wide" in i.limits && store.driver.value != "none" && store.driver.value != "stale" ->
                        notice("Ultrawide não entrou neste jogo: transmitindo o monitor do PC.", 7000)
                    "height" in i.limits -> notice("O monitor do PC tem ${i.h} linhas: transmitindo em ${i.h}p.")
                }
            }
        }
        // The panel closes when the install starts: what happens on the PC shows here, over the picture.
        lifecycleScope.launch {
            session.driverStep.filterNotNull().collect { s ->
                when (s.step) {
                    "downloading" -> notice("O PC está baixando o driver…", 60_000)
                    "waiting" -> notice("Confirme na tela do PC. A proteção de tela sai enquanto ele espera.", 180_000)
                    "done" -> notice("Monitor virtual pronto.")
                    "refused" -> notice("O Windows não liberou. Clique em Sim na tela do PC para instalar.", 7000)
                    "failed" -> notice(s.why, 9000)
                }
            }
        }
        lifecycleScope.launch {
            session.rumble.collect { r ->
                if (!store.prefs.value.haptics || physical.rumble(r) || r.pad != touch.padIndex || !touch.padVisible) return@collect
                val v = (getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as VibratorManager).defaultVibrator
                val power = maxOf(r.low, r.high)
                if (power == 0) v.cancel() else v.vibrate(VibrationEffect.createOneShot(1000, power.coerceIn(1, 255)))
            }
        }
        lifecycleScope.launch {
            session.textFocus.collect { on ->
                // With a gamepad the keyboard opens on the PC, inside the picture.
                if (physical.padCount == 0 && !Devices.hasKeyboard() && (on || !keyboardAsked)) showKeyboard(on)
            }
        }
        lifecycleScope.launch {
            store.game.collect {
                touch.game = it
                refreshPad()
            }
        }
        lifecycleScope.launch {
            var old = store.prefs.value
            var sent = store.effective()
            combine(store.prefs, store.pcScreen) { p, _ -> p }.collectLatest { p ->
                touch.prefs = p
                refreshPad()
                fit()
                if (p.smooth != old.smooth || p.saver != old.saver) remakeVideo() else applyColor()
                old = p
                fun net(x: StreamPrefs) = listOf(x.height, x.fps, x.kbps, x.fec, x.audio, x.mutePc, x.codec, x.wide)
                if (net(store.effective()) != net(sent)) {
                    // A slider passes many values: only the one it stops at reaches the PC.
                    delay(250)
                    val now = store.effective()
                    if (net(now) != net(sent)) {
                        sent = now
                        session.reconfigure()
                    }
                }
            }
        }
        lifecycleScope.launch {
            val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
            delay(2500)
            @Suppress("DEPRECATION")
            val mhz = runCatching { wifi.connectionInfo.frequency }.getOrDefault(0)
            if (mhz in 2000..2999) notice("Wi-Fi 2,4 GHz: use 5 ou 6 GHz para imagem melhor.", 6000)
        }
        lifecycleScope.launch {
            var bad = 0
            session.stats.drop(1).filterNotNull().collect { s ->
                bad = if (s.loss > 5f) bad + 1 else 0
                if (bad == 3) notice(
                    "A rede está perdendo ${s.loss.roundToInt()}% dos pacotes. O bitrate baixa até ela melhorar.",
                    6000
                )
            }
        }
    }

    // ---- Picture

    private fun fit() {
        val root = picture.parent as? View ?: return
        val (w, h) = session.pictureSize.value
        if (root.width == 0) return
        val sx = root.width.toFloat() / w
        val sy = root.height.toFloat() / h
        val s = if (store.prefs.value.fill) maxOf(sx, sy) else minOf(sx, sy)
        val pw = (w * s).roundToInt()
        val ph = (h * s).roundToInt()
        val lp = picture.layoutParams
        if (lp.width != pw || lp.height != ph) {
            lp.width = pw
            lp.height = ph
            picture.layoutParams = lp
            blur.layoutParams = FrameLayout.LayoutParams(pw, ph, Gravity.CENTER)
        }
        val x = (root.width - pw) / 2f
        val y = (root.height - ph) / 2f
        touch.picture.set(x, y, x + pw, y + ph)
    }

    /**
     * The screen rate that is a multiple of the stream's, so none is shown for uneven times. The highest one
     * shows each frame sooner; the lowest one spends less.
     */
    private fun matchRate(fps: Int) {
        val d = display ?: return
        val cur = d.mode
        val modes = d.supportedModes.filter { it.physicalWidth == cur.physicalWidth && it.physicalHeight == cur.physicalHeight }
        val best = modes.filter { abs(it.refreshRate / fps - (it.refreshRate / fps).roundToInt()) < 0.02f && it.refreshRate > fps - 1 }
            .let { l -> if (store.prefs.value.saver) l.minByOrNull { it.refreshRate } else l.maxByOrNull { it.refreshRate } } ?: modes.maxByOrNull { it.refreshRate } ?: return
        window.attributes = window.attributes.apply { preferredDisplayModeId = best.modeId }
        if (picture.holder.surface.isValid) {
            runCatching { picture.holder.surface.setFrameRate(best.refreshRate, Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE) }
        }
    }

    override fun surfaceCreated(h: SurfaceHolder) = remakeVideo()
    override fun surfaceChanged(h: SurfaceHolder, f: Int, w: Int, he: Int) {
        video?.redraw()
    }
    override fun surfaceDestroyed(h: SurfaceHolder) {
        dropVideo()
        if (renewing) {
            renewing = false
            picture.post { picture.visibility = View.VISIBLE }
        }
    }

    private fun remakeVideo() {
        dropVideo()
        if (!picture.holder.surface.isValid || session.phase.value == StreamPhase.ENDED) return
        val p = store.prefs.value
        colorPass = needsColorPass()
        sizeSurface()
        video = VideoOut(picture.holder.surface, p.smooth, p.saver, p.grade.takeIf { colorPass }, { color -> runOnUiThread { stalled(color) } }) { w, h ->
            session.pictureSize.value = w to h
        }.also(session::attach)
        session.info.value?.let { matchRate(it.fps) }
    }

    /** Kept while the panel is open, so passing through the neutral values does not restart the decoder. */
    private fun needsColorPass() = colorStalls < 3 && (ui.value.color || !store.prefs.value.grade.neutral)

    /**
     * With the colour pass the screen's buffers keep the video's size, as when the decoder writes to them
     * itself: stretching or fitting only scales them, and nothing is reallocated under the pass.
     */
    private fun sizeSurface() {
        val (w, h) = session.pictureSize.value
        if (colorPass && session.info.value != null) picture.holder.setFixedSize(w, h)
        else picture.holder.setSizeFromLayout()
    }

    /** What leaving the player and coming back does, by itself: a new surface, which nobody holds yet. */
    private fun stalled(color: Boolean) {
        val now = android.os.SystemClock.uptimeMillis()
        if (video == null || renewing || now - renewedAt < 3000) return
        renewedAt = now
        if (color && ++colorStalls == 3) notice("O ajuste de cor falhou neste celular: a imagem segue sem ele.", 7000)
        renewing = true
        picture.visibility = View.INVISIBLE
    }

    private fun applyColor() {
        if (video == null) return
        if (needsColorPass() != colorPass) remakeVideo() else video?.grade(store.prefs.value.grade)
    }

    private fun dropVideo() {
        session.attach(null)
        video?.close()
        video = null
    }

    // ---- Commands

    private fun refreshPad() {
        val p = store.prefs.value
        val busy = physical.padCount > 0 || Devices.hasMouse() || Devices.hasKeyboard()
        val show = !ui.value.menu && !ui.value.editing && when (p.pad) {
            PadShow.ALWAYS -> true
            PadShow.NEVER -> false
            PadShow.AUTO -> !busy
        }
        touch.padIndex = minOf(physical.padCount, 3)
        touch.padVisible = show
        if (show) {
            session.commands.padKind(touch.padIndex, p.playStationFor(store.game.value))
            session.commands.padReady(touch.padIndex)
        }
        ui.value = ui.value.copy(padShown = show)
    }

    private var menuButtonJob: Job? = null

    /** With a physical gamepad the screen stays clean: the menu button leaves after 3 s. */
    private fun showMenuButton() {
        menuButtonJob?.cancel()
        val show = ui.value.gamepad && !ui.value.menu && !ui.value.editing
        touch.menuShown = show
        if (show) menuButtonJob = lifecycleScope.launch {
            delay(3000)
            touch.menuShown = false
        }
    }

    private fun devicesChanged() {
        physical.sync()
        session.padPlugged(physical.padCount > 0)
        refreshPad()
        ui.value = ui.value.copy(gamepad = physical.padCount > 0)
        showMenuButton()
        capture()
    }

    override fun onInputDeviceAdded(id: Int) = devicesChanged()
    override fun onInputDeviceRemoved(id: Int) = devicesChanged()
    override fun onInputDeviceChanged(id: Int) = devicesChanged()

    private fun capture() {
        if (hasWindowFocus() && !ui.value.menu && !ui.value.editing && Devices.hasMouse()) touch.requestPointerCapture() else touch.releasePointerCapture()
    }

    private fun mouse(e: MotionEvent) = physical.mouse(e, touch.hasPointerCapture()) { x, y ->
        val p = touch.picture
        if (p.width() > 0) session.commands.mouseAt((x - p.left) / p.width(), (y - p.top) / p.height())
    }

    private fun openMenu(open: Boolean) {
        if (ui.value.menu == open) return
        ui.value = ui.value.copy(menu = open, color = ui.value.color && open)
        session.menuOpen = open
        blurJob?.cancel()
        if (open) {
            blurJob = lifecycleScope.launch { blur.run() }
            touch.letGo()
            physical.letGo()
        } else {
            blur.hide()
            touch.requestFocus()
            applyColor()
        }
        refreshPad()
        showMenuButton()
        capture()
    }

    /** The controls are moved right over the game; the menu gives way to the editor. */
    private fun editPad(on: Boolean) {
        if (on) openMenu(false)
        ui.value = ui.value.copy(editing = on)
        if (on) {
            touch.letGo()
            physical.letGo()
        } else {
            touch.requestFocus()
        }
        refreshPad()
        showMenuButton()
        capture()
    }

    /** The menu's blur gives way to the live picture while its colour is being chosen. */
    private fun openColor(open: Boolean) {
        ui.value = ui.value.copy(color = open)
        blurJob?.cancel()
        if (open) blur.hide() else if (ui.value.menu) blurJob = lifecycleScope.launch { blur.run() }
        applyColor()
    }

    private fun askKeyboard(on: Boolean) {
        keyboardAsked = on
        showKeyboard(on)
    }

    /** Android ignores the request while another window, such as the menu, has the focus. */
    private fun showKeyboard(on: Boolean) {
        val ime = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        keyboardPending = on && !hasWindowFocus()
        if (!on) {
            ime.hideSoftInputFromWindow(touch.windowToken, 0)
        } else if (!keyboardPending) {
            touch.requestFocus()
            touch.post { ime.showSoftInput(touch, 0) }
        }
    }

    /** Home opens the PC's overlay. Held apart from the pad: the finger leaving the button sends the pad's state too. */
    private fun guide() {
        val slot = touch.padIndex
        lifecycleScope.launch {
            session.commands.hold(slot, PadState.GUIDE)
            try {
                delay(120)
            } finally {
                session.commands.hold(slot, 0)
            }
        }
    }

    private fun notice(text: String, ms: Long = 4500) {
        noticeJob?.cancel()
        noticeJob = lifecycleScope.launch {
            ui.value = ui.value.copy(notice = text)
            delay(ms)
            ui.value = ui.value.copy(notice = null)
        }
    }

    private fun back() {
        if (ui.value.editing) return editPad(false)
        val now = System.currentTimeMillis()
        // With a game to decide about, the question already guards against a slip.
        if (session.canCloseGame || now - backAt < 2500) {
            quit()
        } else {
            backAt = now
            notice("Volte de novo para encerrar a transmissão.", 2500)
        }
    }

    private fun quit() {
        if (!session.canCloseGame) return end(false)
        openMenu(false)
        ui.value = ui.value.copy(confirmQuit = true)
    }

    /** Null: the person gave up ending it. */
    private fun end(closeGame: Boolean?) {
        ui.value = ui.value.copy(confirmQuit = false)
        if (closeGame == null) return
        session.end(closeGame)
        finish()
    }

    private fun over() {
        val why = session.reason.value
        if (why.isNotEmpty()) android.widget.Toast.makeText(this, why, android.widget.Toast.LENGTH_LONG).show()
        finish()
    }

    override fun dispatchTouchEvent(e: MotionEvent): Boolean {
        val used = super.dispatchTouchEvent(e)
        // After it: the touch that brings the button back does not also press it.
        if (e.actionMasked == MotionEvent.ACTION_DOWN) showMenuButton()
        return used
    }

    @SuppressLint("RestrictedApi")
    override fun dispatchKeyEvent(e: KeyEvent): Boolean {
        if (::physical.isInitialized && !ui.value.menu && !ui.value.editing && physical.key(e)) return true
        return super.dispatchKeyEvent(e)
    }

    override fun dispatchGenericMotionEvent(e: MotionEvent): Boolean {
        if (::physical.isInitialized && !ui.value.menu && !ui.value.editing) {
            if (physical.motion(e)) return true
            if (e.isFromSource(InputDevice.SOURCE_MOUSE)) {
                capture()
                mouse(e)
                return true
            }
        }
        return super.dispatchGenericMotionEvent(e)
    }

    // ---- Lifecycle

    private fun hideBars() {
        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
    }

    override fun onWindowFocusChanged(has: Boolean) {
        super.onWindowFocusChanged(has)
        if (!::session.isInitialized) return
        if (has) {
            hideBars()
            if (keyboardPending) showKeyboard(true)
        } else {
            touch.letGo()
            physical.letGo()
        }
        capture()
    }

    override fun onStart() {
        super.onStart()
        if (!::session.isInitialized) return
        if (!visible) {
            visible = true
            StreamHub.enter(this)
            session.resume()
        }
    }

    override fun onStop() {
        super.onStop()
        if (!::session.isInitialized || !visible) return
        visible = false
        StreamHub.endTransfer()
        // What was on screen is stale by the time this returns: wait for a new picture
        video?.forgetPicture()
        liveAt = 0L
        if (session.phase.value != StreamPhase.ENDED) session.pause()
        StreamHub.leave()
    }

    override fun onDestroy() {
        if (::session.isInitialized) {
            inputs().unregisterInputDeviceListener(this)
            dropVideo()
        }
        super.onDestroy()
    }
}
