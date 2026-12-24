package com.prismhub.app

import com.prismhub.app.update.AppUpdate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AppUpdateTest {
    private val url = "https://github.com/Andy-lucas7/PrismHub/releases/download/v0.10.0/PrismHub-0.10.0.apk"
    private val json = """{"tag_name":"v0.10.0","assets":[
        {"name":"PrismHub.exe","browser_download_url":"$url","digest":"sha256:aa","size":1},
        {"name":"PrismHub-0.10.0.apk","browser_download_url":"$url","digest":"sha256:AB","size":2}]}"""

    @Test
    fun offersOnlyANewerApk() {
        val r = AppUpdate.newer(json, "0.9.9")!!
        assertEquals("0.10.0", r.version)
        assertEquals("ab", r.sha256)
        assertEquals(2L, r.size)
        assertNull(AppUpdate.newer(json, "0.10.0"))
        assertNull(AppUpdate.newer(json, "1.0.0"))
        assertNull(AppUpdate.version("0.1"))
    }
}
