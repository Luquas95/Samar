@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.editor

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.common.Hint
import io.github.luquas95.samar.ui.common.HintIconButton
import io.github.luquas95.samar.ui.common.Tips
import androidx.compose.material3.TooltipAnchorPosition

/**
 * Tlačítko lišty: ikona Material ([icon]), nebo značka [label] tam, kde vhodná ikona není
 * (tag „#“, zvýraznění „==“); popis pro bublinu i čtečku, cíl nejméně 48 × 48 dp (ADR 0039).
 * Popis je text ze společné tabulky s počítačem ([tip], [Tips]), nebo řetězec [description]
 * u nástrojů, které počítač v liště nemá.
 */
private data class ToolSpec(
    val tool: EditorTool,
    @StringRes val description: Int = 0,
    val icon: ImageVector? = null,
    val label: String = "",
    val tip: String? = null,
)

/** Text bubliny nástroje ze společné tabulky s počítačem, nebo `null` (jen Android). */
internal fun EditorTool.tip(): String? =
    when (this) {
        EditorTool.BOLD -> Tips.FORMAT_BOLD
        EditorTool.ITALIC -> Tips.FORMAT_ITALIC
        EditorTool.STRIKE -> Tips.FORMAT_STRIKE
        EditorTool.HIGHLIGHT -> Tips.FORMAT_HIGHLIGHT
        EditorTool.CODE -> Tips.FORMAT_CODE
        EditorTool.WIKILINK -> Tips.FORMAT_LINK
        else -> null
    }

/** Pořadí podle četnosti použití: nejčastější vlevo, vidět i bez posunu lišty. */
internal val TOOLBAR_ORDER: List<EditorTool> =
    listOf(
        EditorTool.UNDO,
        EditorTool.REDO,
        EditorTool.BOLD,
        EditorTool.ITALIC,
        EditorTool.BULLET,
        EditorTool.TASK,
        EditorTool.WIKILINK,
        EditorTool.HEADING,
        EditorTool.TAG,
        EditorTool.NUMBERED,
        EditorTool.INDENT,
        EditorTool.OUTDENT,
        EditorTool.STRIKE,
        EditorTool.HIGHLIGHT,
        EditorTool.CODE,
        EditorTool.TABLE,
        EditorTool.MATH,
    )

private fun specOf(tool: EditorTool): ToolSpec =
    when (tool) {
        EditorTool.UNDO -> ToolSpec(tool, R.string.editor_tool_undo, EditorIcons.Undo)
        EditorTool.REDO -> ToolSpec(tool, R.string.editor_tool_redo, EditorIcons.Redo)
        EditorTool.BOLD -> ToolSpec(tool, icon = EditorIcons.Bold, tip = tool.tip())
        EditorTool.ITALIC -> ToolSpec(tool, icon = EditorIcons.Italic, tip = tool.tip())
        EditorTool.HEADING -> ToolSpec(tool, R.string.editor_tool_heading, EditorIcons.Title)
        EditorTool.BULLET -> ToolSpec(tool, R.string.editor_tool_list, EditorIcons.Bullet)
        EditorTool.TASK -> ToolSpec(tool, R.string.editor_tool_task, EditorIcons.Task)
        EditorTool.WIKILINK -> ToolSpec(tool, icon = EditorIcons.Link, tip = tool.tip())
        EditorTool.TAG -> ToolSpec(tool, R.string.editor_tool_tag, label = "#")
        EditorTool.CODE -> ToolSpec(tool, icon = EditorIcons.Code, tip = tool.tip())
        EditorTool.TABLE -> ToolSpec(tool, R.string.editor_tool_table, EditorIcons.Table)
        EditorTool.OUTDENT -> ToolSpec(tool, R.string.editor_tool_outdent, EditorIcons.Outdent)
        EditorTool.INDENT -> ToolSpec(tool, R.string.editor_tool_indent, EditorIcons.Indent)
        EditorTool.NUMBERED -> ToolSpec(tool, R.string.editor_tool_numbered, EditorIcons.Numbered)
        EditorTool.STRIKE -> ToolSpec(tool, icon = EditorIcons.Strike, tip = tool.tip())
        EditorTool.HIGHLIGHT -> ToolSpec(tool, label = "==", tip = tool.tip())
        EditorTool.MATH -> ToolSpec(tool, R.string.editor_tool_math, EditorIcons.Functions)
    }

private val TOOLS: List<ToolSpec> by lazy { TOOLBAR_ORDER.map(::specOf) }

/** Šířka přechodu na okraji lišty, který naznačuje, že jde posunout. */
private val FadeWidth = 32.dp

/**
 * Lišta nad klávesnicí; vodorovně posuvná, oddělená čarou (žádná šedá plocha). Když přetéká,
 * okraj, za kterým jsou další tlačítka, slábne do pozadí.
 */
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
    val scroll = rememberScrollState()
    Column(modifier = modifier.fillMaxWidth()) {
        HorizontalDivider(color = palette.border)
        Box(modifier = Modifier.fillMaxWidth()) {
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .horizontalScroll(scroll)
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
            if (scroll.canScrollForward) {
                EdgeFade(palette.bg, toEnd = true, modifier = Modifier.align(Alignment.CenterEnd))
            }
            if (scroll.canScrollBackward) {
                EdgeFade(palette.bg, toEnd = false, modifier = Modifier.align(Alignment.CenterStart))
            }
        }
    }
}

/** Přechod z průhledné do [background] u okraje lišty (jen kresba, klepnutí propouští). */
@Composable
private fun EdgeFade(background: Color, toEnd: Boolean, modifier: Modifier = Modifier) {
    val colors = if (toEnd) listOf(Color.Transparent, background) else listOf(background, Color.Transparent)
    Box(
        modifier =
            modifier
                .width(FadeWidth)
                .height(48.dp)
                .background(Brush.horizontalGradient(colors)),
    )
}

@Composable
private fun ToolButton(spec: ToolSpec, enabled: Boolean, onClick: () -> Unit) {
    val palette = LocalSamarPalette.current
    val description = spec.tip ?: stringResource(spec.description)
    // Neaktivní (nejde vrátit/zopakovat) výrazně slabší než aktivní: `muted` a poloviční průhlednost.
    val color = if (enabled) palette.fg else palette.muted.copy(alpha = 0.5f)
    // Bublina nad lištou: pod ní je klávesnice.
    Hint(label = description, position = TooltipAnchorPosition.Above) {
        Box(
            modifier =
                Modifier
                    .sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                    .clickable(enabled = enabled, role = Role.Button, onClickLabel = description, onClick = onClick)
                    .semantics { contentDescription = description }
                    .padding(horizontal = 12.dp),
            contentAlignment = Alignment.Center,
        ) {
            val icon = spec.icon
            if (icon != null) {
                Icon(icon, contentDescription = null, tint = color, modifier = Modifier.size(24.dp))
            } else {
                Text(
                    text = spec.label,
                    color = color,
                    style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace),
                )
            }
        }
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
            HintIconButton(icon = Lucide.ChevronUp, label = stringResource(R.string.editor_find_prev), onClick = onPrevious, enabled = matchCount > 0)
            HintIconButton(icon = Lucide.ChevronDown, label = stringResource(R.string.editor_find_next), onClick = onNext, enabled = matchCount > 0)
            HintIconButton(icon = Lucide.X, label = stringResource(R.string.editor_find_close), onClick = onClose)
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
