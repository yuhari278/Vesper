package io.github.yuhari278.vesper

import android.app.Application
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.yuhari278.vesper.engine.NativeNote
import io.github.yuhari278.vesper.engine.NoteEngine
import io.github.yuhari278.vesper.engine.SketchNote
import io.github.yuhari278.vesper.engine.Tool
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

/** A message at the bottom of the screen. */
data class Message(@StringRes val text: Int, val detail: String = "")

/** Color (Android's ARGB) and width of a tool. */
data class Look(val color: Int, val width: Float)

/**
 * The open note, its file and the tools. It lives on when the screen turns.
 */
class NoteModel(app: Application) : AndroidViewModel(app) {
    var note: NoteEngine by mutableStateOf(emptyNote())
        private set

    /** The note's file name, or null for a new one. */
    var name: String? by mutableStateOf(null)
        private set
    private var file: Uri? = null

    var changed by mutableStateOf(false)
        private set
    var canUndo by mutableStateOf(false)
        private set
    var canRedo by mutableStateOf(false)
        private set

    /** Opening or saving. */
    var busy by mutableStateOf(false)
        private set
    var message: Message? by mutableStateOf(null)

    var tool by mutableStateOf(Tool.Pen)
        private set
    var looks by mutableStateOf(
        mapOf(
            Tool.Pen to Look(PEN_COLORS[0], PEN_WIDTHS[1]),
            Tool.Highlighter to Look(HIGHLIGHTER_COLORS[0], HIGHLIGHTER_WIDTHS[1]),
            Tool.Eraser to Look(0, ERASER_WIDTHS[1]),
        ),
    )
        private set

    /** Notes with text need the fonts first. */
    private val fonts = viewModelScope.async(Dispatchers.IO) {
        if (NativeNote.available) NativeNote.useFonts(unpackFonts())
    }

    init {
        applyTools()
    }

    /** The fonts from the app's package as files, which the engine needs. */
    private fun unpackFonts(): File {
        val app = getApplication<Application>()
        val folder = File(app.noBackupFilesDir, "fonts")
        // Again after each update of the app.
        val installed = app.packageManager.getPackageInfo(app.packageName, 0).lastUpdateTime
        val done = File(folder, "installed-$installed")
        if (!done.exists()) {
            folder.deleteRecursively()
            folder.mkdirs()
            for (name in app.assets.list("fonts").orEmpty()) {
                app.assets.open("fonts/$name").use { from ->
                    File(folder, name).outputStream().use { from.copyTo(it) }
                }
            }
            done.createNewFile()
        }
        return folder
    }

    private fun emptyNote(): NoteEngine =
        if (NativeNote.available) NativeNote.new() else SketchNote()

    // --- Tools ------------------------------------------------------------

    fun choose(tool: Tool) {
        this.tool = tool
        note.setTool(tool)
    }

    fun setLook(tool: Tool, look: Look) {
        looks = looks + (tool to look)
        note.setToolLook(tool, look.color, look.width)
    }

    private fun applyTools() {
        for ((tool, look) in looks) note.setToolLook(tool, look.color, look.width)
        note.setTool(tool)
    }

    /** The pen left the note, or something was undone. */
    fun noteChanged() {
        canUndo = note.canUndo
        canRedo = note.canRedo
        changed = true
    }

    fun undo() {
        note.undo()
        noteChanged()
    }

    fun redo() {
        note.redo()
        noteChanged()
    }

    // --- Files ------------------------------------------------------------

    fun newNote() = replaceNote(emptyNote(), null, null)

    fun open(uri: Uri) = work(R.string.cannot_open) {
        fonts.await()
        val (opened, name) = withContext(Dispatchers.IO) {
            val bytes = resolver.openInputStream(uri)?.use { it.readBytes() }
                ?: throw IOException("the file is gone")
            NativeNote.open(bytes) to nameOf(uri)
        }
        keepAccess(uri)
        replaceNote(opened, uri, name)
    }

    /** Whether there is a file to save to; else ask for one first. */
    val hasFile get() = file != null

    fun save(to: Uri? = null) {
        val uri = to ?: file ?: return
        if (busy) return
        val note = note
        // What is written from here on is a new change.
        changed = false
        work(R.string.cannot_save, onError = { changed = true }) {
            withContext(Dispatchers.IO) {
                val bytes = note.save()
                // Android can only overwrite the file in place. If that is
                // cut short (battery, a full disk), this copy is still whole.
                File(getApplication<Application>().filesDir, "last-saved.vspr").writeBytes(bytes)
                resolver.openOutputStream(uri, "wt")?.use { it.write(bytes) }
                    ?: throw IOException("the file is gone")
            }
            if (to != null) {
                keepAccess(uri)
                file = uri
                name = withContext(Dispatchers.IO) { nameOf(uri) }
            }
            message = Message(R.string.saved)
        }
    }

    /** The view closes the old note: it may still be drawing it now. */
    private fun replaceNote(new: NoteEngine, uri: Uri?, newName: String?) {
        note = new
        file = uri
        name = newName
        applyTools()
        noteChanged()
        changed = false
    }

    /** Run [block] unless something else is running; show what went wrong. */
    private fun work(@StringRes failed: Int, onError: () -> Unit = {}, block: suspend () -> Unit) {
        if (busy) return
        busy = true
        viewModelScope.launch {
            try {
                block()
            } catch (e: Exception) {
                Log.w("Vesper", "opening or saving failed", e)
                onError()
                message = Message(failed, e.message ?: e.javaClass.simpleName)
            } finally {
                busy = false
            }
        }
    }

    private val resolver get() = getApplication<Application>().contentResolver

    /** May still use the file after a restart (if its app allows that). */
    private fun keepAccess(uri: Uri) {
        try {
            resolver.takePersistableUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
            )
        } catch (e: SecurityException) {
            Log.i("Vesper", "only for now: $uri", e)
        }
    }

    private fun nameOf(uri: Uri): String {
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
        return (name ?: uri.lastPathSegment ?: "?").removeSuffix(".vspr")
    }

    override fun onCleared() = note.close()

    companion object {
        // As in the desktop app (src/tools.rs).
        val PEN_COLORS = listOf(
            0xff000000, 0xff2166d9, 0xffe01c24, 0xff26a659,
            0xff9140ab, 0xffff7800, 0xff875e3d, 0xff78757a,
        ).map { it.toInt() }
        val HIGHLIGHTER_COLORS = listOf(
            0xffffed00, 0xff8ced59, 0xff59d9ff, 0xffff8ccc, 0xffffb340,
        ).map { it.toInt() }
        val PEN_WIDTHS = listOf(1f, 2f, 4f, 8f)
        val HIGHLIGHTER_WIDTHS = listOf(8f, 14f, 22f, 32f)
        val ERASER_WIDTHS = listOf(6f, 12f, 24f, 48f)
    }
}
