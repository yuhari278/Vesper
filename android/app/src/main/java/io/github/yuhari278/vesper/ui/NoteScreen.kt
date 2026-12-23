package io.github.yuhari278.vesper.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.yuhari278.vesper.Look
import io.github.yuhari278.vesper.NoteModel
import io.github.yuhari278.vesper.R
import io.github.yuhari278.vesper.engine.NoteEngine
import io.github.yuhari278.vesper.engine.Tool

/** The whole app: the note between a title bar and a tool bar. */
@Composable
fun NoteScreen(model: NoteModel = viewModel()) {
    val context = LocalContext.current
    // Kept by hand: the bars below call its functions.
    val view = remember { NoteView(context) }
    var fingerWrites by rememberSaveable { mutableStateOf(false) }
    /** What to do once the unsaved changes may be lost. */
    var afterDiscard: (() -> Unit)? by remember { mutableStateOf(null) }

    val openFile = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) model.open(uri)
    }
    val createFile = rememberLauncherForActivityResult(CreateDocument("application/octet-stream")) {
        if (it != null) model.save(it)
    }
    val untitled = stringResource(R.string.untitled)

    fun unlessUnsaved(action: () -> Unit) {
        if (model.changed && model.note.canSave) afterDiscard = action else action()
    }

    Surface {
        Column(Modifier.safeDrawingPadding()) {
            TitleBar(
                title = (model.name ?: untitled) + if (model.changed) " •" else "",
                model = model,
                fingerWrites = fingerWrites,
                onFingerWrites = { fingerWrites = it },
                onUndo = { model.undo(); view.redraw() },
                onRedo = { model.redo(); view.redraw() },
                onNew = { unlessUnsaved(model::newNote) },
                // Android doesn't know .vspr files, so it must show all.
                onOpen = { unlessUnsaved { openFile.launch(arrayOf("*/*")) } },
                onSave = { if (model.hasFile) model.save() else createFile.launch("$untitled.vspr") },
                onSaveAs = { createFile.launch("${model.name ?: untitled}.vspr") },
                onFitWidth = view::fitWidth,
            )
            if (model.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (!model.note.canSave) {
                Text(
                    stringResource(R.string.sketch_only),
                    Modifier
                        .fillMaxWidth()
                        .background(MaterialTheme.colorScheme.tertiaryContainer)
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Box(Modifier.weight(1f)) {
                AndroidView(
                    factory = { view },
                    update = {
                        it.onChanged = model::noteChanged
                        it.onReplaced = NoteEngine::close
                        it.fingerWrites = fingerWrites
                        it.show(model.note)
                    },
                )
                Messages(model, Modifier.align(Alignment.BottomCenter))
            }
            ToolBar(model)
        }
    }

    afterDiscard?.let { action ->
        AlertDialog(
            onDismissRequest = { afterDiscard = null },
            title = { Text(stringResource(R.string.discard_title)) },
            text = { Text(stringResource(R.string.discard_text)) },
            confirmButton = {
                TextButton(onClick = { afterDiscard = null; action() }) {
                    Text(stringResource(R.string.discard))
                }
            },
            dismissButton = {
                TextButton(onClick = { afterDiscard = null }) {
                    Text(stringResource(R.string.cancel))
                }
            },
        )
    }
}

@Composable
private fun TitleBar(
    title: String,
    model: NoteModel,
    fingerWrites: Boolean,
    onFingerWrites: (Boolean) -> Unit,
    onUndo: () -> Unit,
    onRedo: () -> Unit,
    onNew: () -> Unit,
    onOpen: () -> Unit,
    onSave: () -> Unit,
    onSaveAs: () -> Unit,
    onFitWidth: () -> Unit,
) {
    var menuOpen by remember { mutableStateOf(false) }

    @Composable
    fun Item(@StringRes text: Int, enabled: Boolean = true, onClick: () -> Unit) {
        DropdownMenuItem(
            text = { Text(stringResource(text)) },
            enabled = enabled,
            onClick = { menuOpen = false; onClick() },
        )
    }

    Row(Modifier.padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(
            title,
            Modifier.weight(1f),
            style = MaterialTheme.typography.titleMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        BarButton(R.drawable.ic_undo, R.string.undo, model.canUndo, onUndo)
        BarButton(R.drawable.ic_redo, R.string.redo, model.canRedo, onRedo)
        Box {
            BarButton(R.drawable.ic_more, R.string.menu, true) { menuOpen = true }
            DropdownMenu(menuOpen, onDismissRequest = { menuOpen = false }) {
                val files = model.note.canSave && !model.busy
                Item(R.string.new_note, !model.busy, onNew)
                Item(R.string.open, files, onOpen)
                Item(R.string.save, files, onSave)
                Item(R.string.save_as, files, onSaveAs)
                Item(R.string.fit_width, onClick = onFitWidth)
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.finger_writes)) },
                    trailingIcon = { Checkbox(fingerWrites, onCheckedChange = null) },
                    onClick = { menuOpen = false; onFingerWrites(!fingerWrites) },
                )
            }
        }
    }
}

