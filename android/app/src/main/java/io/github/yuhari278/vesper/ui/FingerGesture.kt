package io.github.yuhari278.vesper.ui

import kotlin.math.hypot

/** How the fingers moved: scroll by (dx, dy), then zoom by [zoom] around (x, y). */
data class FingerMove(val dx: Float, val dy: Float, val zoom: Float, val x: Float, val y: Float)

/**
 * Turns the places of the fingers into scrolling and zooming. One finger
 * scrolls; two or more scroll and zoom. Plain Kotlin, so it can be tested.
 */
class FingerGesture {
    private var count = 0
    private var x = 0f
    private var y = 0f
    private var spread = 0f

    /** Whether it zoomed since the first finger touched. */
    var zoomed = false
        private set

    /** All fingers left. */
    fun end() {
        count = 0
        zoomed = false
    }

    /**
     * [xs] and [ys]: where the fingers are now. Returns null when one was
     * added or lifted: the middle jumps then, and the note must not.
     */
    fun move(xs: FloatArray, ys: FloatArray): FingerMove? {
        val newX = xs.average().toFloat()
        val newY = ys.average().toFloat()
        val newSpread = xs.indices.map { hypot(xs[it] - newX, ys[it] - newY) }.average().toFloat()
        val move = if (count == xs.size) {
            // Fingers almost touching: the spread is too small to go by.
            val zoom = if (spread > 10f && newSpread > 10f) newSpread / spread else 1f
            if (zoom != 1f) zoomed = true
            FingerMove(newX - x, newY - y, zoom, newX, newY)
        } else {
            null
        }
        count = xs.size
        x = newX
        y = newY
        spread = newSpread
        return move
    }
}
