package io.github.luquas95.samar.ui.editor

import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SuggestionChip
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/** Tlačítko lišty: značka (text), popis pro čtečku, cíl nejméně 48 × 48 dp (ADR 0039). */
private data class ToolSpec(
    val tool: EditorTool,
    val label: String,
    @StringRes val description: Int,
)

private val TOOLS =
    listOf(
        ToolSpec(EditorTool.UNDO, "↶", R.string.editor_tool_undo),
        ToolSpec(EditorTool.REDO, "↷", R.string.editor_tool_redo),
        ToolSpec(EditorTool.BOLD, "B", R.string.editor_tool_bold),
        ToolSpec(EditorTool.ITALIC, "I", R.string.editor_tool_italic),
        ToolSpec(EditorTool.HEADING, "H", R.string.editor_tool_heading),
        ToolSpec(EditorTool.BULLET, "•", R.string.editor_tool_list),
        ToolSpec(EditorTool.TASK, "☐", R.string.editor_tool_task),
        ToolSpec(EditorTool.WIKILINK, "[[ ]]", R.string.editor_tool_link),
        ToolSpec(EditorTool.TAG, "#", R.string.editor_tool_tag),
        ToolSpec(EditorTool.CODE, "</>", R.string.editor_tool_code),
        ToolSpec(EditorTool.TABLE, "▦", R.string.editor_tool_table),
        ToolSpec(EditorTool.OUTDENT, "⇤", R.string.editor_tool_outdent),
        ToolSpec(EditorTool.INDENT, "⇥", R.string.editor_tool_indent),
        ToolSpec(EditorTool.NUMBERED, "1.", R.string.editor_tool_numbered),
        ToolSpec(EditorTool.STRIKE, "S", R.string.editor_tool_strike),
        ToolSpec(EditorTool.HIGHLIGHT, "==", R.string.editor_tool_highlight),
        ToolSpec(EditorTool.MATH, "∑", R.string.editor_tool_math),
    )

/** Lišta nad klávesnicí; vodorovně posuvná, oddělená čarou (žádná šedá plocha). */
@Composable
internal fun EditorToolbar(
    canUndo: Boolean,
    canRedo: Boolean,
    onTool: (EditorTool) -> Unit,
    modifier: Modifier = Modifier,
    /** Nástroje vypnutých modulů (úkoly, tabulky, vzorce, zvýraznění); nevykreslují se. */
    hidden: Set<EditorTool> = emptySet(),
) {
    val palette = LocalSamarPalette.current
    val toolbarDescription = stringResource(R.string.editor_toolbar_description)
    Column(modifier = modifier.fillMaxWidth()) {
        HorizontalDivider(color = palette.border)
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .semantics { contentDescription = toolbarDescription },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (spec in TOOLS) {
                if (spec.tool in hidden) continue
                val enabled =
                    when (spec.tool) {
                        EditorTool.UNDO -> canUndo
                        EditorTool.REDO -> canRedo
                        else -> true
                    }
                ToolButton(spec, enabled) { onTool(spec.tool) }
            }
        }
    }
}

@Composable
private fun ToolButton(spec: ToolSpec, enabled: Boolean, onClick: () -> Unit) {
    val palette = LocalSamarPalette.current
    val description = stringResource(spec.description)
    Box(
        modifier =
            Modifier
                .sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                .clickable(enabled = enabled, role = Role.Button, onClickLabel = description, onClick = onClick)
                .semantics { contentDescription = description }
                .padding(horizontal = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = spec.label,
            color = if (enabled) palette.fg else palette.muted,
            style =
                MaterialTheme.typography.titleMedium.copy(
                    fontWeight = if (spec.tool == EditorTool.BOLD) FontWeight.Bold else FontWeight.Medium,
                    fontStyle = if (spec.tool == EditorTool.ITALIC) FontStyle.Italic else FontStyle.Normal,
                    textDecoration = if (spec.tool == EditorTool.STRIKE) TextDecoration.LineThrough else TextDecoration.None,
                    fontFamily = if (spec.tool == EditorTool.CODE || spec.tool == EditorTool.WIKILINK) FontFamily.Monospace else null,
                ),
        )
    }
}

