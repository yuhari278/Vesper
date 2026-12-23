package io.github.yuhari278.vesper

import io.github.yuhari278.vesper.engine.Region
import io.github.yuhari278.vesper.ui.FingerGesture
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FingerGestureTest {
    private val fingers = FingerGesture()

    private fun move(vararg points: Pair<Float, Float>) = fingers.move(
        points.map { it.first }.toFloatArray(),
        points.map { it.second }.toFloatArray(),
    )

    @Test
    fun `one finger scrolls`() {
        assertNull(move(100f to 100f))
        val m = move(110f to 80f)!!
        assertEquals(10f, m.dx, 0.001f)
        assertEquals(-20f, m.dy, 0.001f)
        assertEquals(1f, m.zoom, 0.001f)
        assertFalse(fingers.zoomed)
    }

    @Test
    fun `two fingers zoom around their middle`() {
        move(100f to 100f, 200f to 100f)
        val m = move(50f to 100f, 250f to 100f)!!
        assertEquals(2f, m.zoom, 0.001f)
        assertEquals(150f, m.x, 0.001f)
        assertEquals(0f, m.dx, 0.001f)
        assertTrue(fingers.zoomed)
    }

    @Test
    fun `the note does not jump when a finger is added or lifted`() {
        move(100f to 100f)
        assertNull(move(100f to 100f, 300f to 300f))
        assertNull(move(300f to 300f))
        assertEquals(5f, move(305f to 300f)!!.dx, 0.001f)
    }

    @Test
    fun `regions join`() {
        val a = Region(10, 10, 10, 10)
        assertEquals(a, a.and(null))
        assertEquals(Region(5, 10, 15, 30), a.and(Region(5, 30, 5, 10)))
    }
}
