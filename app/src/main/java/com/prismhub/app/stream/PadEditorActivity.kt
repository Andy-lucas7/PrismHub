package com.prismhub.app.stream

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismHubTheme
import com.prismhub.app.ui.theme.prismButton
import com.prismhub.app.ui.theme.prismPopupPanel
import kotlin.math.abs
import kotlin.math.roundToInt

/** Its own screen to remake the on-screen controls: place, size, shape and what each button does. */
class PadEditorActivity : ComponentActivity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        setContent { PrismHubTheme { PadEditor(StreamStore.get(this), over = false, ::finish) } }
    }

    override fun onStart() {
        super.onStart()
        StreamHub.session.value?.editing = true
    }

    override fun onStop() {
        super.onStop()
        StreamHub.session.value?.editing = false
    }

    override fun onWindowFocusChanged(has: Boolean) {
        super.onWindowFocusChanged(has)
        if (has) WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
    }
}

private enum class Panel { NONE, ADD, PROPERTIES, ACTIONS, PROFILES }

/**
 * Moves, sizes and remaps the on-screen controls, in the game on the stream or, without one, the general
 * layout. [over]: on top of the live picture.
 */
@Composable
internal fun PadEditor(store: StreamStore, over: Boolean, done: () -> Unit) {
    val prefs by store.prefs.collectAsState()
    val running by store.game.collectAsState()
    // Only the player edits for the game in front; the hub's editor is the general one.
    val game = running.takeIf { over }
    val style = prefs.styleFor(game)
    val ctx = LocalContext.current
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val dp = density.density
    val insetL = WindowInsets.displayCutout.getLeft(density, direction)
    val insetR = WindowInsets.displayCutout.getRight(density, direction)
    var selected by remember { mutableIntStateOf(-1) }
    var panel by remember { mutableStateOf(Panel.NONE) }

    BoxWithConstraints(Modifier.fillMaxSize().background(if (over) Color(0x80000000) else Color(0xFF0B0B0F))) {
        val w = constraints.maxWidth.toFloat()
        val h = constraints.maxHeight.toFloat()
        val u = dp * prefs.padScale
        // While one is dragged only this copy changes; the store gets it on release.
        var dragged by remember { mutableStateOf<List<PadElement>?>(null) }
        val elements = dragged ?: prefs.layoutFor(game) ?: defaultLayout(w, h, insetL, insetR, dp, prefs.padScale)
        val now by rememberUpdatedState(elements)
        fun save(list: List<PadElement>) = store.update { it.withLayout(game, list) }
        fun change(f: (PadElement) -> PadElement) {
            if (selected in now.indices) save(now.mapIndexed { i, e -> if (i == selected) f(e) else e })
        }

        /** The smallest control under the finger, so one inside another can still be taken. */
        fun at(p: Offset) = now.indices.filter {
            val e = now[it]
            abs(p.x - e.x * w) <= e.w * u / 2 + 6 * dp && abs(p.y - e.y * h) <= e.h * u / 2 + 6 * dp
        }.minByOrNull { now[it].w * now[it].h } ?: -1

        val painter = LocalContext.current.let { context -> remember { PadPainter(context) } }
        Canvas(
            Modifier
                .fillMaxSize()
                .pointerInput(w, h, u, game) {
                    detectTapGestures { p ->
                        selected = at(p)
                        panel = if (selected < 0) Panel.NONE else Panel.PROPERTIES
                    }
                }
                .pointerInput(w, h, u, game) {
                    var held = -1
                    var x = 0f
                    var y = 0f
                    fun drop() {
                        dragged?.let { save(it) }
                        dragged = null
                    }
                    detectDragGestures(onDragEnd = ::drop, onDragCancel = ::drop, onDragStart = { p ->
                        held = at(p)
                        if (held >= 0) {
                            selected = held
                            panel = Panel.NONE
                            x = now[held].x * w
                            y = now[held].y * h
                        }
                    }) { change, by ->
                        if (held !in now.indices) return@detectDragGestures
                        change.consume()
                        x = (x + by.x).coerceIn(0f, w)
                        y = (y + by.y).coerceIn(0f, h)
                        dragged = now.mapIndexed { i, e -> if (i == held) e.copy(x = x / w, y = y / h) else e }
                    }
                }
        ) {
            painter.alpha = prefs.padAlpha.coerceAtLeast(0.4f)
            painter.style = style
            drawIntoCanvas { canvas ->
                val c = canvas.nativeCanvas
                elements.forEachIndexed { i, e ->
                    val x = e.x * w
                    val y = e.y * h
                    val ew = e.w * u
                    val eh = e.h * u
                    val on = i == selected
                    when (e.kind) {
                        PadKind.BUTTON -> painter.control(c, x, y, ew, eh, e, on)
                        PadKind.OVERLAY -> painter.overlay(c, x, y, ew, eh, on)
                        PadKind.MENU -> painter.menu(c, x, y, ew, eh, on)
                        PadKind.MOUSE_MODE -> painter.mouse(c, x, y, ew, eh, on)
                        PadKind.DPAD -> painter.dpad(c, x, y, ew / 2, if (on) PadState.UP or PadState.DOWN or PadState.LEFT or PadState.RIGHT else 0)
                        else -> {
                            painter.stick(c, x, y, ew / 2, 0f, 0f, on, on)
                            painter.button(c, x, y, ew * 0.4f, ew * 0.4f, PadOutline.ROUND, false, if (e.kind == PadKind.STICK_L) "L" else "R")
                        }
                    }
                }
            }
        }

        Row(Modifier.align(Alignment.TopCenter).padding(top = 64.dp), Arrangement.spacedBy(8.dp)) {
            Chip("Adicionar") {
                selected = -1
                panel = Panel.ADD
            }
            Chip("Restaurar padrão") {
                selected = -1
                panel = Panel.NONE
                store.update { it.withLayout(game, null) }
            }
            Chip("Perfis") {
                selected = -1
                panel = Panel.PROFILES
            }
            Chip("Concluir", on = true, done)
        }
        Text(
            game?.let { "Controles de ${it.title}" } ?: "Controles padrão",
            color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 11.sp,
            modifier = Modifier.align(Alignment.TopCenter).padding(top = 108.dp)
        )

        val element = elements.getOrNull(selected)
        // On the side away from the control, so it stays in sight.
        val side = if (element != null && element.x > 0.5f) Alignment.CenterStart else Alignment.CenterEnd
        fun add(e: PadElement) {
            save(now + e)
            selected = now.size
            panel = Panel.PROPERTIES
        }
        when {
            panel == Panel.ADD -> Sheet(Alignment.CenterEnd) {
                Title("Adicionar")
                Chip("Botão") {
                    add(PadElement(PadKind.BUTTON, 0.5f, 0.5f, 60f, 60f))
                    panel = Panel.ACTIONS
                }
                if (elements.none { it.kind == PadKind.OVERLAY }) Chip("Menu de sobreposição do PC") { add(PadElement(PadKind.OVERLAY, 0.5f, 0.5f, 40f, 40f)) }
                if (elements.none { it.kind == PadKind.MOUSE_MODE }) Chip("Modo mouse") { add(PadElement(PadKind.MOUSE_MODE, 0.5f, 0.5f, 40f, 40f)) }
                for ((kind, name) in listOf(PadKind.DPAD to "Direcional", PadKind.STICK_L to "Analógico esquerdo", PadKind.STICK_R to "Analógico direito")) {
                    if (elements.none { it.kind == kind }) Chip(name) { add(PadElement(kind, 0.5f, 0.5f, 120f, 120f)) }
                }
                Chip("Cancelar") { panel = Panel.NONE }
            }
            panel == Panel.PROFILES -> Sheet(Alignment.CenterEnd) {
                Title("Perfis")
                Profiles(prefs.profiles, elements, store) { layout ->
                    selected = -1
                    save(layout)
                    panel = Panel.NONE
                }
                Chip("Pronto", on = true) { panel = Panel.NONE }
            }
            element == null -> {}
            panel == Panel.PROPERTIES -> Sheet(side) {
                Title(
                    when (element.kind) {
                        PadKind.BUTTON -> "Botão ${element.face(style).text}"
                        PadKind.OVERLAY -> "Sobreposição do PC"
                        PadKind.DPAD -> "Direcional"
                        PadKind.STICK_L -> "Analógico esquerdo"
                        PadKind.STICK_R -> "Analógico direito"
                        PadKind.MOUSE_MODE -> "Modo mouse"
                        PadKind.MENU -> "Menu da transmissão"
                    }
                )
                val sizes = remember { (28..240 step 4).toList() }
                fun near(v: Float) = sizes.minBy { abs(it - v.roundToInt()) }
                if (element.kind == PadKind.BUTTON) {
                    Chip("Função: " + element.actions.joinToString(" + ") { style.glyph(it).text }.ifEmpty { "nenhuma" }) { panel = Panel.ACTIONS }
                    Pills("Formato", null, PadOutline.entries, element.outline, { it.label }) { o -> change { it.copy(outline = o) } }
                    ValueSlider("Largura", null, sizes, near(element.w), { "$it" }) { v -> change { it.copy(w = v.toFloat()) } }
                    ValueSlider("Altura", null, sizes, near(element.h), { "$it" }) { v -> change { it.copy(h = v.toFloat()) } }
                    Text("Nome", color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    BasicTextField(
                        element.label, { t -> change { it.copy(label = t.take(12)) } }, singleLine = true,
                        textStyle = TextStyle(PrismColors.PureWhite, fontSize = 13.sp, fontFamily = PrismFonts.Inter),
                        cursorBrush = SolidColor(PrismColors.PureWhite),
                        modifier = Modifier.fillMaxWidth().background(Color(0x1FFFFFFF), RoundedCornerShape(12.dp)).padding(12.dp),
                        decorationBox = { field ->
                            Box {
                                if (element.label.isEmpty()) Text("Automático", color = PrismColors.MutedZinc, fontSize = 13.sp)
                                field()
                            }
                        }
                    )
                } else {
                    ValueSlider("Tamanho", null, sizes, near(element.w), { "$it" }) { v -> change { it.copy(w = v.toFloat(), h = v.toFloat()) } }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    // Without the handle, this button is the pad's way into the menu: it moves but stays.
                    if (element.kind != PadKind.MENU) Chip("Remover") {
                        val gone = selected
                        selected = -1
                        panel = Panel.NONE
                        save(now.filterIndexed { i, _ -> i != gone })
                    }
                    Chip("Pronto", on = true) { panel = Panel.NONE }
                }
            }
            panel == Panel.ACTIONS -> Sheet(Alignment.Center, wide = true) {
                Title("O que o botão faz")
                Text(
                    "Marque mais de um para apertar todos juntos.",
                    color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp
                )
                Chip("Pronto", on = true) { panel = Panel.PROPERTIES }
                val pick = { a: PadAction ->
                    change { it.copy(actions = if (a in it.actions) it.actions - a else it.actions + a) }
                }
                Choices("CONTROLE (o jogo vê botão de controle)", PadKeys.PAD.map { it.first to style.glyph(it.first).text }, element.actions, pick)
                Choices("TECLADO", PadKeys.KEYBOARD, element.actions, pick)
                Choices("MOUSE", PadKeys.MOUSE, element.actions, pick)
                Text(
                    "Os botões traseiros do Xbox Elite e do DualSense Edge não existem no controle virtual do PC " +
                        "(ele imita um Xbox 360 comum). Para um botão extra sem o jogo trocar para teclado, use um " +
                        "botão ou uma combinação de botões do controle.",
                    color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 11.sp
                )
            }
            else -> {}
        }
    }
}

/** Saves what is on the screen under a name, and brings a saved one here. */
@Composable
private fun Profiles(all: List<PadProfile>, current: List<PadElement>, store: StreamStore, use: (List<PadElement>) -> Unit) {
    var name by remember { mutableStateOf("") }
    BasicTextField(
        name, { name = it.take(24) }, singleLine = true,
        textStyle = TextStyle(PrismColors.PureWhite, fontSize = 13.sp, fontFamily = PrismFonts.Inter),
        cursorBrush = SolidColor(PrismColors.PureWhite),
        modifier = Modifier.fillMaxWidth().background(Color(0x1FFFFFFF), RoundedCornerShape(12.dp)).padding(12.dp),
        decorationBox = { field ->
            Box {
                if (name.isEmpty()) Text("Nome do perfil", color = PrismColors.MutedZinc, fontSize = 13.sp)
                field()
            }
        }
    )
    Chip("Salvar os controles atuais") {
        // The same name replaces: that is how a profile is updated.
        val saved = PadProfile(name.trim().ifEmpty { "Perfil ${all.size + 1}" }, current)
        store.update { p -> p.copy(profiles = p.profiles.filter { it.name != saved.name } + saved) }
        name = ""
    }
    all.forEach { profile ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            Text(profile.name, Modifier.weight(1f), color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp, maxLines = 1)
            Chip("Usar") { use(profile.layout) }
            Chip("Apagar") { store.update { p -> p.copy(profiles = p.profiles - profile) } }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Choices(title: String, all: List<Pair<PadAction, String>>, chosen: List<PadAction>, pick: (PadAction) -> Unit) {
    Text(title, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 10.sp)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        all.forEach { (action, name) -> Chip(name, on = action in chosen) { pick(action) } }
    }
}

@Composable
private fun androidx.compose.foundation.layout.BoxScope.Sheet(where: Alignment, wide: Boolean = false, content: @Composable () -> Unit) {
    Column(
        Modifier
            .align(where)
            .padding(12.dp)
            .fillMaxHeight()
            .then(if (wide) Modifier.widthIn(max = 620.dp) else Modifier.width(300.dp))
            .background(PlayerPanel, RoundedCornerShape(26.dp))
            .prismPopupPanel(RoundedCornerShape(26.dp))
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) { content() }
}

@Composable
private fun Title(text: String) =
    Text(text, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = 17.sp)

@Composable
private fun Chip(text: String, on: Boolean = false, onClick: () -> Unit) {
    Text(
        text,
        color = if (on) PrismColors.PureBlack else PrismColors.PureWhite,
        fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 12.sp,
        modifier = Modifier
            .prismButton(onClick = onClick, shape = CircleShape, selected = on, invertOnFocus = true)
            .padding(horizontal = 14.dp, vertical = 9.dp)
    )
}
