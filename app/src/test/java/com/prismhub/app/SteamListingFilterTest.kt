package com.prismhub.app

import com.prismhub.app.data.OnlineArtworkFetcher
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SteamListingFilterTest {

    @Test
    fun gamesContainingFilterWordsAsSubstringsAreKept() {
        listOf("Ghost of Tsushima", "Lost Ark", "Frostpunk", "Demon's Souls", "Hollow Knight", "Boston Hustle")
            .forEach { assertFalse(it, OnlineArtworkFetcher.isNonGameSteamListing(it)) }
    }

    @Test
    fun soundtrackDemoAndDlcListingsAreSkipped() {
        listOf("Hollow Knight OST", "Celeste Soundtrack", "Hades II Demo", "Elden Ring DLC", "Cyberpunk 2077 Season Pass")
            .forEach { assertTrue(it, OnlineArtworkFetcher.isNonGameSteamListing(it)) }
    }
}
