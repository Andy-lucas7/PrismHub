package com.prismhub.app.ui.screens

import android.graphics.Matrix
import android.graphics.Path
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.data.GameInfo
import com.prismhub.app.data.GameInfoStore
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import java.text.DateFormat
import java.util.Date
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.sin

/*
 * A caixa 3D da Estante, o mesmo modelo do PC (`case.rs`): o retângulo arredondado da capa
 * extrudado até o verso, fechado e em perspectiva (lombada à esquerda, contracapa atrás, lados
 * desfocados). A curva dos cantos segue por toda a espessura em tiras planas; vista de frente, a
 * lombada tem cantos retos. Cada face é um composable desenhado através da homografia dos quatro
 * cantos (a lombada e a direita uma vez por tira), sem recompor durante a animação.
 */

/** Qual caixa está virada para a contracapa (o controle também vira, por isso fica fora da tela). */
object ShelfFlip {
    var flippedId by mutableStateOf<String?>(null)
}

/** Espessura aparente da caixa em foco, em frações da lombada (52×12 para 64, como no PC). */
internal const val CASE_DEPTH_X = 52f / 64f
internal const val CASE_DEPTH_Y = 12f / 64f

internal enum class CaseSide { FRONT, SPINE, RIGHT, BACK, TOP, BOTTOM }

/** Uma face projetada: cantos (cima-esq, cima-dir, baixo-dir, baixo-esq) e quanto ela encara a luz. */
internal class FaceQuad(
    val points: FloatArray,
    val facing: Float,
    /** Trecho da altura do conteúdo que cai neste quadrilátero (0 = topo, 1 = base). */
    val from: Float = 0f,
    val to: Float = 1f
)

/** Tiras planas por canto, como no PC. */
private const val ARC = 3

/** A caixa projetada: as seis faces planas (null = de costas) e os dois lados que dão a volta. */
internal class CaseFaces(
    val flat: Array<FaceQuad?>,
    /** Lombada: a parte plana e as tiras das duas curvas. */
    val spine: List<FaceQuad>,
    val right: List<FaceQuad>,
    /** Saiu da prateleira: os lados aparecem inclinados. */
    val tilted: Boolean = false
)

/** Posição da caixa neste quadro, em px do item. */
internal class CasePose(
    val width: Float,
    val height: Float,
    val depth: Float,
    /** 0 = só a lombada de frente (na prateleira); 1 = em foco. */
    val open: Float,
    /** 0 = capa; 1 = contracapa. */
    val flip: Float,
    val centerX: Float,
    val centerY: Float,
    val vanishX: Float,
    val vanishY: Float,
    val camera: Float,
    /** Raio dos cantos da capa, que segue pela espessura. */
    val radius: Float
)

