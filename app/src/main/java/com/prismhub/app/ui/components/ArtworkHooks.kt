package com.prismhub.app.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import com.prismhub.app.model.HubEntry
import com.prismhub.app.ui.theme.PrismMotion

/**
 * How cards get their artwork: [request] asks for a (bounded, cached) decode when a card becomes visible,
 * [visible] tells which entries are on screen (their art is never evicted), and [fetching] are entries
 * whose online cover search is running (cards show a loading state for them).
 */
@Stable
class ArtworkHooks(
    val request: (HubEntry) -> Unit,
    val visible: (id: String, Boolean) -> Unit,
    val fetching: State<Set<String>>,
    /** Entries whose last download failed; the card offers "tentar de novo" for them. */
    val failed: State<Set<String>>,
    val retry: (HubEntry) -> Unit
)

val LocalArtworkHooks = staticCompositionLocalOf<ArtworkHooks?> { null }

/**
 * Requests [entry]'s artwork while this call site is composed: when the entry (its art paths) changes,
 * and again whenever the bounded cache has evicted it ([loaded] false).
 */
@Composable
fun RequestArtwork(entry: HubEntry, loaded: Boolean) {
    val hooks = LocalArtworkHooks.current ?: return
    DisposableEffect(hooks, entry.id) {
        hooks.visible(entry.id, true)
        onDispose { hooks.visible(entry.id, false) }
    }
    LaunchedEffect(entry) { hooks.request(entry) }
    LaunchedEffect(loaded) { if (!loaded) hooks.request(entry) }
}

/**
 * Art that was already there when the card appeared is simply drawn; art that arrives later fades
 * in instead of popping. Goes on the image; [present] says whether there is one.
 */
@Composable
fun lateArtFade(present: Boolean): Modifier {
    val shown = remember { Animatable(if (present) 1f else 0f) }
    LaunchedEffect(present) {
        if (present) shown.animateTo(1f, PrismMotion.baseTween()) else shown.snapTo(0f)
    }
    return Modifier.graphicsLayer { alpha = shown.value }
}
