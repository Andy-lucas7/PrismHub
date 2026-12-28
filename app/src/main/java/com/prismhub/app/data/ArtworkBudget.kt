package com.prismhub.app.data

import androidx.compose.runtime.MutableState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateOf

/**
 * Which decoded artwork stays in memory: least recently used goes first once [limitKb] is passed,
 * except what is on screen now, which is never taken away (it would only be decoded again at once).
 */
internal class ArtworkBudget<T : Any>(var limitKb: Int) {
    private class Slot<T>(val value: T, val costKb: Int)

    private val slots = LinkedHashMap<String, Slot<T>>(32, 0.75f, true)
    private val onScreen = HashMap<String, Int>()
    private val evicted = HashSet<String>()

    var usedKb = 0
        private set

    @Synchronized
    operator fun get(id: String): T? = slots[id]?.value

    @Synchronized
    fun put(id: String, value: T, costKb: Int) {
        val cost = costKb.coerceAtLeast(1)
        slots.put(id, Slot(value, cost))?.let { usedKb -= it.costKb }
        usedKb += cost
        evicted -= id
        trim(limitKb, keep = id)
    }

    /** Several cards of the same entry may be on screen at once (during a transition): they are counted. */
    @Synchronized
    fun show(id: String) {
        onScreen[id] = (onScreen[id] ?: 0) + 1
    }

    @Synchronized
    fun hide(id: String) {
        val n = (onScreen[id] ?: return) - 1
        if (n > 0) onScreen[id] = n else onScreen -= id
    }

    /** Frees everything that is not on screen. */
    @Synchronized
    fun trimToScreen() = trim(0, keep = null)

    /** True while another picture of a typical size still fits: preloading past it would only evict. */
    @Synchronized
    fun hasRoom(): Boolean = usedKb < limitKb - limitKb / 8

    /** Ids dropped since the last call and not loaded again meanwhile. */
    @Synchronized
    fun drainEvicted(): List<String> = evicted.toList().also { evicted.clear() }

    @Synchronized
    fun clear() {
        slots.clear()
        evicted.clear()
        usedKb = 0
    }

    private fun trim(toKb: Int, keep: String?) {
        if (usedKb <= toKb) return
        val it = slots.entries.iterator()
        while (usedKb > toKb && it.hasNext()) {
            val (id, slot) = it.next()
            if (id == keep || id in onScreen) continue
            it.remove()
            usedKb -= slot.costKb
            evicted += id
        }
    }
}

/**
 * The artwork the UI may draw, by entry id. Each id is its own observable value, so a cover that
 * arrives redraws the places that show that game instead of the whole hub. Main thread only.
 */
@Stable
class ArtworkTable {
    private val slots = HashMap<String, MutableState<EntryArtworkBundle?>>()

    operator fun get(id: String): EntryArtworkBundle? = slot(id).value

    internal operator fun set(id: String, bundle: EntryArtworkBundle?) {
        slot(id).value = bundle
    }

    internal fun retain(ids: Set<String>) {
        for ((id, state) in slots) if (id !in ids) state.value = null
    }

    private fun slot(id: String) = slots.getOrPut(id) { mutableStateOf(null) }
}
