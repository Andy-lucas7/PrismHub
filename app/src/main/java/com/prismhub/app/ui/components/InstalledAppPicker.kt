package com.prismhub.app.ui.components

import android.content.Context
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Android
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.prismhub.app.data.ApkArchiveInspector
import com.prismhub.app.data.LaunchableAppCandidate
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismShapes
import com.prismhub.app.ui.theme.frostedChrome
import com.prismhub.app.ui.theme.pressScale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Small in-memory cache of launcher icons, shared by the picker, emulator chips and summaries. */
object AppIconCache {
    private val cache = object : LruCache<String, ImageBitmap>(160) {}

    fun peek(pkg: String): ImageBitmap? = cache.get(pkg)

    suspend fun load(context: Context, pkg: String): ImageBitmap? {
        cache.get(pkg)?.let { return it }
        return withContext(Dispatchers.IO) {
            runCatching {
                val drawable = context.packageManager.getApplicationIcon(pkg)
                ApkArchiveInspector.drawableToBitmap(drawable, targetSize = 144).asImageBitmap()
            }.getOrNull()?.also { cache.put(pkg, it) }
        }
    }
}

/** Launcher icon of an installed package (rounded), with a neutral placeholder while loading. */
@Composable
fun AppIcon(
    packageName: String?,
    modifier: Modifier = Modifier,
    size: Dp = 44.dp
) {
    val ctx = LocalContext.current
    val icon by produceState(initialValue = packageName?.let { AppIconCache.peek(it) }, packageName) {
        if (packageName != null && value == null) value = AppIconCache.load(ctx, packageName)
    }
    val shape = androidx.compose.foundation.shape.RoundedCornerShape(size * 0.26f)
    Box(
        modifier = modifier
            .size(size)
            .clip(shape)
            .background(PrismColors.SurfaceElevated),
        contentAlignment = Alignment.Center
    ) {
        val bmp = icon
        if (bmp != null) {
            Image(bitmap = bmp, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        } else {
            Icon(MIcons.Rounded.Android, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(size * 0.5f))
        }
    }
}

private enum class PickerFilter(val label: String) { GAMES("Jogos"), ALL("Todos os apps") }

/**
 * Full sheet to link an installed app to a card: searchable icon grid, games first,
 * shows the store/sideload origin and which apps are already in the library.
 */
@Composable
fun InstalledAppPickerDialog(
    candidates: List<LaunchableAppCandidate>?,
    alreadyInLibrary: Set<String>,
    onPick: (LaunchableAppCandidate) -> Unit,
    onDismiss: () -> Unit
) {
    var query by remember { mutableStateOf("") }
    var filter by remember { mutableStateOf(PickerFilter.GAMES) }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color(0xC8000000))
                .statusBarsPadding()
                .navigationBarsPadding()
                .imePadding()
                .padding(12.dp),
            contentAlignment = Alignment.Center
        ) {
            Column(
                modifier = Modifier
                    .widthIn(max = 720.dp)
                    .fillMaxWidth()
                    .fillMaxHeight(0.92f)
                    .frostedChrome(shape = PrismShapes.Card, dense = true, elevation = 24.dp, borderColor = PrismColors.GlassBorderStrong)
                    .padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Escolher app instalado", color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.SemiBold, fontSize = 19.sp)
                        Text("Jogos, ports e launchers deste aparelho", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 12.sp)
                    }
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(PrismShapes.Pill)
                            .background(PrismColors.GlassFill)
                            .clickable(onClick = onDismiss),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(MIcons.Rounded.Close, "Fechar", tint = PrismColors.PureWhite, modifier = Modifier.size(18.dp))
                    }
                }

                // Search
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(PrismShapes.Pill)
                        .background(PrismColors.GlassFill)
                        .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill)
                        .padding(horizontal = 14.dp, vertical = 11.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Icon(MIcons.Rounded.Search, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(17.dp))
                    Box(modifier = Modifier.weight(1f)) {
                        if (query.isEmpty()) {
                            Text("Buscar por nome ou pacote", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 14.sp)
                        }
                        BasicTextField(
                            value = query,
                            onValueChange = { query = it },
                            singleLine = true,
                            textStyle = TextStyle(color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 14.sp),
                            cursorBrush = SolidColor(PrismColors.PureWhite),
                            modifier = Modifier.fillMaxWidth()
                        )
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PickerFilter.entries.forEach { f ->
                        val active = f == filter
                        Text(
                            text = f.label,
                            color = if (active) PrismColors.PureBlack else PrismColors.OffWhite,
                            fontFamily = PrismFonts.Inter,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                            fontSize = 12.sp,
                            modifier = Modifier
                                .clip(PrismShapes.Pill)
                                .background(if (active) PrismColors.PureWhite else PrismColors.GlassFill)
                                .border(1.dp, if (active) PrismColors.PureWhite else PrismColors.GlassBorder, PrismShapes.Pill)
                                .clickable { filter = f }
                                .padding(horizontal = 14.dp, vertical = 7.dp)
                        )
                    }
                }

                if (candidates == null) {
                    Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = PrismColors.PureWhite, strokeWidth = 2.dp, modifier = Modifier.size(28.dp))
                    }
                } else {
                    val q = query.trim()
                    val shown = remember(candidates, q, filter) {
                        candidates.filter { c ->
                            (filter == PickerFilter.ALL || c.isCategoryGame || c.packageName in alreadyInLibrary) &&
                                (q.isEmpty() || c.label.contains(q, true) || c.packageName.contains(q, true))
                        }
                    }
                    if (shown.isEmpty()) {
                        Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                            Text(
                                text = if (filter == PickerFilter.GAMES) "Nenhum jogo encontrado.\nToque em \"Todos os apps\" para ver ports e launchers." else "Nenhum app encontrado.",
                                color = PrismColors.MutedZinc,
                                fontFamily = PrismFonts.Inter,
                                fontSize = 13.sp,
                                textAlign = TextAlign.Center
                            )
                        }
                    } else {
                        LazyVerticalGrid(
                            columns = GridCells.Adaptive(minSize = 96.dp),
                            contentPadding = PaddingValues(vertical = 4.dp),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                            modifier = Modifier.weight(1f).fillMaxWidth()
                        ) {
                            items(shown, key = { it.packageName }) { cand ->
                                PickerTile(
                                    candidate = cand,
                                    inLibrary = cand.packageName in alreadyInLibrary,
                                    onClick = { onPick(cand) }
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PickerTile(
    candidate: LaunchableAppCandidate,
    inLibrary: Boolean,
    onClick: () -> Unit
) {
    val inter = remember { MutableInteractionSource() }
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .aspectRatio(0.82f)
            .pressScale(inter)
            .clip(PrismShapes.Tile)
            .background(PrismColors.GlassFill)
            .border(1.dp, PrismColors.GlassBorder, PrismShapes.Tile)
            .clickable(interactionSource = inter, indication = null, onClick = onClick)
            .padding(10.dp)
    ) {
        Column(
            modifier = Modifier.fillMaxSize(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically)
        ) {
            AppIcon(packageName = candidate.packageName, size = 52.dp)
            Text(
                text = candidate.label,
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Inter,
                fontWeight = FontWeight.Medium,
                fontSize = 12.sp,
                maxLines = 2,
                textAlign = TextAlign.Center,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = if (candidate.isOfficialStore) "LOJA" else "SIDELOAD",
                color = PrismColors.MutedZinc,
                fontFamily = PrismFonts.JetBrainsMono,
                fontSize = 9.sp
            )
        }
        if (inLibrary) {
            Icon(
                MIcons.Rounded.CheckCircle,
                contentDescription = "Já na biblioteca",
                tint = PrismColors.PureWhite,
                modifier = Modifier.align(Alignment.TopEnd).size(16.dp)
            )
        }
    }
}