@Composable
private fun BarButton(
    @DrawableRes icon: Int,
    @StringRes text: Int,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    IconButton(onClick, enabled = enabled) {
        Icon(painterResource(icon), stringResource(text))
    }
}

/** Tools, then the widths and colors of the chosen one. */
@Composable
private fun ToolBar(model: NoteModel) {
    val (colors, widths) = when (model.tool) {
        Tool.Pen -> NoteModel.PEN_COLORS to NoteModel.PEN_WIDTHS
        Tool.Highlighter -> NoteModel.HIGHLIGHTER_COLORS to NoteModel.HIGHLIGHTER_WIDTHS
        Tool.Eraser -> emptyList<Int>() to NoteModel.ERASER_WIDTHS
    }
    val look = model.looks.getValue(model.tool)

    Row(
        Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        for ((tool, icon, text) in TOOLS) {
            IconToggleButton(model.tool == tool, onCheckedChange = { model.choose(tool) }) {
                Icon(
                    painterResource(icon),
                    stringResource(text),
                    tint = if (model.tool == tool) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
            }
        }
        VerticalDivider(Modifier.height(32.dp).padding(horizontal = 4.dp))
        widths.forEachIndexed { i, width ->
            Choice(
                selected = look.width == width,
                text = stringResource(R.string.width, width.toInt()),
                onClick = { model.setLook(model.tool, Look(look.color, width)) },
            ) {
                Box(
                    Modifier
                        .size((6 + 5 * i).dp)
                        .background(MaterialTheme.colorScheme.onSurface, CircleShape),
                )
            }
        }
        if (colors.isNotEmpty()) {
            VerticalDivider(Modifier.height(32.dp).padding(horizontal = 4.dp))
        }
        colors.forEachIndexed { i, color ->
            Choice(
                selected = look.color == color,
                text = stringResource(R.string.color, i + 1),
                onClick = { model.setLook(model.tool, Look(color, look.width)) },
            ) {
                Box(Modifier.size(26.dp).background(Color(color), CircleShape))
            }
        }
    }
}

private val TOOLS = listOf(
    Triple(Tool.Pen, R.drawable.ic_pen, R.string.pen),
    Triple(Tool.Highlighter, R.drawable.ic_highlighter, R.string.highlighter),
    Triple(Tool.Eraser, R.drawable.ic_eraser, R.string.eraser),
)

/** One of several to pick from; the picked one has a ring. */
@Composable
private fun Choice(
    selected: Boolean,
    text: String,
    onClick: () -> Unit,
    content: @Composable () -> Unit,
) {
    val ring = if (selected) MaterialTheme.colorScheme.primary else Color.Transparent
    Box(
        Modifier
            .size(48.dp)
            .clip(CircleShape)
            .selectable(selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = text }
            .padding(6.dp)
            .border(2.dp, ring, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        content()
    }
}

@Composable
private fun Messages(model: NoteModel, modifier: Modifier) {
    val host = remember { SnackbarHostState() }
    val message = model.message
    val text = message?.let { stringResource(it.text, it.detail) }
    LaunchedEffect(message) {
        if (text != null) {
            host.showSnackbar(text)
            model.message = null
        }
    }
    SnackbarHost(host, modifier)
}
