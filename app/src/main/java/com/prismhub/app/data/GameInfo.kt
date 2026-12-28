package com.prismhub.app.data

import android.content.Context
import androidx.compose.runtime.mutableStateMapOf
import com.prismhub.app.model.HubEntry
import java.io.File
import java.net.URLEncoder
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject

/*
 * Ficha do jogo para a contracapa, o mesmo do PC (`info.rs`): Steam (appdetails) e Wikidata,
 * sem conta nem chave, guardada em `info.json`. Nada bloqueia: [GameInfoStore.get] devolve o que
 * há (observável pelo Compose) e [GameInfoStore.request] busca o resto em segundo plano.
 */

data class GameInfo(
    val developer: String = "",
    val publisher: String = "",
    val released: String = "",
    val genres: String = "",
    val about: String = ""
) {
    /** Completa os campos vazios com os de [o]. */
    fun fill(o: GameInfo) = GameInfo(
        developer.ifEmpty { o.developer },
        publisher.ifEmpty { o.publisher },
        released.ifEmpty { o.released },
        genres.ifEmpty { o.genres },
        about.ifEmpty { o.about }
    )
}

object GameInfoStore {
    private val map = mutableStateMapOf<String, GameInfo>()
    private val asked: MutableSet<String> = ConcurrentHashMap.newKeySet()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val disk = Mutex()
    private var saved: JSONObject? = null

    /** O título entra na chave: renomear o jogo refaz a busca. */
    private fun key(entry: HubEntry) = "${entry.id}|${entry.title}"

    fun get(entry: HubEntry): GameInfo? = map[key(entry)]

    /** Carrega do disco ou, na primeira vez, busca na rede. Sem resposta, tenta na próxima abertura. */
    fun request(context: Context, entry: HubEntry) {
        val key = key(entry)
        if (!asked.add(key)) return
        val file = File(context.applicationContext.filesDir, "info.json")
        scope.launch {
            val stored = disk.withLock { load(file).optJSONObject(key) }
            if (stored != null) {
                map[key] = fromJson(stored)
                return@launch
            }
            val info = fetch(entry) ?: return@launch
            map[key] = info
            disk.withLock {
                val all = load(file).put(key, toJson(info))
                runCatching { file.writeText(all.toString()) }
            }
        }
    }

    private fun load(file: File): JSONObject =
        saved ?: (runCatching { JSONObject(file.readText()) }.getOrNull() ?: JSONObject()).also { saved = it }

    private fun toJson(i: GameInfo) = JSONObject()
        .put("developer", i.developer)
        .put("publisher", i.publisher)
        .put("released", i.released)
        .put("genres", i.genres)
        .put("about", i.about)

    private fun fromJson(o: JSONObject) = GameInfo(
        o.optString("developer"), o.optString("publisher"), o.optString("released"),
        o.optString("genres"), o.optString("about")
    )

    private fun fetch(entry: HubEntry): GameInfo? {
        val byTitle = {
            OnlineArtworkFetcher.buildTitleQueries(entry.title).take(2)
                .firstNotNullOfOrNull { OnlineArtworkFetcher.findSteamAppId(it) }
                ?.let(::steam)
        }
        val wiki = { wikidata(entry.title) }
        // Nos jogos de console a Wikidata vem primeiro: a página da Steam fala da versão de PC.
        val (a, b) = if (entry.consolePlatform != null) wiki() to byTitle() else byTitle() to wiki()
        return if (a != null) a.fill(b ?: GameInfo()) else b
    }

    private fun clean(s: String) = s
        .replace("&quot;", "\"").replace("&amp;", "&").replace("&#39;", "'")
        .replace("&reg;", "®").replace("&trade;", "™").trim()

    private fun steam(appId: Int): GameInfo? {
        val body = OnlineArtworkFetcher.httpGetString(
            "https://store.steampowered.com/api/appdetails?appids=$appId&l=brazilian&cc=br",
            OnlineArtworkFetcher.API_UA
        ) ?: return null
        return runCatching {
            val d = JSONObject(body).optJSONObject(appId.toString())?.optJSONObject("data")
                ?: return@runCatching GameInfo()
            fun list(name: String, field: String? = null): String {
                val array = d.optJSONArray(name) ?: return ""
                return (0 until minOf(array.length(), 3))
                    .map { clean(if (field == null) array.optString(it) else array.optJSONObject(it)?.optString(field).orEmpty()) }
                    .filter { it.isNotEmpty() }
                    .joinToString(", ")
            }
            GameInfo(
                developer = list("developers"),
                publisher = list("publishers"),
                released = clean(d.optJSONObject("release_date")?.optString("date").orEmpty()),
                genres = list("genres", "description"),
                about = clean(d.optString("short_description"))
            )
        }.getOrNull()
    }

    private fun wikidata(title: String): GameInfo? {
        val name = title.replace(" - ", ": ").replace('"', ' ').replace('\\', ' ')
        val query = """SELECT ?item ?devLabel ?pubLabel ?genreLabel ?date WHERE {
SERVICE wikibase:mwapi { bd:serviceParam wikibase:endpoint "www.wikidata.org"; wikibase:api "EntitySearch"; mwapi:search "$name"; mwapi:language "en". ?item wikibase:apiOutputItem mwapi:item. ?n wikibase:apiOrdinal true. }
?item wdt:P31 wd:Q7889.
OPTIONAL { ?item wdt:P178 ?dev. } OPTIONAL { ?item wdt:P123 ?pub. } OPTIONAL { ?item wdt:P136 ?genre. } OPTIONAL { ?item wdt:P577 ?date. }
SERVICE wikibase:label { bd:serviceParam wikibase:language "pt-br,pt,en". }
} ORDER BY ?n LIMIT 80"""
        val body = OnlineArtworkFetcher.httpGetString(
            "https://query.wikidata.org/sparql?format=json&query=${URLEncoder.encode(query, "UTF-8")}",
            OnlineArtworkFetcher.API_UA
        ) ?: return null
        return runCatching { parseWikidata(JSONObject(body)) }.getOrNull()
    }

    /** Só o primeiro jogo achado; cada campo junta até três valores, e vale a data mais antiga. */
    internal fun parseWikidata(root: JSONObject): GameInfo {
        val array = root.optJSONObject("results")?.optJSONArray("bindings") ?: return GameInfo()
        val rows = (0 until array.length()).mapNotNull { array.optJSONObject(it) }
        fun value(row: JSONObject, column: String) = clean(row.optJSONObject(column)?.optString("value").orEmpty())
        val first = rows.firstOrNull()?.let { value(it, "item") } ?: return GameInfo()
        val own = rows.filter { value(it, "item") == first }
        fun column(name: String) = own.map { value(it, name) }.filter { it.isNotEmpty() }.distinct()
        fun join(name: String) = column(name).take(3).joinToString(", ")
        val date = column("date").minOrNull().orEmpty()
        val released = if (date.length >= 10) {
            "${date.substring(8, 10)}/${date.substring(5, 7)}/${date.substring(0, 4)}"
        } else ""
        return GameInfo(join("devLabel"), join("pubLabel"), released, join("genreLabel"))
    }
}
