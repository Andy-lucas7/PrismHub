package com.prismhub.app.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import com.prismhub.app.model.HubEntry

/**
 * How cards get their artwork: [request] asks for a (bounded, cached) decode when a card becomes visible,
 * [fetchingIds] are entries whose online cover search is running (cards show a loading state for them).
 */
@Immutable
class ArtworkHooks(
    val request: (HubEntry) -> Unit,
    val fetchingIds: Set<String>,
    /** Entries whose last download failed; the card offers "tentar de novo" for them. */
    val failedIds: Set<String> = emptySet(),
    val retry: (HubEntry) -> Unit = {}
)

val LocalArtworkHooks = compositionLocalOf<ArtworkHooks?> { null }

/**
 * Requests [entry]'s artwork while this call site is composed: when the entry (its art paths) changes,
 * and again whenever the bounded cache has evicted it ([loaded] false).
 */
@Composable
fun RequestArtwork(entry: HubEntry, loaded: Boolean) {
    val hooks = LocalArtworkHooks.current ?: return
    LaunchedEffect(entry) { hooks.request(entry) }
    LaunchedEffect(loaded) { if (!loaded) hooks.request(entry) }
}