/** Faces visíveis (null = de costas); as planas na ordem de [CaseSide]. */
internal fun projectCase(p: CasePose): CaseFaces {
    val yaw = (Math.PI / 2 * (1f - p.open) + Math.PI * p.flip).toFloat()
    val cy = cos(yaw)
    val sy = sin(yaw)
    val hw = p.width / 2f
    val hh = p.height / 2f
    val hd = p.depth / 2f
    // A parte mais próxima fica no plano da tela: a face principal sai no tamanho exato.
    val near = abs(sy) * hw + abs(cy) * hd
    // Oblíqua: cada px de profundidade anda para a esquerda e para baixo.
    val ox = -CASE_DEPTH_X * p.open
    val oy = CASE_DEPTH_Y * p.open

    fun face(
        o0: Float, o1: Float, o2: Float,
        u0: Float, u2: Float,
        v0: Float, v1: Float, v2: Float,
        halfU: Float, halfV: Float,
        from: Float = 0f, to: Float = 1f
    ): FaceQuad? {
        // Giro em torno do eixo vertical: centro, eixo x e eixo y da face.
        val rox = o0 * cy - o2 * sy
        val roz = o0 * sy + o2 * cy + near
        val rux = u0 * cy - u2 * sy
        val ruz = u0 * sy + u2 * cy
        val rvx = v0 * cy - v2 * sy
        val rvz = v0 * sy + v2 * cy
        val facing = (rux * v1).coerceIn(0f, 1f)
        val points = FloatArray(8)
        for (i in 0 until 4) {
            val lx = if (i == 0 || i == 3) -halfU else halfU
            val ly = if (i < 2) -halfV else halfV
            val z = roz + ruz * lx + rvz * ly
            val x = p.centerX - p.vanishX + rox + ox * roz + (rux + ox * ruz) * lx + (rvx + ox * rvz) * ly
            val y = p.centerY - p.vanishY + o1 + oy * roz + oy * ruz * lx + (v1 + oy * rvz) * ly
            val k = p.camera / (p.camera + z)
            points[i * 2] = p.vanishX + x * k
            points[i * 2 + 1] = p.vanishY + y * k
        }
        // Área com sinal: negativa = de costas; menos de meio px de largura = não aparece.
        var area = 0f
        for (i in 0 until 4) {
            val j = (i + 1) % 4
            area += points[i * 2] * points[j * 2 + 1] - points[j * 2] * points[i * 2 + 1]
        }
        return if (area / 2f > 0.5f * 2f * maxOf(halfU, halfV)) FaceQuad(points, facing, from, to) else null
    }

    val r = minOf(p.radius, hw, hh)
    val flat = arrayOf(
        face(0f, 0f, -hd, 1f, 0f, 0f, 1f, 0f, hw, hh),
        face(-hw, 0f, 0f, 0f, -1f, 0f, 1f, 0f, hd, hh - r, r / p.height, 1f - r / p.height),
        face(hw, 0f, 0f, 0f, 1f, 0f, 1f, 0f, hd, hh - r, r / p.height, 1f - r / p.height),
        face(0f, 0f, hd, -1f, 0f, 0f, 1f, 0f, hw, hh),
        face(0f, -hh, 0f, 1f, 0f, 0f, 0f, -1f, hw - r, hd),
        face(0f, hh, 0f, 1f, 0f, 0f, 0f, 1f, hw - r, hd)
    )

    /** A parte plana de um lado mais os dois quartos de círculo que o ligam ao topo e à base. */
    fun around(side: CaseSide, sx: Float): List<FaceQuad> = buildList {
        flat[side.ordinal]?.let(::add)
        for (sign in floatArrayOf(-1f, 1f)) {
            for (i in 0 until ARC) {
                val a0 = (Math.PI / 2 * i / ARC).toFloat()
                val a1 = (Math.PI / 2 * (i + 1) / ARC).toFloat()
                var ax = sx * (hw - r + r * cos(a0))
                var ay = sign * (hh - r + r * sin(a0))
                var bx = sx * (hw - r + r * cos(a1))
                var by = sign * (hh - r + r * sin(a1))
                // Sempre de cima para baixo, como o eixo y do conteúdo.
                if (ay > by) {
                    ax = bx.also { bx = ax }
                    ay = by.also { by = ay }
                }
                val len = hypot(bx - ax, by - ay)
                if (len <= 0f) continue
                face(
                    (ax + bx) / 2f, (ay + by) / 2f, 0f, 0f, sx, (bx - ax) / len, (by - ay) / len, 0f, hd, len / 2f,
                    (ay + hh) / p.height, (by + hh) / p.height
                )?.let(::add)
            }
        }
    }

    return CaseFaces(flat, around(CaseSide.SPINE, -1f), around(CaseSide.RIGHT, 1f), tilted = p.open > 0.001f)
}

/**
 * Desenha o conteúdo (do tamanho natural dele, no canto do item) dentro do quadrilátero da face.
 * [quad] é lido na fase de desenho: girar ou rolar só redesenha.
 */
@Composable
internal fun Modifier.caseFace(quad: () -> FaceQuad?, dim: Float = 0f): Modifier {
    val face = remember { FaceMatrix() }
    return drawWithContent { quad()?.let { face.draw(this, it, dim) } }
}

/**
 * Como [caseFace], para um lado que dá a volta nos cantos: o conteúdo é repartido pelas tiras.
 * Inclinado, o lado inteiro é desenhado numa camada e recortado de uma vez pelo contorno, com borda
 * suave; de frente (as lombadas paradas na prateleira) os cortes são retos e não custam camada.
 */
@Composable
internal fun Modifier.caseSide(side: CaseSide, faces: () -> CaseFaces, dim: Float = 0f): Modifier {
    val face = remember { FaceMatrix() }
    val outline = remember { SideOutline() }
    return drawWithContent {
        val all = faces()
        val strips = if (side == CaseSide.SPINE) all.spine else all.right
        if (!all.tilted || strips.isEmpty()) {
            for (i in strips.indices) face.draw(this, strips[i], dim)
        } else {
            val path = outline.of(side, all, strips)
            val top = strips.minOf { it.from }
            val bottom = strips.maxOf { it.to }
            drawIntoCanvas { canvas ->
                val native = canvas.nativeCanvas
                native.save()
                native.clipPath(path)
                native.saveLayer(null, null)
                for (i in strips.indices) face.draw(this, strips[i], dim, slanted = true, first = strips[i].from == top, last = strips[i].to == bottom)
                native.restore()
                native.restore()
            }
        }
    }
}

