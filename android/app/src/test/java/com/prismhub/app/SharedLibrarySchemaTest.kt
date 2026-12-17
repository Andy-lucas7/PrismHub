package com.prismhub.app

import com.prismhub.app.model.ConsolePlatform
import com.prismhub.app.model.HubEntry
import com.prismhub.app.model.HubSection
import com.prismhub.app.model.SourceOrigin
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Keeps HubEntry in lockstep with shared/schema/library.schema.json, the contract the desktop app also reads.
 */
class SharedLibrarySchemaTest {

    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }

    private val schemaDir: File by lazy {
        val dir = System.getProperty("prismhub.sharedSchema")?.let(::File)
        assertTrue("shared/schema must exist", dir?.isDirectory == true)
        dir!!
    }

    private val defs: JsonObject by lazy {
        Json.parseToJsonElement(File(schemaDir, "library.schema.json").readText())
            .jsonObject["\$defs"]!!.jsonObject
    }

    private fun enumValues(name: String): Set<String> =
        defs[name]!!.jsonObject["enum"]!!.jsonArray.map { it.jsonPrimitive.content }.toSet()

    @Test
    fun hubEntryFieldsMatchSchema() {
        val encoded = json.encodeToJsonElement(HubEntry(id = "x", title = "x")).jsonObject.keys
        val schemaKeys = defs["HubEntry"]!!.jsonObject["properties"]!!.jsonObject.keys
        assertEquals(schemaKeys, encoded)
    }

    @Test
    fun enumsMatchSchema() {
        assertEquals(enumValues("HubSection"), HubSection.entries.map { it.name }.toSet())
        assertEquals(enumValues("SourceOrigin"), SourceOrigin.entries.map { it.name }.toSet())
        assertEquals(enumValues("ConsolePlatform"), ConsolePlatform.entries.map { it.name }.toSet())
    }

    @Test
    fun sharedExampleDecodes() {
        val entries = json.decodeFromString<List<HubEntry>>(
            File(schemaDir, "examples/library.example.json").readText()
        )
        assertEquals(2, entries.size)
        assertEquals(ConsolePlatform.PS2, entries[1].consolePlatform)
        assertEquals(0xFF18181F.toInt(), entries[0].primaryColorArgb)
    }
}
