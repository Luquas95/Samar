package io.github.luquas95.samar.ui.editor

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.PropertiesResult
import io.github.luquas95.samar.core.Property
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

private val EDITABLE_KINDS = listOf(PropertyKind.TEXT, PropertyKind.NUMBER, PropertyKind.DATE, PropertyKind.LIST, PropertyKind.CHECKBOX)

@Composable
private fun kindLabel(kind: PropertyKind): String =
    stringResource(
        when (kind) {
            PropertyKind.NUMBER -> R.string.editor_property_kind_number
            PropertyKind.DATE -> R.string.editor_property_kind_date
            PropertyKind.LIST -> R.string.editor_property_kind_list
            PropertyKind.CHECKBOX -> R.string.editor_property_kind_checkbox
            PropertyKind.TEXT, PropertyKind.UNKNOWN -> R.string.editor_property_kind_text
        },
    )

/**
 * Vlastnosti frontmatteru nad textem: sbalitelný panel, úprava podle typu, přidání a odebrání.
 * Při chybě YAML ([PropertiesResult.valid] = false) jen upozornění; frontmatter se upraví v textu.
 */
@Composable
internal fun PropertiesPanel(
    properties: PropertiesResult?,
    expanded: Boolean,
    onToggle: () -> Unit,
    onSet: (key: String, kind: PropertyKind, input: String?) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val entries = properties?.entries.orEmpty()
    if (!expanded && entries.isEmpty() && properties?.valid != false) return
    val collapsedDescription = stringResource(if (expanded) R.string.editor_properties_state_expanded else R.string.editor_properties_state_collapsed)
    Column(modifier = modifier.fillMaxWidth().widthIn(max = 760.dp).padding(horizontal = 8.dp)) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .sizeIn(minHeight = 48.dp)
                    .clickable(role = Role.Button, onClick = onToggle)
                    .semantics { stateDescription = collapsedDescription }
                    .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.editor_properties_title, entries.size),
                style = MaterialTheme.typography.titleSmall,
                color = palette.muted,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            Icon(
                imageVector = if (expanded) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown,
                contentDescription = null,
                tint = palette.muted,
            )
        }
        if (properties?.valid == false) {
            Text(
                text = stringResource(R.string.editor_properties_invalid),
                style = MaterialTheme.typography.bodySmall,
                color = palette.warning,
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
            )
        } else if (expanded) {
            for (property in entries) {
                PropertyRow(property, onSet)
            }
            AddPropertyRow(onAdd = { key, kind -> onSet(key, kind, if (kind == PropertyKind.CHECKBOX) "false" else "") })
        }
        HorizontalDivider(color = palette.border)
    }
}

@Composable
private fun PropertyRow(property: Property, onSet: (String, PropertyKind, String?) -> Unit) {
    val kind = if (property.kind == PropertyKind.UNKNOWN) PropertyKind.TEXT else property.kind
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = property.key,
            style = MaterialTheme.typography.bodyMedium,
            color = LocalSamarPalette.current.accent,
            modifier = Modifier.width(112.dp),
        )
        Box(modifier = Modifier.weight(1f)) {
            if (kind == PropertyKind.CHECKBOX) {
                Checkbox(
                    checked = property.checked == true,
                    onCheckedChange = { onSet(property.key, kind, it.toString()) },
                )
            } else {
                PropertyValueField(property, kind, onSet)
            }
        }
        IconButton(onClick = { onSet(property.key, kind, null) }) {
            Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.editor_property_remove, property.key))
        }
    }
}

/** Textová hodnota: uloží se po potvrzení klávesnicí nebo při opuštění pole. */
@Composable
private fun PropertyValueField(property: Property, kind: PropertyKind, onSet: (String, PropertyKind, String?) -> Unit) {
    var value by remember(property.key, property.text) { mutableStateOf(property.text) }
    var hadFocus by remember { mutableStateOf(false) }
    fun commit() {
        if (value != property.text) onSet(property.key, kind, value)
    }
    OutlinedTextField(
        value = value,
        onValueChange = { value = it },
        singleLine = true,
        modifier =
            Modifier.fillMaxWidth().onFocusChanged { focus ->
                if (hadFocus && !focus.isFocused) commit()
                hadFocus = focus.isFocused
            },
        placeholder = {
            when (kind) {
                PropertyKind.LIST -> Text(stringResource(R.string.editor_property_list_hint))
                PropertyKind.DATE -> Text(stringResource(R.string.editor_property_date_hint))
                else -> Unit
            }
        },
        keyboardOptions =
            KeyboardOptions(
                keyboardType = if (kind == PropertyKind.NUMBER) KeyboardType.Decimal else KeyboardType.Text,
                imeAction = ImeAction.Done,
            ),
        keyboardActions = KeyboardActions(onDone = { commit() }),
    )
}

