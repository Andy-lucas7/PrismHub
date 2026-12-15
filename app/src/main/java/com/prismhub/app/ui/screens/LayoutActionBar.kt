package com.prismhub.app.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons as MIcons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.prismhub.app.data.EntryArtworkBundle
import com.prismhub.app.input.ControllerAction
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.components.GlassIconButton
import com.prismhub.app.ui.components.PrimaryPillButton
import com.prismhub.app.ui.components.gamePrimaryColor
import com.prismhub.app.ui.components.labelAccent
import com.prismhub.app.ui.theme.PrismColors
import com.prismhub.app.ui.theme.PrismFonts
import com.prismhub.app.ui.theme.PrismMotion

/** Height every layout reserves for [LayoutActionBar]: the rest goes to the games. */
val LayoutActionBarHeight: Dp = 56.dp

/**
 * One slim bar shared by Carrossel, Estante and Órbita: name + origin on the left, the three
 * actions on the right. Keeps the content area as large as possible.
 */
@Composable
fun LayoutActionBar(
    entry: HubEntry,
    artworks: Map<String, EntryArtworkBundle>,
    onLaunch: (HubEntry) -> Unit,
    onEditArtwork: (HubEntry) -> Unit,
    onToggleFavorite: ((HubEntry) -> Unit)?,
    modifier: Modifier = Modifier,
    position: String? = null,
    /** Platform logo to the right of the name (off where the card already shows it). */
    showPlatform: Boolean = true
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(LayoutActionBarHeight),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        AnimatedContent(
            targetState = entry,
            contentKey = { it.id },
            transitionSpec = { fadeIn(PrismMotion.baseTween()) togetherWith fadeOut(PrismMotion.fastTween()) },
            label = "ActionBarTitle",
            modifier = Modifier.weight(1f)
        ) { e ->
            // Name, then to its right (centred on it) the platform logo or the PORT / APK tags
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    e.title,
                    color = PrismColors.PureWhite,
                    fontFamily = PrismFonts.Outfit,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 19.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false)
                )
                val plat = e.consolePlatform
                if (plat != null) {
                    if (showPlatform) com.prismhub.app.ui.components.ConsolePlatformBadge(plat, size = 24.dp)
                } else {
                    val tags = entryOriginTags(e)
                    if (tags.isNotEmpty()) com.prismhub.app.ui.theme.PrismTagRow(tags)
                }
            }
        }
        if (onToggleFavorite != null) {
            GlassIconButton(
                if (entry.isFavorite) MIcons.Rounded.Star else MIcons.Rounded.StarBorder,
                if (entry.isFavorite) "Remover dos favoritos" else "Favoritar",
                onClick = { onToggleFavorite(entry) },
                size = 40.dp, hint = ControllerAction.TOGGLE_FAVORITE, active = entry.isFavorite
            )
        }
        GlassIconButton(
            MIcons.Rounded.MoreHoriz, "Detalhes",
            onClick = { onEditArtwork(entry) },
            size = 40.dp, hint = ControllerAction.EDIT_STEAM_ARTWORK
        )
        val needsInstall = !entry.isInstalled && !entry.apkPathOrUri.isNullOrBlank()
        PrimaryPillButton(
            label = if (needsInstall) "Instalar" else "Jogar",
            icon = if (needsInstall) MIcons.Rounded.Download else MIcons.Rounded.PlayArrow,
            onClick = { onLaunch(entry) },
            hint = ControllerAction.PRIMARY_LAUNCH
        )
    }
}
