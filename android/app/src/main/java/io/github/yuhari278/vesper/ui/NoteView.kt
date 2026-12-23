package io.github.yuhari278.vesper.ui

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.view.MotionEvent
import android.view.View
import io.github.yuhari278.vesper.engine.NoteEngine
import io.github.yuhari278.vesper.engine.PenAction
import io.github.yuhari278.vesper.engine.PenPoint
import io.github.yuhari278.vesper.engine.Region
import java.nio.ByteBuffer

/**
 * Shows a note and hands it the pen and the fingers: the pen writes, its
 * eraser end or side button erases, fingers scroll and zoom.
 *
 * [screen] is a picture of the view. The engine draws into it only the part
 * that changed, once per frame. All on the main thread for now; drawing the
 * whole view while scrolling is the first thing to move to another thread
 * if a real phone turns out too slow.
 */
@SuppressLint("ViewConstructor") // made in code only
class NoteView(context: Context) : View(context) {
    /** Called after writing, undo...: the note may have changed. */
    var onChanged: () -> Unit = {}

    /** Called with the note shown before, once this view no longer uses it. */
    var onReplaced: (NoteEngine) -> Unit = {}

    /** Without a stylus: one finger writes, two scroll and zoom. */
    var fingerWrites = false

    private var engine: NoteEngine? = null
    private var screen: Bitmap? = null
    private var part: Bitmap? = null
    private var pixels: ByteBuffer? = null
    private val copy = Paint().apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC) }

    /** What to draw again in the next frame. */
    private var dirty: Region? = null
    private var framePlanned = false

    /** The pointer that writes, and whether it erases. */
    private var penId = NONE
    private var erasing = false

    /** Fingers do nothing until all have left (a palm next to the pen). */
    private var ignoreFingers = false
    private val fingers = FingerGesture()

    fun show(note: NoteEngine) {
        if (note === engine) return
        val old = engine
        engine = note
        penId = NONE
        fingers.end()
        old?.let(onReplaced)
        if (width > 0 && height > 0) {
            note.setSize(width, height)
            note.fitWidth()
        }
        redraw()
    }

    /** Draw everything again (after undo, for example). */
    fun redraw() = changed(Region(0, 0, width, height))

    fun fitWidth() {
        engine?.fitWidth()
        redraw()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        if (w <= 0 || h <= 0) return
        screen = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        part = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        pixels = ByteBuffer.allocateDirect(w * h * 4)
        engine?.setSize(w, h)
        // Turned or first shown: fit the page. Not when the height alone
        // changes (split screen, the bars).
        if (w != oldw) engine?.fitWidth()
        dirty = null
        redraw()
    }

    override fun onDraw(canvas: Canvas) {
        screen?.let { canvas.drawBitmap(it, 0f, 0f, null) }
    }

    // --- Drawing ----------------------------------------------------------

    private fun changed(region: Region?) {
        if (region != null && region.width > 0 && region.height > 0) dirty = region.and(dirty)
        planFrame()
    }

    private fun planFrame() {
        if (framePlanned) return
        framePlanned = true
        postOnAnimation(::frame)
    }

    private fun frame() {
        framePlanned = false
        // The screen may be gone, and the note closed with it.
        if (!isAttachedToWindow) return
        val note = engine ?: return
        val update = note.update()
        if (update.redraw) dirty = Region(0, 0, width, height)
        dirty?.let { draw(note, it) }
        dirty = null
        if (update.more) planFrame()
    }

    private fun draw(note: NoteEngine, region: Region) {
        val screen = screen ?: return
        val part = part ?: return
        val pixels = pixels ?: return
        note.draw(region, pixels)
        // The same memory, seen as a picture of the region's size.
        part.reconfigure(region.width, region.height, Bitmap.Config.ARGB_8888)
        pixels.rewind()
        part.copyPixelsFromBuffer(pixels)
        Canvas(screen).drawBitmap(part, region.x.toFloat(), region.y.toFloat(), copy)
        invalidate()
    }

    // --- Pen and fingers --------------------------------------------------

    @SuppressLint("ClickableViewAccessibility") // it is written on, not clicked
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val note = engine ?: return false
        val index = event.actionIndex
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                if (event.actionMasked == MotionEvent.ACTION_DOWN) ignoreFingers = false
                if (penId == NONE && writes(event, index)) {
                    penId = event.getPointerId(index)
                    erasing = erases(event, index)
                    ignoreFingers = !isFinger(event, index)
                    // Every pen position as it comes, not once per frame.
                    requestUnbufferedDispatch(event)
                    write(note, event, index, PenAction.Down)
                } else if (penId != NONE && isFinger(event, event.findPointerIndex(penId))) {
                    // A second finger: it was the start of a scroll or zoom.
                    write(note, event, event.findPointerIndex(penId), PenAction.Discard)
                    penId = NONE
                    redraw()
                }
                moveFingers(note, event)
            }

            MotionEvent.ACTION_MOVE -> {
                val pen = event.findPointerIndex(penId)
                if (penId != NONE && pen >= 0) write(note, event, pen, PenAction.Move)
                else moveFingers(note, event)
            }

            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                if (event.getPointerId(index) == penId) {
                    write(note, event, index, PenAction.Up)
                    penId = NONE
                }
                if (event.actionMasked == MotionEvent.ACTION_UP) endFingers(note)
            }

            MotionEvent.ACTION_CANCEL -> {
                val pen = event.findPointerIndex(penId)
                if (penId != NONE && pen >= 0) write(note, event, pen, PenAction.Cancel)
                penId = NONE
                endFingers(note)
            }
        }
        return true
    }

    private fun isFinger(event: MotionEvent, index: Int) =
        when (event.getToolType(index)) {
            MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER -> false
            else -> true
        }

    private fun writes(event: MotionEvent, index: Int) =
        !isFinger(event, index) || (fingerWrites && !ignoreFingers && event.pointerCount == 1)

    private fun erases(event: MotionEvent, index: Int) =
        event.getToolType(index) == MotionEvent.TOOL_TYPE_ERASER ||
            event.isButtonPressed(MotionEvent.BUTTON_STYLUS_PRIMARY)

    private fun write(note: NoteEngine, event: MotionEvent, index: Int, action: PenAction) {
        // A finger has no real pressure.
        val finger = isFinger(event, index)
        fun pressure(value: Float) = if (finger) 0.5f else value

        var region: Region? = null
        if (action == PenAction.Move) {
            // The positions since the last event: without them, quick
            // writing gets corners.
            for (i in 0 until event.historySize) {
                val point = PenPoint(
                    event.getHistoricalX(index, i),
                    event.getHistoricalY(index, i),
                    pressure(event.getHistoricalPressure(index, i)),
                    event.getHistoricalEventTime(i),
                )
                region = note.pen(action, point, erasing)?.and(region) ?: region
            }
        }
        val point = PenPoint(
            event.getX(index), event.getY(index), pressure(event.getPressure(index)), event.eventTime,
        )
        region = note.pen(action, point, erasing)?.and(region) ?: region
        changed(region)
        if (action != PenAction.Down && action != PenAction.Move) onChanged()
    }

    private fun moveFingers(note: NoteEngine, event: MotionEvent) {
        if (ignoreFingers || penId != NONE) return
        val xs = FloatArray(event.pointerCount) { event.getX(it) }
        val ys = FloatArray(event.pointerCount) { event.getY(it) }
        val move = fingers.move(xs, ys) ?: return
        note.scroll(move.dx, move.dy)
        if (move.zoom != 1f) note.zoom(move.zoom, move.x, move.y)
        redraw()
    }

    private fun endFingers(note: NoteEngine) {
        if (fingers.zoomed) {
            note.zoomDone()
            redraw()
        }
        fingers.end()
    }

    private companion object {
        const val NONE = -1
    }
}
