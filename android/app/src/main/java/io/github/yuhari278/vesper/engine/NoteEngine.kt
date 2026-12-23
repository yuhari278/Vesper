package io.github.yuhari278.vesper.engine

import java.nio.ByteBuffer

/** The numbers are shared with `Tool` in crates/vesper-android/src/note.rs. */
enum class Tool(val number: Int) {
    Pen(0),
    Highlighter(1),
    Eraser(2),
}

/** The numbers are shared with `Action` in crates/vesper-android/src/note.rs. */
enum class PenAction(val number: Int) {
    Down(0),
    Move(1),
    Up(2),

    /** Android took the touch away (palm rejection, a system gesture). What was written stays. */
    Cancel(3),

    /** Not writing after all, but the start of a scroll or a zoom: forget the line. */
    Discard(4),
}

/** One position of the pen, in pixels of the view. */
data class PenPoint(
    val x: Float,
    val y: Float,
    /** 0 to 1. */
    val pressure: Float,
    /** Milliseconds, `MotionEvent.eventTime`. */
    val timeMs: Long,
)

/** A part of the view, in pixels. */
data class Region(val x: Int, val y: Int, val width: Int, val height: Int) {
    /** The smallest region with both in it. */
    fun and(other: Region?): Region {
        if (other == null) return this
        val left = minOf(x, other.x)
        val top = minOf(y, other.y)
        val right = maxOf(x + width, other.x + other.width)
        val bottom = maxOf(y + height, other.y + other.height)
        return Region(left, top, right - left, bottom - top)
    }
}

/** What [NoteEngine.update] found. */
data class Update(
    /** Draw the whole view again. */
    val redraw: Boolean,
    /** Strokes are still being drawn in the background: ask again soon. */
    val more: Boolean,
)

/**
 * One open note. The app only talks to this, so the screen code doesn't know
 * which engine is behind it: [NativeNote] is Vesper's own (Rust, the same as
 * on the desktop), [SketchNote] stands in until that is built for Android.
 */
interface NoteEngine : AutoCloseable {
    /** Whether it is a real note that can be saved. */
    val canSave: Boolean

    /** The bytes of a `.vspr` file. May take a while: not on the main thread. */
    fun save(): ByteArray

    // The view
    fun setSize(width: Int, height: Int)

    /** Zoom so the page fills the width, and go to the top. */
    fun fitWidth()
    fun scroll(dx: Float, dy: Float)

    /** Zoom by [factor] around a point. Call [zoomDone] when the fingers lift. */
    fun zoom(factor: Float, x: Float, y: Float)
    fun zoomDone()

    // Writing
    fun setTool(tool: Tool)

    /** [argb]: an Android color (ignored for the eraser). */
    fun setToolLook(tool: Tool, argb: Int, width: Float)

    /** Returns the part to draw again, or null for nothing. */
    fun pen(action: PenAction, point: PenPoint, eraserEnd: Boolean): Region?
    fun undo()
    fun redo()
    val canUndo: Boolean
    val canRedo: Boolean

    // Drawing
    /** Call before each frame. */
    fun update(): Update

    /**
     * Draw [region] of the view into [pixels], a direct buffer, from its
     * start: RGBA, `region.width * region.height * 4` bytes.
     */
    fun draw(region: Region, pixels: ByteBuffer)
}
