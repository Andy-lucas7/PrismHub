package com.prismhub.app.ui.components

import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Menu
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Tv
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Storefront
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import com.prismhub.app.ui.GamesSubFilter
import androidx.compose.material.icons.rounded.Autorenew
import androidx.compose.material.icons.rounded.ViewWeek
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.VideogameAsset
import androidx.compose.material.icons.rounded.ViewCarousel
import androidx.compose.material.icons.rounded.ViewQuilt
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.input.InputMode
import com.prismhub.app.model.HubLayoutMode
import com.prismhub.app.model.HubSection
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion
import com.prismhub.app.ui.theme.PrismShapes
import kotlinx.coroutines.delay
import java.time.LocalTime
import java.time.format.DateTimeFormatter

val HubSection.icon: ImageVector
    get() = when (this) {
        HubSection.GAMES -> MIcons.Rounded.SportsEsports
        HubSection.EMULATORS -> MIcons.Rounded.Memory
        HubSection.HUBS -> MIcons.Rounded.Apps
        HubSection.CONSOLES -> MIcons.Rounded.Tv
    }

val HubLayoutMode.icon: ImageVector
    get() = when (this) {
        HubLayoutMode.PS5 -> MIcons.Rounded.ViewQuilt
        HubLayoutMode.CAROUSEL -> MIcons.Rounded.ViewCarousel
        HubLayoutMode.GRID -> MIcons.Rounded.GridView
        HubLayoutMode.SHELF -> MIcons.Rounded.ViewWeek
        HubLayoutMode.ORBIT -> MIcons.Rounded.Autorenew
    }

/** Hub-wide tool actions shared by the rail (landscape) and the top bar (portrait). */
class HubToolActions(
    val layoutMode: HubLayoutMode,
    val searchActive: Boolean,
    val onSearch: () -> Unit,
    val onAdd: () -> Unit,
    val onCycleLayout: () -> Unit,
    val onMenu: () -> Unit,
    /** Options menu (filters + layout + settings); null filters = section has none. */
    val menuOpen: Boolean = false,
    val onMenuOpenChange: (Boolean) -> Unit = {},
    val gamesFilter: GamesSubFilter? = null,
    val filterCounts: Map<GamesSubFilter, Int> = emptyMap(),
    val onFilter: (GamesSubFilter) -> Unit = {},
    val onSelectLayout: (HubLayoutMode) -> Unit = {}
)

/**
 * One "options" button instead of a row of filter chips + layout + menu buttons: filters,
 * layout and settings live in a dropdown so the content keeps the space.
 */
@Composable
fun HubOptionsMenu(tools: HubToolActions, size: androidx.compose.ui.unit.Dp) {
    Box {
        GlassIconButton(
            MIcons.Rounded.Tune, "Opções", { tools.onMenuOpenChange(!tools.menuOpen) },
            size = size, hint = ControllerAction.OPEN_SETTINGS,
            active = tools.menuOpen || (tools.gamesFilter != null && tools.gamesFilter != GamesSubFilter.ALL)
        )
        DropdownMenu(
            expanded = tools.menuOpen,
            onDismissRequest = { tools.onMenuOpenChange(false) },
            shape = PrismShapes.Tile,
            containerColor = Color(0xF2141418),
            border = androidx.compose.foundation.BorderStroke(1.dp, PrismColors.GlassBorderStrong),
            modifier = Modifier.widthIn(min = 220.dp)
        ) {
            if (tools.gamesFilter != null) {
                MenuHeader("MOSTRAR")
                GamesSubFilter.entries.forEach { f ->
                    MenuRow(
                        icon = when (f) {
                            GamesSubFilter.ALL -> MIcons.Rounded.Apps
                            GamesSubFilter.STORE -> MIcons.Rounded.Storefront
                            GamesSubFilter.RECOMP_PORTS -> MIcons.Rounded.Memory
                            GamesSubFilter.FAVORITES -> MIcons.Rounded.Star
                        },
                        label = f.label,
                        trailing = (tools.filterCounts[f] ?: 0).toString(),
                        selected = f == tools.gamesFilter,
                        onClick = { tools.onFilter(f); tools.onMenuOpenChange(false) }
                    )
                }
                HorizontalDivider(color = PrismColors.GlassBorder, modifier = Modifier.padding(vertical = 4.dp))
            }
            MenuRow(
                icon = MIcons.Rounded.Settings,
                label = "Configurações",
                trailing = null,
                selected = false,
                onClick = { tools.onMenuOpenChange(false); tools.onMenu() }
            )
        }
    }
}