/** Contorno de um lado: as tiras visíveis, de cima para baixo por uma borda e de volta pela outra. */
private class SideOutline {
    private val path = Path()

    fun of(side: CaseSide, all: CaseFaces, strips: List<FaceQuad>): Path {
        // Onde outra face visível encosta, o contorno passa um pouco por baixo dela: sem fresta.
        fun under(face: CaseSide) = if (all.flat[face.ordinal] != null) 1.5f else 0f
        val left = -under(if (side == CaseSide.SPINE) CaseSide.BACK else CaseSide.FRONT)
        val right = under(if (side == CaseSide.SPINE) CaseSide.FRONT else CaseSide.BACK)
        val up = -under(CaseSide.TOP)
        val down = under(CaseSide.BOTTOM)
        val sorted = strips.sortedBy { it.from }
        val first = sorted.first().points
        val last = sorted.last().points
        path.rewind()
        path.moveTo(first[0] + left, first[1] + up)
        path.lineTo(first[2] + right, first[3] + up)
        for (i in 1 until sorted.size) sorted[i].points.let { path.lineTo(it[2] + right, it[3]) }
        path.lineTo(last[4] + right, last[5] + down)
        path.lineTo(last[6] + left, last[7] + down)
        for (i in sorted.lastIndex downTo 1) sorted[i].points.let { path.lineTo(it[0] + left, it[1]) }
        path.close()
        return path
    }
}

private class FaceMatrix {
    private val matrix = Matrix()
    private val src = FloatArray(8)

    /**
     * [slanted]: tira de um lado já recortado pelo contorno. Só o corte contra as vizinhas é duro
     * (emenda sem fresta); [first] e [last] são as pontas, que ficam com o contorno.
     */
    fun draw(scope: ContentDrawScope, q: FaceQuad, dim: Float, slanted: Boolean = false, first: Boolean = false, last: Boolean = false) = with(scope) {
        val top = size.height * q.from
        val bottom = size.height * q.to
        // O conteúdo passa um pixel do contorno, para a borda suave cortar cor cheia
        val bleed = if (slanted) 1f else 0f
        src[0] = bleed
        src[1] = top
        src[2] = size.width - bleed
        src[3] = top
        src[4] = size.width - bleed
        src[5] = bottom
        src[6] = bleed
        src[7] = bottom
        if (!matrix.setPolyToPoly(src, 0, q.points, 0, 4)) return@with
        drawIntoCanvas { canvas ->
            canvas.nativeCanvas.save()
            canvas.nativeCanvas.concat(matrix)
            // Uma face inteira já vem cortada pela própria forma, com borda suave
            if (slanted) {
                canvas.nativeCanvas.clipRect(0f, if (first) top - 3f else top, size.width, if (last) bottom + 3f else bottom)
            } else if (q.from > 0f || q.to < 1f) {
                canvas.nativeCanvas.clipRect(0f, top, size.width, bottom)
            }
            drawContent()
            // Escurecida pelo ângulo (a luz vem de quem olha).
            val shade = (0.45f * (1f - q.facing) + dim).coerceIn(0f, 0.85f)
            if (shade > 0.001f) drawRect(Color.Black.copy(alpha = shade))
            canvas.nativeCanvas.restore()
        }
    }
}

internal val FaceShape = RoundedCornerShape(5.dp)

