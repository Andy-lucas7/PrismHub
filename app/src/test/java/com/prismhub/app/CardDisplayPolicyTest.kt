package com.prismhub.app

import com.prismhub.app.model.CardDisplayPolicy
import com.prismhub.app.model.HubLayoutMode
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CardDisplayPolicyTest {

    @Test
    fun gridShowsIconWhileCarouselAndPs5HideIcon() {
        assertTrue(CardDisplayPolicy.shouldShowIconOnCard(HubLayoutMode.GRID))
        assertFalse(CardDisplayPolicy.shouldShowIconOnCard(HubLayoutMode.CAROUSEL))
        assertFalse(CardDisplayPolicy.shouldShowIconOnCard(HubLayoutMode.PS5))
    }
}
