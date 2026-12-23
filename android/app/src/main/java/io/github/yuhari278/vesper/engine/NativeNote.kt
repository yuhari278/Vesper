package io.github.yuhari278.vesper.engine

import java.io.File
import java.nio.ByteBuffer

/**
 * A note in Vesper's Rust engine (crates/vesper-android, `java.rs`).
 *
 * [handle] is the note's address in Rust. Using it after [close] would crash
 * the app, so every function goes through [note], and only one runs at a
 * time (`@Synchronized`): saving in the background can't meet a close.
 *
 * Nothing here is Android's own, so the tests run on the computer.
 */
class NativeNote private constructor(private var handle: Long) : NoteEngine {
    companion object {
        /** Whether this build has the engine for this phone. */
        val available: Boolean by lazy {
            try {
                System.loadLibrary("vesper_android")
                true
            } catch (_: UnsatisfiedLinkError) {
                false
            }
        }

        /**
         * Draw text with the font files in [folder], as the desktop app
         * does. Call it before opening a note. Takes a moment the first
         * time: it also looks at the phone's own fonts.
         */
        fun useFonts(folder: File) = nativeUseFonts(folder.path)

        fun new() = NativeNote(nativeNew())

        /** Open a `.vspr` file. Throws with the reason if it can't be read. */
        fun open(bytes: ByteArray) = NativeNote(nativeOpen(bytes))

        // Found in the library by their names: keep them in step with java.rs.
        @JvmStatic private external fun nativeUseFonts(folder: String)
        @JvmStatic private external fun nativeNew(): Long
        @JvmStatic private external fun nativeOpen(bytes: ByteArray): Long
        @JvmStatic private external fun nativeSave(note: Long): ByteArray
        @JvmStatic private external fun nativeClose(note: Long)
        @JvmStatic private external fun nativeSetSize(note: Long, width: Int, height: Int)
        @JvmStatic private external fun nativeFitWidth(note: Long)
        @JvmStatic private external fun nativeScroll(note: Long, dx: Double, dy: Double)
        @JvmStatic private external fun nativeZoom(note: Long, factor: Double, x: Double, y: Double)
        @JvmStatic private external fun nativeZoomDone(note: Long)
        @JvmStatic private external fun nativeSetTool(note: Long, tool: Int)
        @JvmStatic private external fun nativeSetToolLook(note: Long, tool: Int, argb: Int, width: Double)
        @JvmStatic private external fun nativePen(
            note: Long, action: Int, x: Double, y: Double, pressure: Double, timeMs: Long, eraserEnd: Boolean,
        ): IntArray?
        @JvmStatic private external fun nativeUndo(note: Long, redo: Boolean)
        @JvmStatic private external fun nativeCanUndo(note: Long): Int
        @JvmStatic private external fun nativeUpdate(note: Long): Int
        @JvmStatic private external fun nativeDraw(
            note: Long, x: Int, y: Int, width: Int, height: Int, pixels: ByteBuffer,
        )
    }

    private val note: Long
        get() = handle.also { check(it != 0L) { "the note is closed" } }

    override val canSave get() = true

    @Synchronized
    override fun save(): ByteArray = nativeSave(note)

    @Synchronized
    override fun close() {
        if (handle != 0L) nativeClose(handle)
        handle = 0
    }

    @Synchronized
    override fun setSize(width: Int, height: Int) = nativeSetSize(note, width, height)

    @Synchronized
    override fun fitWidth() = nativeFitWidth(note)

    @Synchronized
    override fun scroll(dx: Float, dy: Float) = nativeScroll(note, dx.toDouble(), dy.toDouble())

    @Synchronized
    override fun zoom(factor: Float, x: Float, y: Float) =
        nativeZoom(note, factor.toDouble(), x.toDouble(), y.toDouble())

    @Synchronized
    override fun zoomDone() = nativeZoomDone(note)

    @Synchronized
    override fun setTool(tool: Tool) = nativeSetTool(note, tool.number)

    @Synchronized
    override fun setToolLook(tool: Tool, argb: Int, width: Float) =
        nativeSetToolLook(note, tool.number, argb, width.toDouble())

    @Synchronized
    override fun pen(action: PenAction, point: PenPoint, eraserEnd: Boolean): Region? =
        nativePen(
            note, action.number,
            point.x.toDouble(), point.y.toDouble(), point.pressure.toDouble(), point.timeMs,
            eraserEnd,
        )?.let { (x, y, width, height) -> Region(x, y, width, height) }

    @Synchronized
    override fun undo() = nativeUndo(note, false)

    @Synchronized
    override fun redo() = nativeUndo(note, true)

    override val canUndo: Boolean
        @Synchronized get() = nativeCanUndo(note) and 1 != 0

    override val canRedo: Boolean
        @Synchronized get() = nativeCanUndo(note) and 2 != 0

    @Synchronized
    override fun update(): Update =
        nativeUpdate(note).let { Update(redraw = it and 1 != 0, more = it and 2 != 0) }

    @Synchronized
    override fun draw(region: Region, pixels: ByteBuffer) =
        nativeDraw(note, region.x, region.y, region.width, region.height, pixels)
}