/**
 * The hub style button: a tap switches to the next style, holding it opens a popup
 * with every style.
 */
@Composable
fun HubLayoutMenu(tools: HubToolActions, size: androidx.compose.ui.unit.Dp) {
    var open by remember { mutableStateOf(false) }
    Box {
        GlassIconButton(
            tools.layoutMode.icon, "Estilo: ${tools.layoutMode.label}", tools.onCycleLayout,
            size = size, hint = ControllerAction.CYCLE_LAYOUT, active = open,
            onLongClick = { open = true }
        )
        DropdownMenu(
            expanded = open,
            onDismissRequest = { open = false },
            shape = PrismShapes.Tile,
            containerColor = Color(0xF2141418),
            border = androidx.compose.foundation.BorderStroke(1.dp, PrismColors.GlassBorderStrong),
            modifier = Modifier.widthIn(min = 200.dp)
        ) {
            MenuHeader("ESTILO DO HUB")
            HubLayoutMode.entries.forEach { m ->
                MenuRow(
                    icon = m.icon,
                    label = m.label,
                    trailing = null,
                    selected = m == tools.layoutMode,
                    onClick = { tools.onSelectLayout(m); open = false }
                )
            }
        }
    }
}

@Composable
private fun MenuHeader(text: String) {
    Text(
        text,
        color = PrismColors.MutedZinc,
        fontFamily = PrismFonts.JetBrainsMono,
        fontSize = 9.sp,
        letterSpacing = 1.sp,
        modifier = Modifier.padding(start = 14.dp, top = 8.dp, bottom = 2.dp)
    )
}

@Composable
private fun MenuRow(icon: ImageVector, label: String, trailing: String?, selected: Boolean, onClick: () -> Unit) {
    DropdownMenuItem(
        text = {
            Text(
                label,
                color = PrismColors.PureWhite,
                fontFamily = PrismFonts.Inter,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                fontSize = 13.sp
            )
        },
        leadingIcon = { Icon(icon, null, tint = if (selected) PrismColors.PureWhite else PrismColors.MutedZinc, modifier = Modifier.size(18.dp)) },
        trailingIcon = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (trailing != null) Text(trailing, color = PrismColors.MutedZinc, fontFamily = PrismFonts.JetBrainsMono, fontSize = 11.sp)
                if (selected) Icon(MIcons.Rounded.Check, null, tint = PrismColors.PureWhite, modifier = Modifier.size(16.dp))
            }
        },
        onClick = onClick
    )
}

@Composable
fun PrismBrandMark(modifier: Modifier = Modifier, size: androidx.compose.ui.unit.Dp = 22.dp) {
    Canvas(modifier = modifier.size(size)) {
        val w = this.size.width
        val h = this.size.height
        val hex = Path().apply {
            moveTo(w * 0.5f, h * 0.06f)
            lineTo(w * 0.92f, h * 0.30f)
            lineTo(w * 0.92f, h * 0.70f)
            lineTo(w * 0.5f, h * 0.94f)
            lineTo(w * 0.08f, h * 0.70f)
            lineTo(w * 0.08f, h * 0.30f)
            close()
        }
        drawPath(hex, color = Color.White, style = Stroke(width = w * 0.1f))
        val inner = Path().apply {
            moveTo(w * 0.5f, h * 0.30f)
            lineTo(w * 0.70f, h * 0.50f)
            lineTo(w * 0.5f, h * 0.70f)
            lineTo(w * 0.30f, h * 0.50f)
            close()
        }
        drawPath(inner, color = Color.White)
    }
}

/**
 * Landscape navigation rail (reference: left icon rail): brand on top, sections in a glass
 * capsule (L1/R1 or Q/E hints), tools at the bottom with their own hints.
 */
