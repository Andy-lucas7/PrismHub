package com.prismhub.app.stream

import kotlinx.serialization.Serializable

/**
 * How the on-screen pad looks. Only the drawings change: a button sends what its place sends on an Xbox
 * pad, which is what the PC and every game see. So Nintendo's A, on the right, presses Xbox's B.
 */
@Serializable
enum class PadStyle(val label: String) {
    XBOX("Xbox"), PS5("PS5"), SWITCH("Nintendo");

    companion object {
        /** By the platform key of the PC's library; anything without a pad of its own here is Xbox. */
        fun ofPlatform(key: String) = when (key) {
            "switch", "switch2", "gc", "wii", "wiiu", "3ds", "nds", "gba", "gbc", "gb", "n64", "snes", "nes" -> SWITCH
            "ps1", "ps2", "ps3", "ps4", "psp", "vita" -> PS5
            else -> XBOX
        }
    }
}

/** The library game the stream is showing, as the PC tells it. */
data class ShownGame(val id: String, val title: String, val platform: String)

/** Drawn by hand: no font has all of them alike. [text] stands for it in a list or a combination. */
internal enum class PadSymbol(val text: String) {
    CROSS("✕"), CIRCLE("○"), SQUARE("□"), TRIANGLE("△"), VIEW("⧉"), LINES("☰"), CREATE("Create"),
    MINUS("−"), PLUS("+"), HOME("⌂")
}

/** What is printed on one button. [color] is opaque RGB; 0 is the pad's white. */
internal data class PadGlyph(val text: String, val symbol: PadSymbol? = null, val color: Int = 0)

private fun sym(s: PadSymbol) = PadGlyph(s.text, s)

internal fun PadStyle.glyph(a: PadAction): PadGlyph = when (a.type) {
    ActionType.LT -> PadGlyph(when (this) { PadStyle.XBOX -> "LT"; PadStyle.PS5 -> "L2"; PadStyle.SWITCH -> "ZL" })
    ActionType.RT -> PadGlyph(when (this) { PadStyle.XBOX -> "RT"; PadStyle.PS5 -> "R2"; PadStyle.SWITCH -> "ZR" })
    ActionType.PAD -> when (this) {
        PadStyle.XBOX -> when (a.code) {
            PadState.A -> PadGlyph("A", color = 0x6CD35A)
            PadState.B -> PadGlyph("B", color = 0xF2564B)
            PadState.X -> PadGlyph("X", color = 0x45A0FF)
            PadState.Y -> PadGlyph("Y", color = 0xFFC933)
            PadState.BACK -> sym(PadSymbol.VIEW)
            PadState.START -> sym(PadSymbol.LINES)
            PadState.L3 -> PadGlyph("LS")
            PadState.R3 -> PadGlyph("RS")
            else -> PadGlyph(a.name)
        }
        PadStyle.PS5 -> when (a.code) {
            PadState.A -> sym(PadSymbol.CROSS)
            PadState.B -> sym(PadSymbol.CIRCLE)
            PadState.X -> sym(PadSymbol.SQUARE)
            PadState.Y -> sym(PadSymbol.TRIANGLE)
            PadState.BACK -> sym(PadSymbol.CREATE)
            PadState.START -> sym(PadSymbol.LINES)
            PadState.LB -> PadGlyph("L1")
            PadState.RB -> PadGlyph("R1")
            PadState.GUIDE -> PadGlyph("PS")
            else -> PadGlyph(a.name)
        }
        PadStyle.SWITCH -> when (a.code) {
            PadState.A -> PadGlyph("B")
            PadState.B -> PadGlyph("A")
            PadState.X -> PadGlyph("Y")
            PadState.Y -> PadGlyph("X")
            PadState.BACK -> sym(PadSymbol.MINUS)
            PadState.START -> sym(PadSymbol.PLUS)
            PadState.LB -> PadGlyph("L")
            PadState.RB -> PadGlyph("R")
            PadState.L3 -> PadGlyph("LS")
            PadState.R3 -> PadGlyph("RS")
            PadState.GUIDE -> sym(PadSymbol.HOME)
            else -> PadGlyph(a.name)
        }
    }
    else -> PadGlyph(a.name)
}

/** The person's own name for it, its one drawing, or the names of everything it presses together. */
internal fun PadElement.face(style: PadStyle): PadGlyph = when {
    label.isNotBlank() -> PadGlyph(label)
    actions.size == 1 -> style.glyph(actions[0])
    else -> PadGlyph(actions.joinToString("+") { style.glyph(it).text }.ifEmpty { "?" })
}
