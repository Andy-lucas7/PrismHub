package com.prismhub.app

import com.prismhub.app.data.ArtworkBudget
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ArtworkBudgetTest {
    @Test
    fun `past the limit the least recently used goes first`() {
        val b = ArtworkBudget<String>(300)
        b.put("a", "A", 100)
        b.put("b", "B", 100)
        b.put("c", "C", 100)
        b["a"] // used again: now b is the oldest
        b.put("d", "D", 100)
        assertNotNull(b["a"])
        assertNull(b["b"])
        assertEquals(300, b.usedKb)
        assertEquals(listOf("b"), b.drainEvicted())
        assertTrue(b.drainEvicted().isEmpty())
    }

    @Test
    fun `what is on screen is never evicted`() {
        val b = ArtworkBudget<String>(200)
        b.put("a", "A", 100)
        b.show("a")
        b.show("a") // the same game in the layout that enters and in the one that leaves
        b.hide("a")
        b.put("b", "B", 100)
        b.put("c", "C", 100)
        assertNotNull(b["a"])
        assertNull(b["b"])
        b.trimToScreen()
        assertNotNull(b["a"])
        assertNull(b["c"])
        b.hide("a")
        b.trimToScreen()
        assertNull(b["a"])
        assertEquals(0, b.usedKb)
    }

    @Test
    fun `a picture bigger than the limit still shows`() {
        val b = ArtworkBudget<String>(100)
        b.put("big", "B", 500)
        assertNotNull(b["big"])
        b.put("next", "N", 50)
        assertNull(b["big"])
        assertEquals(50, b.usedKb)
    }

    @Test
    fun `replacing an entry counts it once and takes it off the evicted list`() {
        val b = ArtworkBudget<String>(100)
        b.put("a", "A", 80)
        b.put("b", "B", 80) // evicts a
        b.put("a", "A2", 60) // evicts b, a is back
        b.put("a", "A3", 40)
        assertEquals("A3", b["a"])
        assertEquals(40, b.usedKb)
        assertEquals(listOf("b"), b.drainEvicted())
    }

    @Test
    fun `preloading stops before it would only evict`() {
        val b = ArtworkBudget<String>(800)
        assertTrue(b.hasRoom())
        b.put("a", "A", 700)
        assertFalse(b.hasRoom())
    }
}