@Composable
fun HubNavRail(
    section: HubSection,
    onSelectSection: (HubSection) -> Unit,
    tools: HubToolActions,
    modifier: Modifier = Modifier
) {
    val mode = LocalInputMode.current
    Column(
        modifier = modifier
            .fillMaxHeight()
            .width(72.dp)
            .padding(vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(PrismShapes.Pill)
                .background(Color(0x1FFFFFFF))
                .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill),
            contentAlignment = Alignment.Center
        ) { PrismBrandMark(size = 18.dp) }

        Spacer(Modifier.weight(1f))

        // Sections (reference: glass capsule); search, layout and menu live in the top bar
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            if (mode != InputMode.TOUCH) KeyHint(ControllerAction.PREV_SECTION)
            Column(
                modifier = Modifier
                    .clip(PrismShapes.Pill)
                    .background(Color(0x99101013))
                    .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill)
                    .padding(4.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp)
            ) {
                HubSection.entries.forEach { sec ->
                    RailSectionButton(section = sec, active = sec == section, onClick = { onSelectSection(sec) })
                }
            }
            if (mode != InputMode.TOUCH) KeyHint(ControllerAction.NEXT_SECTION)
        }

        Spacer(Modifier.weight(1f))

        GlassIconButton(MIcons.Rounded.Add, "Adicionar jogo", tools.onAdd, size = 40.dp, hint = ControllerAction.ADD_GAME_APK)
        GlassIconButton(MIcons.Rounded.Settings, "Configurações", tools.onMenu, size = 40.dp)
    }
}

@Composable
private fun RailSectionButton(section: HubSection, active: Boolean, onClick: () -> Unit) {
    val bg by animateColorAsState(if (active) PrismColors.PureWhite else Color.Transparent, tween(PrismMotion.Duration.FAST), label = "RailBg")
    val fg by animateColorAsState(if (active) PrismColors.PureBlack else PrismColors.SubtleLight, tween(PrismMotion.Duration.FAST), label = "RailFg")
    Box(
        modifier = Modifier
            .size(42.dp)
            .clip(PrismShapes.Pill)
            .background(bg)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Icon(section.icon, contentDescription = section.label, tint = fg, modifier = Modifier.size(20.dp))
    }
}

/**
 * Portrait dock (reference: bottom icon dock): sections with icon + name, hints at the ends.
 */
@Composable
fun HubNavDock(
    section: HubSection,
    onSelectSection: (HubSection) -> Unit,
    modifier: Modifier = Modifier
) {
    val mode = LocalInputMode.current
    Row(
        modifier = modifier
            .clip(PrismShapes.Pill)
            .background(Color(0xE6101013))
            .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill)
            .padding(horizontal = 6.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp)
    ) {
        if (mode != InputMode.TOUCH) KeyHint(ControllerAction.PREV_SECTION, Modifier.padding(horizontal = 4.dp))
        HubSection.entries.forEach { sec ->
            val active = sec == section
            val bg by animateColorAsState(if (active) PrismColors.PureWhite else Color.Transparent, tween(PrismMotion.Duration.FAST), label = "DockBg")
            val fg by animateColorAsState(if (active) PrismColors.PureBlack else PrismColors.SubtleLight, tween(PrismMotion.Duration.FAST), label = "DockFg")
            Row(
                modifier = Modifier
                    .clip(PrismShapes.Pill)
                    .background(bg)
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { onSelectSection(sec) }
                    .padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(sec.icon, contentDescription = sec.label, tint = fg, modifier = Modifier.size(19.dp))
                AnimatedVisibility(
                    visible = active,
                    enter = fadeIn(tween(PrismMotion.Duration.FAST)) + expandHorizontally(),
                    exit = fadeOut(tween(PrismMotion.Duration.INSTANT)) + shrinkHorizontally()
                ) {
                    Text(sec.label, color = fg, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.SemiBold, fontSize = 13.sp, maxLines = 1)
                }
            }
        }
        if (mode != InputMode.TOUCH) KeyHint(ControllerAction.NEXT_SECTION, Modifier.padding(horizontal = 4.dp))
    }
}

/**
 * Top bar: title (landscape: current section; portrait: brand), optional search field,
 * clock + controller status; in portrait it also carries the tool buttons.
 */