/** Návrhy doplňování (odkazy, nadpisy, bloky, tagy) nad lištou. */
@Composable
internal fun CompletionStrip(
    completion: CompletionUi,
    onPick: (SuggestionItem) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val description = stringResource(R.string.editor_completion_description)
    Column(modifier = modifier.fillMaxWidth()) {
        HorizontalDivider(color = palette.border)
        LazyRow(
            modifier = Modifier.fillMaxWidth().semantics { contentDescription = description },
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
        ) {
            items(completion.items, key = { it.value + "\u0000" + it.label }) { item ->
                SuggestionChip(
                    onClick = { onPick(item) },
                    label = {
                        Text(
                            text = if (item.detail != null && item.detail != item.label) "${item.label}  ·  ${item.detail}" else item.label,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    },
                    modifier = Modifier.sizeIn(minHeight = 48.dp),
                )
            }
        }
    }
}

/** Hledání a nahrazování v poznámce (pod horní lištou). */
@Composable
internal fun FindReplaceBar(
    find: FindState,
    matchCount: Int,
    onQuery: (String) -> Unit,
    onReplacement: (String) -> Unit,
    onNext: () -> Unit,
    onPrevious: () -> Unit,
    onToggleCase: () -> Unit,
    onToggleWholeWord: () -> Unit,
    onToggleReplace: () -> Unit,
    onReplace: () -> Unit,
    onReplaceAll: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Column(modifier = modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = find.query,
                onValueChange = onQuery,
                modifier = Modifier.weight(1f).focusRequester(focus),
                singleLine = true,
                placeholder = { Text(stringResource(R.string.editor_find_hint)) },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onNext() }),
            )
            val countText =
                when {
                    find.query.isEmpty() -> ""
                    matchCount == 0 -> stringResource(R.string.editor_find_none)
                    else -> stringResource(R.string.editor_find_count, (find.current + 1).coerceAtLeast(0), matchCount)
                }
            Text(
                text = countText,
                modifier = Modifier.padding(horizontal = 8.dp),
                style = MaterialTheme.typography.bodySmall,
                color = palette.muted,
            )
            IconButton(onClick = onPrevious, enabled = matchCount > 0) {
                Icon(Icons.Filled.KeyboardArrowUp, contentDescription = stringResource(R.string.editor_find_prev))
            }
            IconButton(onClick = onNext, enabled = matchCount > 0) {
                Icon(Icons.Filled.KeyboardArrowDown, contentDescription = stringResource(R.string.editor_find_next))
            }
            IconButton(onClick = onClose) {
                Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.editor_find_close))
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            FilterChip(
                selected = find.options.caseSensitive,
                onClick = onToggleCase,
                label = { Text(stringResource(R.string.editor_find_case)) },
                modifier = Modifier.sizeIn(minHeight = 48.dp),
            )
            FilterChip(
                selected = find.options.wholeWord,
                onClick = onToggleWholeWord,
                label = { Text(stringResource(R.string.editor_find_whole)) },
                modifier = Modifier.sizeIn(minHeight = 48.dp),
            )
            FilterChip(
                selected = find.replaceOpen,
                onClick = onToggleReplace,
                label = { Text(stringResource(R.string.editor_find_toggle_replace)) },
                modifier = Modifier.sizeIn(minHeight = 48.dp),
            )
        }
        if (find.replaceOpen) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = find.replacement,
                    onValueChange = onReplacement,
                    modifier = Modifier.weight(1f),
                    singleLine = true,
                    placeholder = { Text(stringResource(R.string.editor_replace_hint)) },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { onReplace() }),
                )
                TextButton(onClick = onReplace, enabled = matchCount > 0, modifier = Modifier.sizeIn(minHeight = 48.dp)) {
                    Text(stringResource(R.string.editor_replace_one))
                }
                TextButton(onClick = onReplaceAll, enabled = matchCount > 0, modifier = Modifier.sizeIn(minHeight = 48.dp)) {
                    Text(stringResource(R.string.editor_replace_all))
                }
            }
        }
    }
    HorizontalDivider(color = palette.border)
}
