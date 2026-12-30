package com.prismhub.app.stream

import android.content.Context
import android.graphics.Canvas
import android.graphics.CornerPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.ui.graphics.asAndroidPath
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.VectorPath
import androidx.compose.ui.graphics.vector.toPath
import com.prismhub.app.R
import kotlin.math.roundToInt
import kotlinx.serialization.Serializable

/**
 * The last three are not buttons of the pad: MOUSE_MODE turns the finger on the free screen into the PC's
 * mouse, MENU opens the stream's menu and OVERLAY opens the PC's overlay.
 */
enum class PadKind { BUTTON, DPAD, STICK_L, STICK_R, MOUSE_MODE, MENU, OVERLAY }

enum class PadOutline(val label: String) {
    ROUND("Redondo"), SQUARE("Quadrado"), ROUNDED("Arredondado"), SLANT_L("Ombro esq."), SLANT_R("Ombro dir.")
}

enum class ActionType { PAD, LT, RT, KEY, MOUSE }

/** One thing a button does: a gamepad bit, a trigger, a key of the PC or a mouse button. */
@Serializable
data class PadAction(val type: ActionType, val code: Int = 0)

/**
 * One control on the screen. [x] and [y] are its middle as a part of the screen; [w] and [h] are in dp
 * before the size factor. A button with several [actions] presses them all together.
 */
@Serializable
data class PadElement(
    val kind: PadKind,
    val x: Float,
    val y: Float,
    val w: Float,
    val h: Float,
    val outline: PadOutline = PadOutline.ROUND,
    val label: String = "",
    val actions: List<PadAction> = emptyList()
) {
    /** A, B, X and Y are slid over: between two of them both are pressed. */
    val face get() = kind == PadKind.BUTTON && actions.isNotEmpty() &&
        actions.all { it.type == ActionType.PAD && it.code and FACE_BITS != 0 }
}

private const val FACE_BITS = PadState.A or PadState.B or PadState.X or PadState.Y

internal object PadKeys {
    val PAD: List<Pair<PadAction, String>> = listOf(
        PadState.A to "A", PadState.B to "B", PadState.X to "X", PadState.Y to "Y",
        PadState.LB to "LB", PadState.RB to "RB", PadState.L3 to "L3", PadState.R3 to "R3",
        PadState.BACK to "⧉", PadState.START to "☰", PadState.GUIDE to "Guia",
        PadState.UP to "▲", PadState.DOWN to "▼", PadState.LEFT to "◀", PadState.RIGHT to "▶"
    ).map { PadAction(ActionType.PAD, it.first) to it.second } +
        listOf(PadAction(ActionType.LT) to "LT", PadAction(ActionType.RT) to "RT")

    val MOUSE: List<Pair<PadAction, String>> = listOf("Clique", "Clique dir.", "Clique meio", "Mouse 4", "Mouse 5")
        .mapIndexed { i, n -> PadAction(ActionType.MOUSE, i + 1) to n }

    /** F1 to F12 (evdev); the last two are apart from the others. */
    val FUNCTION: List<Pair<Int, String>> = (1..12).map { (if (it <= 10) 58 + it else 76 + it) to "F$it" }

    /** By the place of the key (evdev), as a plugged keyboard sends it. */
    val KEYBOARD: List<Pair<PadAction, String>> = buildList {
        fun key(code: Int, name: String) = add(PadAction(ActionType.KEY, code) to name)
        fun row(first: Int, letters: String) = letters.forEachIndexed { i, c -> key(first + i, c.toString()) }
        key(1, "Esc"); key(15, "Tab"); key(57, "Espaço"); key(28, "Enter"); key(14, "Apagar")
        key(42, "Shift"); key(29, "Ctrl"); key(56, "Alt")
        row(16, "QWERTYUIOP"); row(30, "ASDFGHJKL"); row(44, "ZXCVBNM")
        row(2, "1234567890")
        FUNCTION.forEach { (code, name) -> key(code, name) }
        key(103, "↑"); key(108, "↓"); key(105, "←"); key(106, "→")
        key(110, "Insert"); key(111, "Delete"); key(102, "Home"); key(107, "End"); key(104, "PgUp"); key(109, "PgDn")
    }

    val names: Map<PadAction, String> by lazy { (PAD + MOUSE + KEYBOARD).toMap() }
}

internal val PadAction.name get() = PadKeys.names[this] ?: "?"

