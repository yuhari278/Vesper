package io.github.yuhari278.vesper

import io.github.yuhari278.vesper.engine.NativeNote
import io.github.yuhari278.vesper.engine.PenAction
import io.github.yuhari278.vesper.engine.PenPoint
import io.github.yuhari278.vesper.engine.Region
import io.github.yuhari278.vesper.engine.Tool
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import java.io.File
import java.nio.ByteBuffer

/**
 * Kotlin and the Rust engine together, on this computer. Needs
 * `cargo build -p vesper-android` first; skipped without it.
 */
class NativeNoteTest {
    private val width = 400
    private val height = 500
    private val all = Region(0, 0, width, height)

    @Before
    fun engine() = assumeTrue("run `cargo build -p vesper-android` first", NativeNote.available)

    private fun note() = NativeNote.new().prepare()

    private fun NativeNote.prepare() = apply {
        setSize(width, height)
        fitWidth()
        setToolLook(Tool.Pen, 0xffff0000.toInt(), 12f)
        settle()
    }

    private fun NativeNote.settle() {
        val end = System.currentTimeMillis() + 20_000
        while (update().more) {
            check(System.currentTimeMillis() < end) { "still drawing after 20 s" }
            Thread.sleep(1)
        }
    }

    /** RGBA at a place, as Android's Bitmap would get it. */
    private fun NativeNote.pixel(x: Int, y: Int): List<Int> {
        val pixels = ByteBuffer.allocateDirect(width * height * 4)
        draw(all, pixels)
        return (0..3).map { pixels.get((y * width + x) * 4 + it).toInt() and 0xff }
    }

    private fun NativeNote.line() {
        for (i in 0..20) {
            val action = when (i) {
                0 -> PenAction.Down
                20 -> PenAction.Up
                else -> PenAction.Move
            }
            val region = pen(action, PenPoint(100f + 10 * i, 250f, 0.7f, 1000L + 8 * i), false)
            assertNotNull(region)
        }
        settle()
    }

    private val red = listOf(255, 0, 0, 255)

    @Test
    fun `writes, undoes, saves and opens`() {
        val note = note()
        assertFalse(note.canUndo)
        note.line()
        assertEquals(red, note.pixel(200, 250))
        assertTrue(note.canUndo)

        val bytes = note.save()
        note.undo()
        note.settle()
        assertFalse(note.pixel(200, 250) == red)
        assertTrue(note.canRedo)
        note.close()

        NativeNote.open(bytes).prepare().use { opened ->
            assertEquals(red, opened.pixel(200, 250))
        }
    }

    @Test
    fun `errors arrive as exceptions`() {
        val e = assertThrows(RuntimeException::class.java) { NativeNote.open("hello".toByteArray()) }
        assertTrue(e.message, e.message!!.startsWith("it is not a Vesper note"))

        val note = note()
        // Too small for the picture: must be refused, not written past.
        assertThrows(RuntimeException::class.java) { note.draw(all, ByteBuffer.allocateDirect(100)) }
        assertThrows(RuntimeException::class.java) { note.draw(all, ByteBuffer.allocate(width * height * 4)) }
        note.close()
        note.close()
        assertThrows(IllegalStateException::class.java) { note.undo() }
    }

    @Test
    fun `the desktop app's fonts can be used`() {
        // Tests run in android/app.
        val fonts = File("../../data/fonts")
        assertTrue(File(fonts, "LiberationSerif-Regular.ttf").exists())
        NativeNote.useFonts(fonts)
        NativeNote.useFonts(fonts) // again changes nothing
    }

    /** The numbers sent to Rust mean the same there. */
    @Test
    fun `every tool and pen action is known`() {
        note().use { note ->
            for (tool in Tool.entries) {
                note.setTool(tool)
                for (last in listOf(PenAction.Up, PenAction.Cancel, PenAction.Discard)) {
                    note.pen(PenAction.Down, PenPoint(100f, 100f, 0.5f, 1), false)
                    note.pen(PenAction.Move, PenPoint(120f, 100f, 0.5f, 9), false)
                    note.pen(last, PenPoint(120f, 100f, 0f, 17), false)
                }
            }
        }
    }
}