/** Lados e fundo sem informação: a arte já desfocada sobre a cor do jogo. */
@Composable
internal fun CaseBlur(art: EntryArtworkBundle?, base: Color, modifier: Modifier) {
    Box(modifier.background(lerp(base, Color.Black, 0.35f))) {
        if (art != null) {
            Image(art.ambientBitmap, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
    }
}

private fun originLabel(origin: SourceOrigin) = when (origin) {
    SourceOrigin.OFFICIAL_STORE -> "Loja"
    SourceOrigin.RECOMP_PORT_APK -> "Port APK"
    SourceOrigin.CONSOLE_GAME -> "Console"
    SourceOrigin.SYSTEM_DETECTED -> "Sistema"
}

private fun joined(vararg parts: String) = parts.filter { it.isNotEmpty() }.joinToString(" · ")

/** Linhas do rodapé, de cima para baixo, com a opacidade de cada uma: só o que se sabe. */
private fun footer(entry: HubEntry, info: GameInfo): List<Pair<String, Float>> {
    val studios = if (info.developer == info.publisher) info.developer else joined(info.developer, info.publisher)
    val played = if (entry.launchCount > 0) {
        if (entry.launchCount == 1) "Jogado 1 vez" else "Jogado ${entry.launchCount} vezes"
    } else ""
    val last = if (entry.lastPlayedEpochMs > 0L) {
        "Última vez " + DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(entry.lastPlayedEpochMs))
    } else ""
    return listOf(
        studios to 0.95f,
        joined(info.released, info.genres) to 0.75f,
        joined(entry.consolePlatform?.displayName ?: "Android", originLabel(entry.sourceOrigin), if (entry.isFavorite) "Favorito" else "") to 0.6f,
        joined(played, last) to 0.6f
    ).filter { it.first.isNotEmpty() }
}

/**
 * Contracapa, como a de um jogo de verdade: arte desfocada ao fundo, a logo no alto ao centro, a
 * sinopse, uma cena do jogo, a ficha centralizada e o console no rodapé. [height] é a altura
 * natural da face: o texto acompanha.
 */
@Composable
internal fun CaseBack(entry: HubEntry, art: EntryArtworkBundle?, base: Color, height: Dp, modifier: Modifier) {
    val density = LocalDensity.current
    fun unit(fraction: Float, min: Dp): Dp = maxOf(height * fraction, min)
    fun sp(dp: Dp) = with(density) { dp.toSp() }
    val pad = unit(0.045f, 10.dp)
    val info = GameInfoStore.get(entry) ?: GameInfo()
    Box(modifier.clip(FaceShape).background(lerp(base, Color.Black, 0.35f))) {
        if (art != null) {
            Image(art.ambientBitmap, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0x80000000), Color(0xD6000000)))))
        Column(Modifier.fillMaxSize().padding(pad), horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.fillMaxWidth().height(unit(0.134f, 30.dp)), contentAlignment = Alignment.Center) {
                val logo = art?.logoBitmap
                if (logo != null) {
                    Image(logo, contentDescription = entry.title, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
                } else {
                    Text(
                        entry.title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.ExtraBold,
                        fontSize = sp(unit(0.056f, 15.dp)), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center
                    )
                }
            }
            Spacer(Modifier.height(pad * 0.6f))
            val shot = art?.heroBitmap?.takeIf { art.hasRealHeroArt }
            val scene: @Composable () -> Unit = {
                if (shot != null) {
                    Image(
                        shot, contentDescription = null, contentScale = ContentScale.Crop,
                        // Em telas baixas a cena fica mais fina para a sinopse ter linhas
                        modifier = Modifier.fillMaxWidth().aspectRatio(if (height < 360.dp) 2.3f else 16f / 9f).clip(FaceShape).border(1.dp, Color(0x59FFFFFF), FaceShape)
                    )
                }
            }
            // A sinopse usa o que sobra; sem ela a cena fica no meio do espaço livre.
            Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = if (info.about.isEmpty()) Alignment.Center else Alignment.TopStart) {
                if (info.about.isEmpty()) {
                    scene()
                } else {
                    val size = unit(0.029f, 9.dp)
                    Text(
                        info.about, color = Color(0xE6FFFFFF), fontFamily = PrismFonts.Outfit,
                        fontSize = sp(size), lineHeight = sp(size * 1.25f), overflow = TextOverflow.Ellipsis
                    )
                }
            }
            if (info.about.isNotEmpty() && shot != null) {
                Spacer(Modifier.height(pad * 0.5f))
                scene()
            }
            Spacer(Modifier.height(pad * 0.5f))
            Box(Modifier.fillMaxWidth(0.4f).height(1.dp).background(Color(0x4DFFFFFF)))
            Spacer(Modifier.height(pad * 0.3f))
            val small = sp(unit(0.025f, 8.dp))
            for ((text, alpha) in footer(entry, info)) {
                Text(
                    text, color = Color.White.copy(alpha = alpha), fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold,
                    fontSize = small, lineHeight = small * 1.3f, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center
                )
            }
            entry.consolePlatform?.let {
                Spacer(Modifier.height(pad * 0.4f))
                ConsolePlatformBadge(platform = it, size = min(unit(0.045f, 14.dp).value, 26f).dp)
            }
        }
        Box(Modifier.fillMaxSize().border(1.dp, Color(0x59FFFFFF), FaceShape))
    }
}
