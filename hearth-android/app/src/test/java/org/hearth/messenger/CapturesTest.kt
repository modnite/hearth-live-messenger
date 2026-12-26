package org.hearth.messenger

import android.app.Application
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.runBlocking
import org.hearth.messenger.data.Captures
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What is taken in a chat is in the gallery before it is sent, and leftovers of a send that was cut off get there too. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class CapturesTest {
    /** Stands in for the phone's gallery. */
    class Gallery : android.content.ContentProvider() {
        val files = LinkedHashMap<Uri, File>()
        val about = HashMap<Uri, android.content.ContentValues>()
        var full = false
        override fun onCreate() = true
        override fun insert(uri: Uri, values: android.content.ContentValues?): Uri {
            val made = Uri.withAppendedPath(uri, (files.size + 1).toString())
            files[made] = File.createTempFile("gallery", null)
            about[made] = values!!
            return made
        }
        override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
            if (full) throw java.io.FileNotFoundException("no space")
            return ParcelFileDescriptor.open(files[uri]!!, ParcelFileDescriptor.parseMode(mode))
        }
        override fun update(uri: Uri, values: android.content.ContentValues?, s: String?, a: Array<out String>?): Int { about[uri]!!.putAll(values); return 1 }
        override fun delete(uri: Uri, s: String?, a: Array<out String>?): Int { files.remove(uri); return 1 }
        override fun query(uri: Uri, p: Array<out String>?, s: String?, a: Array<out String>?, o: String?) = null
        override fun getType(uri: Uri) = null
    }

    private val context = ApplicationProvider.getApplicationContext<Application>()
    private lateinit var gallery: Gallery

    @Before fun gallery() { gallery = Robolectric.buildContentProvider(Gallery::class.java).create(MediaStore.AUTHORITY).get() }

    private fun taken(file: File, minutesAgo: Int = 0) = file.apply {
        parentFile!!.mkdirs(); writeBytes(ByteArray(300_000) { (it % 251).toByte() }); setLastModified(System.currentTimeMillis() - minutesAgo * 60_000L)
    }

    @Test fun aVideoIsInTheGalleryWholeAndOnlyThenGoneFromTheApp() = runBlocking {
        val file = taken(Captures.newFile(context, video = true))
        val bytes = file.readBytes()
        val uri = Captures.keep(context, file)!!
        assertArrayEquals(bytes, gallery.files[uri]!!.readBytes())
        assertEquals("Movies/Hearth", gallery.about[uri]!!.getAsString("relative_path"))
        assertEquals(0, gallery.about[uri]!!.getAsInteger("is_pending"))
        assertFalse(file.exists())
        assertEquals("asked twice, still one copy", uri, Captures.keep(context, file))
        assertEquals(1, gallery.files.size)
    }

    @Test fun whenTheGalleryCannotTakeItTheFileStays() = runBlocking {
        val file = taken(Captures.newFile(context, video = false))
        gallery.full = true
        assertNull(Captures.keep(context, file))
        assertTrue(file.exists())
        assertTrue(gallery.files.isEmpty())
        gallery.full = false
        assertTrue(Captures.keep(context, file) != null)
    }

    @Test fun recordingsAnEarlierVersionLeftInItsCacheAreSaved() = runBlocking {
        val shared = File(context.cacheDir, "shared")
        val lost = taken(File(shared, "capture-1798317600000.mp4"), minutesAgo = 20)
        val pasted = taken(File(shared, "pasted.png"), minutesAgo = 20)
        val empty = taken(File(shared, "capture-1798317700000.jpg"), minutesAgo = 20).also { it.writeBytes(ByteArray(0)); it.setLastModified(1000) }
        val beingTaken = taken(File(shared, "capture-1798317800000.mp4"))
        assertEquals(1, Captures.keepLeftovers(context))
        assertEquals(1798317600000L, gallery.about.values.single().getAsLong("datetaken"))
        assertFalse(lost.exists()); assertFalse(empty.exists())
        assertTrue(pasted.exists()); assertTrue(beingTaken.exists())
        assertEquals(0, Captures.keepLeftovers(context))
    }
}