@Composable
fun HubTopBar(
    isLandscape: Boolean,
    title: String,
    subtitle: String?,
    connectedController: String?,
    tools: HubToolActions,
    searchVisible: Boolean,
    searchQuery: String,
    onSearchChange: (String) -> Unit,
    onCloseSearch: () -> Unit,
    onSearchFocusChanged: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    Column(modifier = modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            if (!isLandscape) PrismBrandMark(size = 22.dp)
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = title,
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = if (isLandscape) 20.sp else 19.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                if (subtitle != null) {
                    Text(subtitle, color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontWeight = FontWeight.Medium, fontSize = 11.sp, maxLines = 1)
                }
            }
            if (isLandscape && searchVisible) {
                HubSearchField(
                    query = searchQuery,
                    onQueryChange = onSearchChange,
                    onClose = onCloseSearch,
                    onFocusChanged = onSearchFocusChanged,
                    modifier = Modifier.widthIn(min = 220.dp, max = 360.dp)
                )
            }
            if (isLandscape) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    GlassIconButton(MIcons.Rounded.Search, "Buscar", tools.onSearch, size = 38.dp, hint = ControllerAction.OPEN_SEARCH, active = tools.searchActive)
                    HubLayoutMenu(tools, size = 38.dp)
                    HubOptionsMenu(tools, size = 38.dp)
                }
                StatusCluster(connectedController)
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(0.dp), verticalAlignment = Alignment.CenterVertically) {
                    GlassIconButton(MIcons.Rounded.Search, "Buscar", tools.onSearch, size = 36.dp, hint = ControllerAction.OPEN_SEARCH, active = tools.searchActive)
                    HubLayoutMenu(tools, size = 36.dp)
                    GlassIconButton(MIcons.Rounded.Add, "Adicionar jogo", tools.onAdd, size = 36.dp, hint = ControllerAction.ADD_GAME_APK)
                    HubOptionsMenu(tools, size = 36.dp)
                }
            }
        }
        if (!isLandscape && searchVisible) {
            HubSearchField(
                query = searchQuery,
                onQueryChange = onSearchChange,
                onClose = onCloseSearch,
                onFocusChanged = onSearchFocusChanged,
                modifier = Modifier.fillMaxWidth()
            )
        }
    }
}

@Composable
private fun StatusCluster(connectedController: String?) {
    val time by produceState(initialValue = nowLabel()) {
        while (true) {
            value = nowLabel()
            delay(15_000L)
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (connectedController != null) {
            Row(
                modifier = Modifier
                    .clip(PrismShapes.Pill)
                    .background(Color(0x1FFFFFFF))
                    .border(1.dp, PrismColors.GlassBorder, PrismShapes.Pill)
                    .padding(horizontal = 10.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(MIcons.Rounded.SportsEsports, null, tint = PrismColors.PureWhite, modifier = Modifier.size(15.dp))
                Text(
                    connectedController,
                    color = PrismColors.SubtleLight,
                    fontFamily = PrismFonts.Inter,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.widthIn(max = 140.dp)
                )
            }
        }
        Text(time, color = PrismColors.PureWhite, fontFamily = PrismFonts.Outfit, fontWeight = FontWeight.Medium, fontSize = 17.sp)
    }
}

private fun nowLabel(): String = LocalTime.now().format(DateTimeFormatter.ofPattern("HH:mm"))

@Composable
fun HubSearchField(
    query: String,
    onQueryChange: (String) -> Unit,
    onClose: () -> Unit,
    onFocusChanged: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val focusRequester = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    LaunchedEffect(Unit) { runCatching { focusRequester.requestFocus() } }
    Row(
        modifier = modifier
            .clip(PrismShapes.Pill)
            .background(Color(0xD9141418))
            .border(1.dp, PrismColors.GlassBorderStrong, PrismShapes.Pill)
            .padding(start = 14.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Icon(MIcons.Rounded.Search, null, tint = PrismColors.MutedZinc, modifier = Modifier.size(17.dp))
        Box(modifier = Modifier.weight(1f)) {
            if (query.isEmpty()) {
                Text("Buscar jogos, emuladores, consoles…", color = PrismColors.MutedZinc, fontFamily = PrismFonts.Inter, fontSize = 13.sp, maxLines = 1)
            }
            BasicTextField(
                value = query,
                onValueChange = onQueryChange,
                singleLine = true,
                textStyle = TextStyle(color = PrismColors.PureWhite, fontFamily = PrismFonts.Inter, fontSize = 13.sp),
                cursorBrush = SolidColor(PrismColors.PureWhite),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                // Enter/Search hands control back to the hub (arrows move the selection again)
                keyboardActions = KeyboardActions(onSearch = { focusManager.clearFocus() }),
                modifier = Modifier
                    .fillMaxWidth()
                    .focusRequester(focusRequester)
                    .onFocusChanged { onFocusChanged(it.isFocused) }
            )
        }
        KeyHint(ControllerAction.BACK_OR_DISMISS)
        Box(
            modifier = Modifier
                .size(26.dp)
                .clip(PrismShapes.Pill)
                .clickable(onClick = onClose),
            contentAlignment = Alignment.Center
        ) {
            Icon(MIcons.Rounded.Close, "Fechar busca", tint = PrismColors.MutedZinc, modifier = Modifier.size(16.dp))
        }
    }
}