/**
 * The stream's menu, the mouse toggle and the PC's overlay, on the top row between the shoulders: the menu
 * in the middle, the toggle to its right and the overlay mirrored to its left. [cx] and [cy] are in pixels.
 */
private fun systemButton(kind: PadKind, cx: Float, cy: Float, width: Float, height: Float) =
    PadElement(kind, cx / width, cy / height, 40f, 40f)

/**
 * A layout edited before the menu and the mouse toggle were controls gets both, at the place they have on
 * a common phone (their place is kept as parts of the screen, so it fits any of them).
 */
internal fun List<PadElement>.withSystemButtons(): List<PadElement> = this +
    listOfNotNull(
        systemButton(PadKind.MENU, .5f, .072f, 1f, 1f).takeIf { none { e -> e.kind == PadKind.MENU } },
        systemButton(PadKind.MOUSE_MODE, .65f, .072f, 1f, 1f).takeIf { none { e -> e.kind == PadKind.MOUSE_MODE } }
    )

/** The same for a layout edited before the PC's overlay had a button of its own. */
internal fun List<PadElement>.withOverlayButton(): List<PadElement> =
    if (any { it.kind == PadKind.OVERLAY }) this else this + systemButton(PadKind.OVERLAY, .35f, .072f, 1f, 1f)

/** The layout made for this screen, used until the person edits it. Sizes are in pixels on the way in. */
internal fun defaultLayout(width: Float, height: Float, insetL: Int, insetR: Int, dp: Float, scale: Float): List<PadElement> {
    val u = dp * scale
    val l = insetL + 14 * dp
    val r = width - insetR - 14 * dp
    val out = ArrayList<PadElement>()
    fun add(kind: PadKind, cx: Float, cy: Float, w: Float, h: Float, action: PadAction? = null) =
        out.add(PadElement(kind, cx / width, cy / height, w, h, actions = listOfNotNull(action)))
    fun button(cx: Float, cy: Float, w: Float, h: Float, type: ActionType, code: Int = 0) =
        add(PadKind.BUTTON, cx, cy, w, h, PadAction(type, code))
    button(l + 38 * u, 34 * u, 76f, 44f, ActionType.LT)
    button(l + 122 * u, 34 * u, 76f, 44f, ActionType.PAD, PadState.LB)
    button(r - 38 * u, 34 * u, 76f, 44f, ActionType.RT)
    button(r - 122 * u, 34 * u, 76f, 44f, ActionType.PAD, PadState.RB)
    button(l + 24 * u, 92 * u, 44f, 44f, ActionType.PAD, PadState.L3)
    button(r - 24 * u, 92 * u, 44f, 44f, ActionType.PAD, PadState.R3)
    button(width / 2 - 76 * u, 28 * u, 48f, 32f, ActionType.PAD, PadState.BACK)
    button(width / 2 + 76 * u, 28 * u, 48f, 32f, ActionType.PAD, PadState.START)
    out.add(systemButton(PadKind.MENU, width / 2, 28 * u, width, height))
    out.add(systemButton(PadKind.MOUSE_MODE, width / 2 + 132 * u, 28 * u, width, height))
    out.add(systemButton(PadKind.OVERLAY, width / 2 - 132 * u, 28 * u, width, height))
    val fx = r - 92 * u
    val fy = height - 112 * u
    val s = 54 * u
    button(fx, fy + s, 56f, 56f, ActionType.PAD, PadState.A)
    button(fx + s, fy, 56f, 56f, ActionType.PAD, PadState.B)
    button(fx - s, fy, 56f, 56f, ActionType.PAD, PadState.X)
    button(fx, fy - s, 56f, 56f, ActionType.PAD, PadState.Y)
    val leftX = l + 92 * u
    add(PadKind.STICK_L, leftX, height - 112 * u, 120f, 120f)
    add(PadKind.STICK_R, fx - 178 * u, height - 82 * u, 120f, 120f)
    add(PadKind.DPAD, leftX + 178 * u, height - 82 * u, 120f, 120f)
    return out
}

/** Flat fill and a thin line, like the rest of the app. Used by the player and by the editor. */
internal class PadPainter(context: Context) {
    private val dp = context.resources.displayMetrics.density
    var alpha = 0.55f
    var style = PadStyle.XBOX
    private val cat = context.getDrawable(R.drawable.ic_prism_cat_logo)!!.mutate()
    private val touchIcon = Icons.Rounded.TouchApp
    private val touchPath = path(touchIcon)
    private val homeIcon = Icons.Rounded.Home
    private val homePath = path(homeIcon)

