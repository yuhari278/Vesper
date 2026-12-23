package io.github.yuhari278.vesper.engine

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import java.nio.ByteBuffer
import kotlin.math.hypot

/**
 * TEMPORARY: a blank page to scribble on, so the app, the pen and the
 * gestures can be tried on a phone before Vesper's engine is built for
 * Android. It can't open or save. Delete it once [NativeNote] runs there.
 */
class SketchNote : NoteEngine {
    private class Stroke(val tool: Tool, val color: Int, val width: Float) {
        /** x, y, pressure of each point, on the page. */
        val points = ArrayList<FloatArray>()
    }

    private data class Look(val color: Int, val width: Float)

    private val looks = mutableMapOf(
        Tool.Pen to Look(Color.BLACK, 2f),
        Tool.Highlighter to Look(Color.YELLOW, 14f),
        Tool.Eraser to Look(0, 12f),
    )
    private var tool = Tool.Pen
    private var strokes = listOf<Stroke>()
    private val undo = ArrayDeque<List<Stroke>>()
    private val redo = ArrayDeque<List<Stroke>>()

    /** The strokes before the pen touched. */
    private var before: List<Stroke>? = null

    private var width = 1
    private var height = 1
    private var zoom = 1f
    private var offsetX = 0f
    private var offsetY = 0f

    override val canSave get() = false
    override fun save(): ByteArray = error("a sketch can't be saved")
    override fun close() {}

    override fun setSize(width: Int, height: Int) {
        this.width = width
        this.height = height
    }

    override fun fitWidth() {
        zoom = width / PAGE_WIDTH
        offsetX = 0f
        offsetY = 0f
    }

    override fun scroll(dx: Float, dy: Float) {
        offsetX += dx
        offsetY += dy
    }

    override fun zoom(factor: Float, x: Float, y: Float) {
        val new = (zoom * factor).coerceIn(0.2f, 8f)
        offsetX = x - (x - offsetX) * new / zoom
        offsetY = y - (y - offsetY) * new / zoom
        zoom = new
    }

    override fun zoomDone() {}

    override fun setTool(tool: Tool) {
        this.tool = tool
    }

    override fun setToolLook(tool: Tool, argb: Int, width: Float) {
        looks[tool] = Look(argb, width)
    }

    override fun pen(action: PenAction, point: PenPoint, eraserEnd: Boolean): Region? {
        if (action != PenAction.Down && before == null) return null
        val x = (point.x - offsetX) / zoom
        val y = (point.y - offsetY) / zoom
        val erasing = eraserEnd || tool == Tool.Eraser
        if (action == PenAction.Down) {
            before = strokes
            if (!erasing) {
                val look = looks.getValue(tool)
                strokes = strokes + Stroke(tool, look.color, look.width)
            }
        }
        if (action == PenAction.Discard) {
            strokes = before.orEmpty()
            before = null
        } else if (action != PenAction.Cancel) {
            if (erasing) {
                val reach = looks.getValue(Tool.Eraser).width / 2
                strokes = strokes.filterNot { s ->
                    s.points.any { hypot(it[0] - x, it[1] - y) < reach + s.width / 2 }
                }
            } else {
                strokes.last().points += floatArrayOf(x, y, point.pressure)
            }
        }
        if (action == PenAction.Up || action == PenAction.Cancel) {
            val old = before
            before = null
            if (old != null && old != strokes) {
                undo.addLast(old)
                redo.clear()
            }
        }
        return Region(0, 0, width, height)
    }

    override fun undo() {
        val old = undo.removeLastOrNull() ?: return
        redo.addLast(strokes)
        strokes = old
    }

    override fun redo() {
        val new = redo.removeLastOrNull() ?: return
        undo.addLast(strokes)
        strokes = new
    }

    override val canUndo get() = undo.isNotEmpty()
    override val canRedo get() = redo.isNotEmpty()

    override fun update() = Update(redraw = false, more = false)

    override fun draw(region: Region, pixels: ByteBuffer) {
        val bitmap = Bitmap.createBitmap(region.width, region.height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(DESK)
        canvas.translate(offsetX - region.x, offsetY - region.y)
        canvas.scale(zoom, zoom)
        canvas.drawRect(0f, 0f, PAGE_WIDTH, PAGE_HEIGHT, Paint().apply { color = Color.WHITE })
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND }
        for (highlights in listOf(true, false)) {
            paint.xfermode = if (highlights) PorterDuffXfermode(PorterDuff.Mode.MULTIPLY) else null
            for (stroke in strokes) {
                if ((stroke.tool == Tool.Highlighter) != highlights) continue
                paint.color = stroke.color
                var last = stroke.points.first()
                for (point in stroke.points) {
                    paint.strokeWidth =
                        if (highlights) stroke.width else stroke.width * (0.3f + 1.4f * point[2])
                    canvas.drawLine(last[0], last[1], point[0], point[1], paint)
                    last = point
                }
            }
        }
        pixels.rewind()
        bitmap.copyPixelsToBuffer(pixels)
        bitmap.recycle()
    }

    private companion object {
        /** A4 at 96 dots per inch, as in Vesper. */
        const val PAGE_WIDTH = 794f
        const val PAGE_HEIGHT = 1123f
        const val DESK = 0xffd9d9db.toInt()
    }
}
