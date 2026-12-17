package io.github.luquas95.samar.ui.search

import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.CoreDates
import io.github.luquas95.samar.core.Property
import io.github.luquas95.samar.core.PropertyKind
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/** Typy, které jde zvolit u nové vlastnosti. */
private val EditableKinds =
    listOf(PropertyKind.TEXT, PropertyKind.NUMBER, PropertyKind.DATE, PropertyKind.LIST, PropertyKind.CHECKBOX)

@StringRes
private fun kindLabel(kind: PropertyKind): Int =
    when (kind.editable()) {
        PropertyKind.NUMBER -> R.string.search_property_kind_number
        PropertyKind.DATE -> R.string.search_property_kind_date
        PropertyKind.LIST -> R.string.search_property_kind_list
        PropertyKind.CHECKBOX -> R.string.search_property_kind_checkbox
        else -> R.string.search_property_kind_text
    }

/** Vlastnosti poznámky (frontmatter): zobrazení a úprava přes funkce jádra. */
@Composable
internal fun PropertiesPane(
    state: PropertiesState,
    onSet: (String, PropertyKind, String) -> Unit,
    onRemove: (String) -> Unit,
    onRetry: () -> Unit,
    onDismissError: () -> Unit,
    modifier: Modifier = Modifier,
) {
    // Upravovaná vlastnost (klíč) nebo NEW_PROPERTY; přežije otočení.
    var editing by rememberSaveable { mutableStateOf<String?>(null) }

    Column(modifier = modifier) {
        LoadingBar(loading = state.saving)
        when (val load = state.load) {
            Load.Loading -> LoadingState(Modifier.weight(1f))
            is Load.Failed -> ErrorState(load.error, onRetry, Modifier.weight(1f))
            is Load.Ready -> {
                val view = load.value
                if (!view.result.valid) {
                    InvalidFrontmatter(view.frontmatter, Modifier.weight(1f))
                } else {
                    PropertyList(
                        entries = view.result.entries,
                        enabled = !state.saving,
                        onEdit = { editing = it },
                        onToggle = { property, checked -> onSet(property.key, PropertyKind.CHECKBOX, checked.toString()) },
                        onAdd = { editing = NEW_PROPERTY },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }

    val ready = state.load.valueOrNull
    val entries = ready?.result?.entries.orEmpty()
    val key = editing
    val existing = key?.let { wanted -> entries.firstOrNull { it.key == wanted } }
    val missing = key != null && key != NEW_PROPERTY && existing == null
    LaunchedEffect(missing, ready) {
        // Vlastnost mezitím zmizela (úprava jinde): dialog se zavře.
        if (missing && ready != null) editing = null
    }
    if (key != null && !missing) {
        run {
            PropertyDialog(
                property = existing,
                existingKeys = entries.map { it.key }.toSet(),
                onConfirm = { newKey, kind, value ->
                    editing = null
                    onSet(newKey, kind, value)
                },
                onRemove =
                    existing?.let { property ->
                        {
                            editing = null
                            onRemove(property.key)
                        }
                    },
                onDismiss = { editing = null },
            )
        }
    }

    val error = state.saveError
    if (error != null) {
        val (message, hint) = errorMessage(error)
        AlertDialog(
            onDismissRequest = onDismissError,
            title = { Text(stringResource(R.string.search_property_save_failed)) },
            text = { Text(if (hint != null) "$message\n\n$hint" else message) },
            confirmButton = {
                TextButton(
                    onClick = {
                        onDismissError()
                        onRetry()
                    },
                ) { Text(stringResource(R.string.action_retry)) }
            },
            dismissButton = { TextButton(onClick = onDismissError) { Text(stringResource(R.string.action_close)) } },
        )
    }
}

private const val NEW_PROPERTY = "\u0000new"

@Composable
private fun InvalidFrontmatter(frontmatter: String?, modifier: Modifier) {
    Column(modifier = modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp)) {
        Text(
            text = stringResource(R.string.search_property_invalid),
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.error,
        )
        Text(
            text = stringResource(R.string.search_property_invalid_detail),
            modifier = Modifier.padding(top = 4.dp, bottom = 12.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (!frontmatter.isNullOrEmpty()) {
            Text(
                text = frontmatter,
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
            )
        }
    }
}

@Composable
private fun PropertyList(
    entries: List<Property>,
    enabled: Boolean,
    onEdit: (String) -> Unit,
    onToggle: (Property, Boolean) -> Unit,
    onAdd: () -> Unit,
    modifier: Modifier,
) {
    val listState = rememberLazyListState()
    LazyColumn(state = listState, modifier = modifier) {
        if (entries.isEmpty()) {
            item(key = "empty") {
                Text(
                    text = stringResource(R.string.search_property_none),
                    modifier = Modifier.fillMaxWidth().padding(16.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        items(entries, key = { "property:${it.key}" }) { property ->
            PropertyRow(property, enabled, onEdit = { onEdit(property.key) }, onToggle = { onToggle(property, it) })
            RowDivider()
        }
        item(key = "add") {
            val label = stringResource(R.string.search_property_add)
            ListItem(
                headlineContent = { Text(label, color = MaterialTheme.colorScheme.primary) },
                leadingContent = { Icon(Icons.Filled.Add, contentDescription = null, tint = MaterialTheme.colorScheme.primary) },
                modifier = Modifier.clickable(enabled = enabled, role = Role.Button, onClick = onAdd),
            )
        }
    }
}

@Composable
private fun PropertyRow(property: Property, enabled: Boolean, onEdit: () -> Unit, onToggle: (Boolean) -> Unit) {
    val kind = stringResource(kindLabel(property.kind))
    if (property.kind == PropertyKind.CHECKBOX) {
        val checked = property.checked ?: property.text.equals("true", ignoreCase = true)
        val stateText = stringResource(if (checked) R.string.search_property_checked else R.string.search_property_unchecked)
        ListItem(
            overlineContent = { Text(kind) },
            headlineContent = { Text(property.key, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            trailingContent = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = checked, onCheckedChange = null, enabled = enabled)
                    IconButton(onClick = onEdit, enabled = enabled) {
                        Icon(Icons.Filled.Edit, contentDescription = stringResource(R.string.search_property_edit, property.key))
                    }
                }
            },
            modifier =
                Modifier
                    .toggleable(value = checked, enabled = enabled, role = Role.Checkbox, onValueChange = onToggle)
                    .semantics { stateDescription = stateText },
        )
        return
    }
    val value =
        when {
            property.kind == PropertyKind.LIST && property.list.isNotEmpty() -> property.list.joinToString(", ")
            else -> property.text
        }
    val editLabel = stringResource(R.string.search_property_edit, property.key)
    ListItem(
        overlineContent = { Text(kind) },
        headlineContent = { Text(property.key, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            Text(
                text = value.ifEmpty { stringResource(R.string.search_property_empty_value) },
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                color = if (value.isEmpty()) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
            )
        },
        modifier = Modifier.clickable(enabled = enabled, onClickLabel = editLabel, role = Role.Button, onClick = onEdit),
    )
}

/** Úprava nebo přidání vlastnosti; [property] = `null` u nové. */
@Composable
private fun PropertyDialog(
    property: Property?,
    existingKeys: Set<String>,
    onConfirm: (String, PropertyKind, String) -> Unit,
    onRemove: (() -> Unit)?,
    onDismiss: () -> Unit,
) {
    val isNew = property == null
    var key by rememberSaveable { mutableStateOf(property?.key.orEmpty()) }
    var kind by rememberSaveable { mutableStateOf(property?.kind?.editable() ?: PropertyKind.TEXT) }
    var value by rememberSaveable {
        mutableStateOf(
            when {
                property == null -> ""
                property.kind == PropertyKind.LIST && property.list.isNotEmpty() -> property.list.joinToString(", ")
                else -> property.text
            },
        )
    }
    var checked by rememberSaveable {
        mutableStateOf(property?.checked ?: property?.text.equals("true", ignoreCase = true))
    }
    val trimmedKey = key.trim()
    val duplicate = isNew && trimmedKey in existingKeys
    val keyValid = trimmedKey.isNotEmpty() && !trimmedKey.contains(':') && !duplicate
    val keyError: String? =
        when {
            duplicate -> stringResource(R.string.search_property_key_exists)
            trimmedKey.contains(':') -> stringResource(R.string.search_property_key_invalid)
            else -> null
        }
    val palette = LocalSamarPalette.current
    val fieldColors = OutlinedTextFieldDefaults.colors(unfocusedBorderColor = palette.border, focusedBorderColor = palette.accent)

    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                if (isNew) stringResource(R.string.search_property_add) else stringResource(R.string.search_property_edit, property?.key.orEmpty()),
            )
        },
        text = {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                if (isNew) {
                    OutlinedTextField(
                        value = key,
                        onValueChange = { key = it },
                        label = { Text(stringResource(R.string.search_property_key)) },
                        singleLine = true,
                        isError = trimmedKey.isNotEmpty() && !keyValid,
                        supportingText =
                            if (keyError != null) {
                                { Text(keyError) }
                            } else {
                                null
                            },
                        colors = fieldColors,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Text(
                        text = stringResource(R.string.search_property_kind),
                        modifier = Modifier.padding(top = 12.dp, bottom = 4.dp),
                        style = MaterialTheme.typography.labelLarge,
                    )
                    Column(modifier = Modifier.selectableGroup()) {
                        EditableKinds.forEach { option ->
                            Row(
                                modifier =
                                    Modifier
                                        .fillMaxWidth()
                                        .heightIn(min = 48.dp)
                                        .selectable(selected = kind == option, role = Role.RadioButton, onClick = { kind = option }),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = kind == option, onClick = null)
                                Text(stringResource(kindLabel(option)), modifier = Modifier.padding(start = 12.dp))
                            }
                        }
                    }
                } else {
                    Text(
                        text = stringResource(kindLabel(kind)),
                        modifier = Modifier.padding(bottom = 8.dp),
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Spacer(modifier = Modifier.height(4.dp))
                ValueEditor(
                    kind = kind,
                    value = value,
                    onValueChange = { value = it },
                    checked = checked,
                    onCheckedChange = { checked = it },
                    colors = fieldColors,
                )
                if (onRemove != null) {
                    Row(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .padding(top = 12.dp)
                                .heightIn(min = 48.dp)
                                .clickable(role = Role.Button, onClick = onRemove),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Filled.Delete, contentDescription = null, tint = MaterialTheme.colorScheme.error)
                        Text(
                            text = stringResource(R.string.search_property_remove),
                            modifier = Modifier.padding(start = 12.dp),
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = keyValid,
                onClick = {
                    val input = if (kind == PropertyKind.CHECKBOX) checked.toString() else value.trim()
                    onConfirm(trimmedKey, kind, input)
                },
            ) { Text(stringResource(R.string.action_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

@Composable
private fun ValueEditor(
    kind: PropertyKind,
    value: String,
    onValueChange: (String) -> Unit,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    colors: TextFieldColors,
) {
    when (kind) {
        PropertyKind.CHECKBOX -> {
            val label = stringResource(R.string.search_property_value)
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .toggleable(value = checked, role = Role.Checkbox, onValueChange = onCheckedChange),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(checked = checked, onCheckedChange = null)
                Text(label, modifier = Modifier.padding(start = 12.dp))
            }
        }
        PropertyKind.DATE -> {
            OutlinedTextField(
                value = value,
                onValueChange = onValueChange,
                label = { Text(stringResource(R.string.search_property_value)) },
                placeholder = { Text(stringResource(R.string.search_property_date_placeholder)) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                colors = colors,
                modifier = Modifier.fillMaxWidth(),
            )
            TextButton(onClick = { onValueChange(CoreDates.date()) }) { Text(stringResource(R.string.search_property_today)) }
        }
        PropertyKind.NUMBER ->
            OutlinedTextField(
                value = value,
                onValueChange = onValueChange,
                label = { Text(stringResource(R.string.search_property_value)) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                colors = colors,
                modifier = Modifier.fillMaxWidth(),
            )
        PropertyKind.LIST ->
            OutlinedTextField(
                value = value,
                onValueChange = onValueChange,
                label = { Text(stringResource(R.string.search_property_value)) },
                supportingText = { Text(stringResource(R.string.search_property_list_hint)) },
                colors = colors,
                modifier = Modifier.fillMaxWidth(),
            )
        else ->
            OutlinedTextField(
                value = value,
                onValueChange = onValueChange,
                label = { Text(stringResource(R.string.search_property_value)) },
                colors = colors,
                modifier = Modifier.fillMaxWidth(),
            )
    }
}