@Composable
private fun AddPropertyRow(onAdd: (String, PropertyKind) -> Unit) {
    var key by rememberSaveable { mutableStateOf("") }
    var kind by rememberSaveable { mutableStateOf(PropertyKind.TEXT) }
    var menu by remember { mutableStateOf(false) }
    fun add() {
        if (key.isNotBlank()) {
            onAdd(key.trim(), kind)
            key = ""
        }
    }
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        OutlinedTextField(
            value = key,
            onValueChange = { key = it },
            singleLine = true,
            modifier = Modifier.weight(1f),
            placeholder = { Text(stringResource(R.string.editor_property_key)) },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { add() }),
        )
        Box {
            OutlinedButton(onClick = { menu = true }, modifier = Modifier.sizeIn(minHeight = 48.dp)) {
                Text(kindLabel(kind))
                Icon(Icons.Filled.ArrowDropDown, contentDescription = stringResource(R.string.editor_property_kind))
            }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                for (option in EDITABLE_KINDS) {
                    DropdownMenuItem(
                        text = { Text(kindLabel(option)) },
                        onClick = {
                            kind = option
                            menu = false
                        },
                    )
                }
            }
        }
        IconButton(onClick = { add() }, enabled = key.isNotBlank()) {
            Icon(Icons.Filled.Add, contentDescription = stringResource(R.string.editor_property_add))
        }
    }
}

/** Obsah panelu informací o poznámce (list na telefonu, boční panel na tabletu). */
@Composable
internal fun NoteInfoContent(
    path: String,
    stats: NoteStats,
    info: NoteInfo,
    onOpenLinks: () -> Unit,
    modifier: Modifier = Modifier,
    /** Počty slov a znaků (modul `word-count`); vypnutý modul je skryje. */
    showCounts: Boolean = true,
) {
    val palette = LocalSamarPalette.current
    val loading = stringResource(R.string.editor_info_loading)
    Column(modifier = modifier.verticalScroll(rememberScrollState()).padding(16.dp)) {
        Text(
            text = stringResource(R.string.editor_info_title),
            style = MaterialTheme.typography.titleMedium,
            color = palette.accent,
            modifier = Modifier.semantics { heading() },
        )
        InfoRow(stringResource(R.string.editor_info_path), path)
        if (showCounts) {
            InfoRow(stringResource(R.string.editor_info_words), stats.words.toString())
            InfoRow(stringResource(R.string.editor_info_chars), stats.characters.toString())
            InfoRow(stringResource(R.string.editor_info_chars_no_spaces), stats.charactersNoSpaces.toString())
            InfoRow(stringResource(R.string.editor_info_lines), stats.lines.toString())
            InfoRow(stringResource(R.string.editor_info_reading), stringResource(R.string.editor_info_reading_value, stats.readingMinutes))
        }
        InfoRow(stringResource(R.string.editor_info_headings), stats.headings.toString())
        if (stats.tasksTotal > 0) {
            InfoRow(
                stringResource(R.string.editor_info_tasks),
                stringResource(R.string.editor_info_tasks_value, stats.tasksDone, stats.tasksTotal),
            )
        }
        InfoRow(stringResource(R.string.editor_info_links_out), info.outgoing?.toString() ?: loading)
        InfoRow(stringResource(R.string.editor_info_backlinks), info.backlinks?.toString() ?: loading)
        TextButton(onClick = onOpenLinks, modifier = Modifier.sizeIn(minHeight = 48.dp)) {
            Text(stringResource(R.string.editor_info_open_links))
        }
    }
}

@Composable
private fun InfoRow(label: String, value: String) {
    val palette = LocalSamarPalette.current
    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp).semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(text = label, style = MaterialTheme.typography.bodyMedium, color = palette.muted)
        Text(text = value, style = MaterialTheme.typography.bodyMedium, color = palette.fg, modifier = Modifier.padding(start = 16.dp))
    }
}
