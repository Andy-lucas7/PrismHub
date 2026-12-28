package com.prismhub.app.ui.screens

import android.graphics.Matrix
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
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
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.SourceOrigin
import com.prismhub.app.ui.components.ConsolePlatformBadge
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import java.text.DateFormat
import java.util.Date
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

/*
 * A caixa 3D da Estante, o mesmo modelo do PC (`case.rs`): um paralelepípedo em perspectiva
 * (capa, lombada à esquerda, contracapa atrás, lados desfocados). Cada face é um composable
 * desenhado através da homografia dos seus quatro cantos, sem recompor durante a animação.
 */

/** Qual caixa está virada para a contracapa (o controle também vira, por isso fica fora da tela). */
object ShelfFlip {
    var flippedId by mutableStateOf<String?>(null)
}

/** Espessura aparente da caixa em foco, em frações da lombada (58×22 para 64, como no PC). */
internal const val CASE_DEPTH_X = 58f / 64f
internal const val CASE_DEPTH_Y = 22f / 64f

internal enum class CaseSide { FRONT, SPINE, RIGHT, BACK, TOP, BOTTOM }

/** Uma face projetada: cantos (cima-esq, cima-dir, baixo-dir, baixo-esq) e quanto ela encara a luz. */
internal class FaceQuad(val points: FloatArray, val facing: Float)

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
    val camera: Float
)

/** Faces visíveis (null = de costas), na ordem de [CaseSide]. */
internal fun projectCase(p: CasePose): Array<FaceQuad?> {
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
        v1: Float, v2: Float,
        halfU: Float, halfV: Float
    ): FaceQuad? {
        // Giro em torno do eixo vertical: centro, eixo x e eixo y da face.
        val rox = o0 * cy - o2 * sy
        val roz = o0 * sy + o2 * cy + near
        val rux = u0 * cy - u2 * sy
        val ruz = u0 * sy + u2 * cy
        val rvx = -v2 * sy
        val rvz = v2 * cy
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
        return if (area / 2f > 0.5f * 2f * maxOf(halfU, halfV)) FaceQuad(points, facing) else null
    }

    return arrayOf(
        face(0f, 0f, -hd, 1f, 0f, 1f, 0f, hw, hh),
        face(-hw, 0f, 0f, 0f, -1f, 1f, 0f, hd, hh),
        face(hw, 0f, 0f, 0f, 1f, 1f, 0f, hd, hh),
        face(0f, 0f, hd, -1f, 0f, 1f, 0f, hw, hh),
        face(0f, -hh, 0f, 1f, 0f, 0f, -1f, hw, hd),
        face(0f, hh, 0f, 1f, 0f, 0f, 1f, hw, hd)
    )
}

/**
 * Desenha o conteúdo (do tamanho natural dele, no canto do item) dentro do quadrilátero da face.
 * [quad] é lido na fase de desenho: girar ou rolar só redesenha.
 */
@Composable
internal fun Modifier.caseFace(quad: () -> FaceQuad?, dim: Float = 0f): Modifier {
    val matrix = remember { Matrix() }
    val src = remember { FloatArray(8) }
    return drawWithContent {
        val q = quad() ?: return@drawWithContent
        src[2] = size.width
        src[4] = size.width
        src[5] = size.height
        src[7] = size.height
        if (!matrix.setPolyToPoly(src, 0, q.points, 0, 4)) return@drawWithContent
        drawIntoCanvas { canvas ->
            canvas.nativeCanvas.save()
            canvas.nativeCanvas.concat(matrix)
            drawContent()
            // Escurecida pelo ângulo (a luz vem de quem olha).
            val shade = (0.45f * (1f - q.facing) + dim).coerceIn(0f, 0.85f)
            if (shade > 0.001f) drawRect(Color.Black.copy(alpha = shade))
            canvas.nativeCanvas.restore()
        }
    }
}

private val FaceShape = RoundedCornerShape(5.dp)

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

/** Linhas da ficha: só o que a biblioteca realmente sabe. */
private fun facts(entry: HubEntry): List<Pair<String, String>> = buildList {
    add("Plataforma" to (entry.consolePlatform?.displayName ?: "Android"))
    add("Origem" to originLabel(entry.sourceOrigin))
    if (entry.launchCount > 0) add("Jogado" to if (entry.launchCount == 1) "1 vez" else "${entry.launchCount} vezes")
    if (entry.lastPlayedEpochMs > 0L) {
        add("Última vez" to DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(entry.lastPlayedEpochMs)))
    }
    if (entry.isFavorite) add("Favorito" to "Sim")
}

/**
 * Contracapa, como a de um DVD: arte desfocada ao fundo, a logo no alto, uma cena do jogo, a ficha
 * e o rodapé com o console. [height] é a altura natural da face: o texto acompanha.
 */
@Composable
internal fun CaseBack(entry: HubEntry, art: EntryArtworkBundle?, base: Color, height: Dp, modifier: Modifier) {
    val density = LocalDensity.current
    fun unit(fraction: Float, min: Dp): Dp = maxOf(height * fraction, min)
    fun sp(dp: Dp) = with(density) { dp.toSp() }
    val pad = unit(0.042f, 10.dp)
    Box(modifier.clip(FaceShape).background(lerp(base, Color.Black, 0.35f))) {
        if (art != null) {
            Image(art.ambientBitmap, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0x73000000), Color(0xD1000000)))))
        Column(Modifier.fillMaxSize().padding(pad), horizontalAlignment = Alignment.CenterHorizontally) {
            val titleH = unit(0.11f, 30.dp)
            Box(Modifier.fillMaxWidth().height(titleH), contentAlignment = Alignment.Center) {
                val logo = art?.logoBitmap
                if (logo != null) {
                    Image(logo, contentDescription = entry.title, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
                } else {
                    Text(
                        entry.title, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.ExtraBold,
                        fontSize = sp(unit(0.052f, 15.dp)), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center
                    )
                }
            }
            // A cena ocupa o que sobra acima da ficha (some se a tela for baixa demais).
            Box(Modifier.fillMaxWidth().weight(1f).padding(vertical = pad * 0.6f), contentAlignment = Alignment.Center) {
                val shot = art?.heroBitmap?.takeIf { art.hasRealHeroArt }
                if (shot != null) {
                    Image(
                        shot, contentDescription = null, contentScale = ContentScale.Crop,
                        modifier = Modifier.aspectRatio(16f / 9f).clip(RoundedCornerShape(8.dp)).border(1.dp, Color(0x59FFFFFF), RoundedCornerShape(8.dp))
                    )
                }
            }
            val text = sp(unit(0.029f, 10.dp))
            for ((key, value) in facts(entry)) {
                Row(Modifier.fillMaxWidth().padding(vertical = unit(0.008f, 2.dp)), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(key, color = Color(0x9EFFFFFF), fontFamily = PrismFonts.Outfit, fontSize = text, maxLines = 1)
                    Spacer(Modifier.weight(1f))
                    Text(value, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Bold, fontSize = text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Box(Modifier.fillMaxWidth().height(1.dp).background(Color(0x24FFFFFF)))
            }
            Spacer(Modifier.height(pad * 0.8f))
            val platform = entry.consolePlatform
            if (platform != null) {
                ConsolePlatformBadge(platform = platform, size = min(unit(0.05f, 16.dp).value, 28f).dp)
            } else {
                Text("ANDROID", color = Color(0xB3FFFFFF), fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.ExtraBold, fontSize = text, letterSpacing = text * 0.14f)
            }
        }
        Box(Modifier.fillMaxSize().border(1.dp, Color(0x59FFFFFF), FaceShape))
    }
}