    private fun path(v: ImageVector) = Path().apply {
        for (node in v.root) if (node is VectorPath) addPath(node.pathData.toPath().asAndroidPath())
    }

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.DEFAULT, 600, false)
    }
    private val box = RectF()
    private val path = Path()

    private fun white(a: Float) = ((255 * a * alpha).toInt().coerceIn(0, 255) shl 24) or 0xffffff

    /** A button of the layout, printed as the chosen controller prints it. */
    fun control(c: Canvas, x: Float, y: Float, w: Float, h: Float, el: PadElement, on: Boolean) {
        val g = el.face(style)
        val symbol = g.symbol
        if (symbol == null) {
            button(c, x, y, w, h, el.outline, on, g.text, g.color)
        } else {
            button(c, x, y, w, h, el.outline, on, "")
            symbol(c, symbol, x, y, minOf(w, h), glyph(on))
        }
    }

    fun button(c: Canvas, x: Float, y: Float, w: Float, h: Float, outline: PadOutline, on: Boolean, label: String, color: Int = 0) {
        box.set(x - w / 2, y - h / 2, x + w / 2, y + h / 2)
        fill.color = if (on) white(1.6f) else white(0.22f)
        line.color = white(0.6f)
        line.strokeWidth = 1.3f * dp
        when (outline) {
            PadOutline.SLANT_L, PadOutline.SLANT_R -> {
                slant(outline == PadOutline.SLANT_L)
                val round = CornerPathEffect(minOf(w, h) * 0.22f)
                fill.pathEffect = round
                line.pathEffect = round
                c.drawPath(path, fill)
                c.drawPath(path, line)
                fill.pathEffect = null
                line.pathEffect = null
            }
            else -> {
                val r = minOf(w, h) * when (outline) {
                    PadOutline.ROUND -> 0.5f
                    PadOutline.ROUNDED -> 0.28f
                    else -> 0.06f
                }
                c.drawRoundRect(box, r, r, fill)
                c.drawRoundRect(box, r, r, line)
            }
        }
        // A colored letter keeps its color, also over the white of a pressed button.
        text.color = if (color == 0) glyph(on) else (glyph(false) and 0xff000000.toInt()) or color
        text.textSize = minOf(h * if (color == 0) 0.38f else 0.46f, 24 * dp)
        val wide = text.measureText(label)
        if (wide > w * 0.86f) text.textSize *= w * 0.86f / wide
        c.drawText(label, x, y - (text.ascent() + text.descent()) / 2, text)
    }

    /** The stream's menu: a button with the PrismHub cat. */
    fun menu(c: Canvas, x: Float, y: Float, w: Float, h: Float, on: Boolean) {
        button(c, x, y, w, h, PadOutline.ROUND, on, "")
        val s = (minOf(w, h) * 0.31f).roundToInt()
        cat.setTint(glyph(on))
        cat.setBounds(x.roundToInt() - s, y.roundToInt() - s, x.roundToInt() + s, y.roundToInt() + s)
        cat.draw(c)
    }

    private fun symbol(c: Canvas, s: PadSymbol, x: Float, y: Float, side: Float, color: Int) {
        val r = side * 0.19f
        line.color = color
        line.strokeWidth = side * 0.045f
        line.strokeCap = Paint.Cap.ROUND
        line.strokeJoin = Paint.Join.ROUND
        fun seg(x0: Float, y0: Float, x1: Float, y1: Float) = c.drawLine(x + x0 * r, y + y0 * r, x + x1 * r, y + y1 * r, line)
        path.reset()
        when (s) {
            PadSymbol.CROSS -> {
                seg(-.9f, -.9f, .9f, .9f)
                seg(-.9f, .9f, .9f, -.9f)
            }
            PadSymbol.CIRCLE -> c.drawCircle(x, y, r * 1.1f, line)
            PadSymbol.SQUARE -> c.drawRect(x - r * .95f, y - r * .95f, x + r * .95f, y + r * .95f, line)
            PadSymbol.TRIANGLE -> {
                path.moveTo(x, y - r * 1.15f)
                path.lineTo(x + r * 1.15f, y + r * .85f)
                path.lineTo(x - r * 1.15f, y + r * .85f)
                path.close()
                c.drawPath(path, line)
            }
            PadSymbol.VIEW -> {
                c.drawRect(x - r * .25f, y - r * .2f, x + r * .9f, y + r * .75f, line)
                path.moveTo(x - r * .25f, y + r * .3f)
                path.lineTo(x - r * .9f, y + r * .3f)
                path.lineTo(x - r * .9f, y - r * .7f)
                path.lineTo(x + r * .3f, y - r * .7f)
                path.lineTo(x + r * .3f, y - r * .2f)
                c.drawPath(path, line)
            }
            PadSymbol.LINES -> for (i in -1..1) seg(-.8f, i * .55f, .8f, i * .55f)
            PadSymbol.CREATE -> {
                seg(0f, -.75f, 0f, .35f)
                seg(-.85f, -.55f, -.45f, .45f)
                seg(.85f, -.55f, .45f, .45f)
            }
            PadSymbol.MINUS -> seg(-.9f, 0f, .9f, 0f)
            PadSymbol.PLUS -> {
                seg(-.9f, 0f, .9f, 0f)
                seg(0f, -.9f, 0f, .9f)
            }
            PadSymbol.HOME -> {
                path.moveTo(x - r, y - r * .05f)
                path.lineTo(x, y - r * .95f)
                path.lineTo(x + r, y - r * .05f)
                path.moveTo(x - r * .65f, y - r * .25f)
                path.lineTo(x - r * .65f, y + r * .85f)
                path.lineTo(x + r * .65f, y + r * .85f)
                path.lineTo(x + r * .65f, y - r * .25f)
                c.drawPath(path, line)
            }
        }
        line.strokeCap = Paint.Cap.BUTT
        line.strokeJoin = Paint.Join.MITER
    }

    /** The PC's overlay: a button with a house, as it is the Home of the pad. */
    fun overlay(c: Canvas, x: Float, y: Float, w: Float, h: Float, on: Boolean) = icon(c, x, y, w, h, on, on, homeIcon, homePath)

    private fun icon(c: Canvas, x: Float, y: Float, w: Float, h: Float, lit: Boolean, on: Boolean, v: ImageVector, p: Path) {
        button(c, x, y, w, h, PadOutline.ROUND, on, "")
        val side = minOf(w, h) * 0.56f
        fill.color = glyph(lit)
        c.save()
        c.translate(x - side / 2, y - side / 2)
        c.scale(side / v.viewportWidth, side / v.viewportHeight)
        c.drawPath(p, fill)
        c.restore()
    }

    /** The mouse toggle: a button with a touching finger, lit while the mode is on. */
    fun mouse(c: Canvas, x: Float, y: Float, w: Float, h: Float, on: Boolean) = icon(c, x, y, w, h, on, on, touchIcon, touchPath)

    private fun glyph(on: Boolean) = if (on) 0xff000000.toInt() else white(1.7f)

    /** The outer top corner drops, like a shoulder button. */
    private fun slant(left: Boolean) {
        val outer = if (left) box.left else box.right
        val inner = if (left) box.right else box.left
        path.reset()
        path.moveTo(outer, box.top + box.height() * 0.5f)
        path.lineTo(outer + (inner - outer) * 0.4f, box.top)
        path.lineTo(inner, box.top)
        path.lineTo(inner, box.bottom)
        path.lineTo(outer, box.bottom)
        path.close()
    }

    fun dpad(c: Canvas, x: Float, y: Float, r: Float, bits: Int) {
        val arm = r * 0.62f
        val side = r * 0.68f
        button(c, x, y - arm, side, side, PadOutline.ROUND, bits and PadState.UP != 0, "▲")
        button(c, x, y + arm, side, side, PadOutline.ROUND, bits and PadState.DOWN != 0, "▼")
        button(c, x - arm, y, side, side, PadOutline.ROUND, bits and PadState.LEFT != 0, "◀")
        button(c, x + arm, y, side, side, PadOutline.ROUND, bits and PadState.RIGHT != 0, "▶")
    }

    fun stick(c: Canvas, x: Float, y: Float, r: Float, dx: Float, dy: Float, held: Boolean, click: Boolean) {
        line.color = white(if (held) 0.8f else 0.4f)
        line.strokeWidth = 1.3f * dp
        c.drawCircle(x, y, r, line)
        fill.color = white(if (click) 1.6f else if (held) 0.7f else 0.28f)
        c.drawCircle(x + dx * r * 0.7f, y + dy * r * 0.7f, r * 0.42f, fill)
    }
}
