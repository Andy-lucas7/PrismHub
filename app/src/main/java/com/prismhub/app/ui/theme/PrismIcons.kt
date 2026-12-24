package com.prismhub.app.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.group
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/**
 * PrismHub's own icons (24×24, solid with cut-outs, round geometry), drawn to sit next to
 * the Material rounded gamepad: same weight, same corner softness. Tinted by Icon() like any other.
 */
object PrismIcons {

    private val ink = SolidColor(Color.Black)

    private fun icon(name: String, block: ImageVector.Builder.() -> Unit): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply(block).build()

    private fun PathBuilder.roundRect(l: Float, t: Float, r: Float, b: Float, rad: Float) {
        moveTo(l + rad, t)
        lineTo(r - rad, t)
        arcTo(rad, rad, 0f, false, true, r, t + rad)
        lineTo(r, b - rad)
        arcTo(rad, rad, 0f, false, true, r - rad, b)
        lineTo(l + rad, b)
        arcTo(rad, rad, 0f, false, true, l, b - rad)
        lineTo(l, t + rad)
        arcTo(rad, rad, 0f, false, true, l + rad, t)
        close()
    }

    private fun PathBuilder.circle(cx: Float, cy: Float, r: Float) {
        moveTo(cx - r, cy)
        arcTo(r, r, 0f, true, true, cx + r, cy)
        arcTo(r, r, 0f, true, true, cx - r, cy)
        close()
    }

    /** Emuladores: a small screen with a play mark, the game running inside another machine. */
    val Emulators: ImageVector by lazy {
        icon("PrismEmulators") {
            path(fill = ink, pathFillType = PathFillType.EvenOdd) {
                roundRect(2.5f, 3.5f, 21.5f, 20.5f, 3.4f)
                roundRect(4.6f, 8.2f, 19.4f, 18.4f, 1.6f) // the screen (hole)
                circle(6.2f, 5.85f, 0.85f)
                circle(8.8f, 5.85f, 0.85f)
            }
            path(fill = ink, strokeLineJoin = StrokeJoin.Round, stroke = ink, strokeLineWidth = 1.2f) {
                moveTo(10.4f, 10.4f)
                lineTo(15.2f, 13.3f)
                lineTo(10.4f, 16.2f)
                close()
            }
        }
    }

    /** Hubs: three library cards stacked in depth (each hub is a library of games). */
    val Hubs: ImageVector by lazy {
        icon("PrismHubs") {
            path(fill = ink) { roundRect(2.5f, 9.5f, 15.5f, 21.5f, 2.8f) }
            path(stroke = ink, strokeLineWidth = 1.9f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round) {
                moveTo(6f, 7.6f)
                quadTo(6f, 6f, 7.6f, 6f)
                lineTo(17.4f, 6f)
                quadTo(19f, 6f, 19f, 7.6f)
                lineTo(19f, 16.4f)
                quadTo(19f, 18f, 17.4f, 18f)
            }
            path(stroke = ink, strokeLineWidth = 1.9f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round) {
                moveTo(9.5f, 4.1f)
                quadTo(9.5f, 2.5f, 11.1f, 2.5f)
                lineTo(20.9f, 2.5f)
                quadTo(22.5f, 2.5f, 22.5f, 4.1f)
                lineTo(22.5f, 12.9f)
                quadTo(22.5f, 14.5f, 20.9f, 14.5f)
            }
        }
    }

    /** Consoles: a home console with its cartridge in, a D-pad and two buttons. */
    val Consoles: ImageVector by lazy {
        icon("PrismConsoles") {
            path(fill = ink) { roundRect(8f, 3.5f, 16f, 10f, 1.4f) }
            path(fill = ink, pathFillType = PathFillType.EvenOdd) {
                roundRect(1.8f, 9f, 22.2f, 20f, 3.6f)
                // D-pad (one polygon, so even-odd never re-fills the centre)
                moveTo(6.6f, 11.8f); lineTo(8.4f, 11.8f); lineTo(8.4f, 13.6f); lineTo(10.2f, 13.6f)
                lineTo(10.2f, 15.4f); lineTo(8.4f, 15.4f); lineTo(8.4f, 17.2f); lineTo(6.6f, 17.2f)
                lineTo(6.6f, 15.4f); lineTo(4.8f, 15.4f); lineTo(4.8f, 13.6f); lineTo(6.6f, 13.6f)
                close()
                circle(15.6f, 15.6f, 1.35f)
                circle(18.5f, 13.2f, 1.35f)
            }
        }
    }

    /** Órbita style: a planet with a tilted ring and a moon riding it. */
    val Orbit: ImageVector by lazy {
        icon("PrismOrbit") {
            path(fill = ink) { circle(12f, 12f, 3.6f) }
            group(rotate = -28f, pivotX = 12f, pivotY = 12f) {
                path(stroke = ink, strokeLineWidth = 1.8f) {
                    moveTo(2.2f, 12f)
                    arcTo(9.8f, 4.2f, 0f, true, false, 21.8f, 12f)
                    arcTo(9.8f, 4.2f, 0f, true, false, 2.2f, 12f)
                    close()
                }
                path(fill = ink) { circle(21.8f, 12f, 2.1f) }
            }
        }
    }

    /** "What to show": a viewfinder framing one subject. */
    val ViewFinder: ImageVector by lazy {
        icon("PrismViewFinder") {
            path(stroke = ink, strokeLineWidth = 2f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round) {
                moveTo(3.5f, 8.5f); lineTo(3.5f, 6.5f); quadTo(3.5f, 3.5f, 6.5f, 3.5f); lineTo(8.5f, 3.5f)
                moveTo(15.5f, 3.5f); lineTo(17.5f, 3.5f); quadTo(20.5f, 3.5f, 20.5f, 6.5f); lineTo(20.5f, 8.5f)
                moveTo(20.5f, 15.5f); lineTo(20.5f, 17.5f); quadTo(20.5f, 20.5f, 17.5f, 20.5f); lineTo(15.5f, 20.5f)
                moveTo(8.5f, 20.5f); lineTo(6.5f, 20.5f); quadTo(3.5f, 20.5f, 3.5f, 17.5f); lineTo(3.5f, 15.5f)
            }
            path(fill = ink) { roundRect(8f, 8f, 16f, 16f, 2.6f) }
        }
    }
}
