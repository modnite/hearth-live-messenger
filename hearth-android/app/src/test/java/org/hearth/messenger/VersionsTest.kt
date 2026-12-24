package org.hearth.messenger

import org.hearth.messenger.data.Versions
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VersionsTest {
    @Test fun versionsCompareNumberByNumber() {
        assertTrue(Versions.isNewer("0.2.0", "0.1.0"))
        assertTrue(Versions.isNewer("v0.10.0", "0.9.5"))
        assertTrue(Versions.isNewer("1.0", "0.9.9"))
        assertFalse(Versions.isNewer("0.1.0", "0.1.0"))
        assertFalse(Versions.isNewer("0.1.0", "0.1.0-debug"))
        assertFalse(Versions.isNewer("0.1", "0.1.0"))
    }

    @Test fun theLatestReleaseAnswerIsReadForItsApk() {
        val json = """{"tag_name":"v0.2.0","body":"Faster history.","assets":[{"name":"notes.txt","browser_download_url":"https://x/notes.txt","size":10},
            {"name":"Hearth-0.2.0.apk","browser_download_url":"https://github.com/o/r/releases/download/v0.2.0/Hearth-0.2.0.apk","size":41000000}]}"""
        val info = Versions.release(json)!!
        assertEquals("0.2.0", info.version)
        assertEquals("Faster history.", info.notes)
        assertTrue(info.apkUrl.endsWith("Hearth-0.2.0.apk"))
        assertEquals(41000000L, info.size)
    }

    @Test fun aReleaseWithoutAnApkOrAnythingElseGivesNothing() {
        assertNull(Versions.release("""{"tag_name":"v0.3.0","assets":[]}"""))
        assertNull(Versions.release("not json"))
        assertNull(Versions.release("""{"message":"Not Found"}"""))
    }

    @Test fun theNewestAndroidReleaseIsPickedFromAMixedList() {
        val json = """[
            {"tag_name":"desktop-v2.0.0","draft":false,"prerelease":false,"assets":[{"name":"Hearth-Live-Messenger-Windows-x64.zip","browser_download_url":"https://x/w.zip","size":1}]},
            {"tag_name":"android-v1.20.2","draft":false,"prerelease":false,"body":"new","assets":[{"name":"Hearth-1.20.2.apk","browser_download_url":"https://x/a.apk","size":5}]},
            {"tag_name":"android-v1.20.3","draft":true,"prerelease":false,"assets":[{"name":"Hearth-1.20.3.apk","browser_download_url":"https://x/b.apk","size":5}]},
            {"tag_name":"android-v1.20.1","draft":false,"prerelease":false,"assets":[{"name":"Hearth-1.20.1.apk","browser_download_url":"https://x/c.apk","size":5}]}
        ]"""
        val info = Versions.newestAndroid(json)!!
        assertEquals("1.20.2", info.version)
        assertEquals("https://x/a.apk", info.apkUrl)
        assertNull(Versions.newestAndroid("[]"))
    }
}
