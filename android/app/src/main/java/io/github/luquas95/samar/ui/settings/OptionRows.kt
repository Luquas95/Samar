@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.settings

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.SchemaChoice
import io.github.luquas95.samar.ui.common.Hint
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.MotionDurations
import io.github.luquas95.samar.ui.theme.themeGlow
import java.time.LocalDate
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull
import io.github.luquas95.samar.ui.theme.SamarDropdownMenu
import io.github.luquas95.samar.ui.common.HintIconButton

/** Od této šířky řádku je ovládací prvek vedle názvu volby, jinak pod ním (jako počítač). */
private val SideBySide = 540.dp

/** Segmentový přepínač jen pro výběr z nejvýš tří krátkých možností, jinak rozbalovací výběr. */
private fun segmented(choices: List<SchemaChoice>): Boolean = choices.size <= 3 && choices.sumOf { it.label.length } <= 30

/**
 * Řádek volby (issue #306): vlevo název a popis, vpravo ovládací prvek podle typu ze schématu;
 * u změněné volby „Změněno oproti výchozí hodnotě.“ a „Vrátit výchozí“; mezi řádky linka.
 * [focused] = volba, na kterou vedlo hledání (zvýrazněná podkladem výběru).
 */
@Composable
internal fun OptionRowView(
    row: OptionRow,
    saving: Boolean,
    focused: Boolean,
    onWrite: (JsonElement) -> Unit,
    onReset: () -> Unit,
) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val background by animateColorAsState(if (focused) palette.selection else Color.Transparent, motion.spec(MotionDurations.MEDIUM), label = "volba")
    val setting = row.setting
    Column(Modifier.fillMaxWidth().background(background)) {
        BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp)) {
            val wide = maxWidth >= SideBySide
            val text: @Composable (Modifier) -> Unit = { modifier ->
                Column(modifier) {
                    Text(setting.label, style = MaterialTheme.typography.bodyLarge, color = palette.heading)
                    val description = AndroidSettings.DESCRIPTIONS[setting.key]?.let { stringResource(it) } ?: setting.description
                    if (description.isNotEmpty()) {
                        Text(description, style = MaterialTheme.typography.bodySmall, color = palette.muted)
                    }
                    when {
                        row.device -> Note(stringResource(R.string.settings_device_only))
                        setting.globalOnly -> Note(stringResource(R.string.settings_global_only))
                    }
                    if (row.changed) ChangedLine(row, saving, onReset)
                }
            }
            // Téma má dlaždice přes celou šířku pod popisem (jako počítač).
            val fullWidth = setting.key == AndroidSettings.THEME_KEY || setting.kind == "text" && !wide
            if (wide && !fullWidth) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                    text(Modifier.weight(1f))
                    OptionControl(row, saving, onWrite)
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    text(Modifier.fillMaxWidth())
                    OptionControl(row, saving, onWrite)
                }
            }
        }
        HorizontalDivider(color = palette.border)
    }
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaterialTheme.typography.labelSmall, color = LocalSamarPalette.current.muted)
}

/** „Změněno oproti výchozí hodnotě.“ a odkaz „Vrátit výchozí“ (dotykový cíl 48 dp). */
@Composable
private fun ChangedLine(row: OptionRow, saving: Boolean, onReset: () -> Unit) {
    val palette = LocalSamarPalette.current
    val origin =
        stringResource(
            when (row.source) {
                ValueSource.VAULT -> R.string.settings_origin_vault
                ValueSource.GLOBAL -> R.string.settings_origin_global
                else -> R.string.settings_origin_device
            },
        )
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.settings_changed), style = MaterialTheme.typography.labelSmall, color = palette.muted)
        Hint(label = stringResource(R.string.settings_reset_tip, origin)) {
            Box(
                contentAlignment = Alignment.CenterStart,
                modifier =
                    Modifier
                        .heightIn(min = 48.dp)
                        .clip(MaterialTheme.shapes.extraSmall)
                        .clickable(enabled = !saving, role = Role.Button, onClick = onReset)
                        .padding(horizontal = 8.dp),
            ) {
                Text(stringResource(R.string.settings_reset_default), style = MaterialTheme.typography.labelLarge, color = palette.accent)
            }
        }
    }
}

/** Ovládací prvek podle typu volby. */
@Composable
private fun OptionControl(row: OptionRow, saving: Boolean, onWrite: (JsonElement) -> Unit) {
    val setting = row.setting
    when {
        setting.key == AndroidSettings.THEME_KEY ->
            ThemeTiles(setting.choices, row.value.content, onSelect = { onWrite(JsonPrimitive(it)) })
        setting.kind == "bool" -> {
            val checked = row.value.booleanOrNull ?: false
            Switch(
                checked = checked,
                onCheckedChange = { onWrite(JsonPrimitive(it)) },
                enabled = !saving,
                modifier =
                    Modifier
                        .themeGlow(enabled = checked, cornerRadius = 16.dp)
                        .semantics { contentDescription = setting.label },
            )
        }
        setting.kind == "choice" && segmented(setting.choices) ->
            Segments(setting.label, setting.choices, row.value.content, enabled = !saving, onSelect = { onWrite(JsonPrimitive(it)) })
        setting.kind == "choice" ->
            Select(setting.label, setting.choices, row.value.content, enabled = !saving, onSelect = { onWrite(JsonPrimitive(it)) })
        setting.kind == "int" -> Stepper(row, saving, onWrite)
        else -> TextOption(row, saving, onWrite)
    }
}

/** Segmentový přepínač (podklad vybrané možnosti se plynule přesune). */
@Composable
internal fun Segments(
    label: String,
    choices: List<SchemaChoice>,
    selected: String,
    enabled: Boolean,
    onSelect: (String) -> Unit,
    tips: List<String>? = null,
) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    Row(
        modifier =
            Modifier
                .height(IntrinsicSize.Min)
                .clip(MaterialTheme.shapes.small)
                .border(1.dp, palette.border, MaterialTheme.shapes.small)
                .selectableGroup()
                .semantics { contentDescription = label },
    ) {
        choices.forEachIndexed { index, choice ->
            val on = choice.value == selected
            val fill by animateColorAsState(if (on) palette.accent else Color.Transparent, motion.spec(MotionDurations.SHORT), label = "segment")
            val ink by animateColorAsState(if (on) palette.onAccent else palette.fg, motion.spec(MotionDurations.SHORT), label = "segment-text")
            val segment: @Composable () -> Unit = {
                Box(
                    contentAlignment = Alignment.Center,
                    modifier =
                        Modifier
                            .heightIn(min = 48.dp)
                            .widthIn(min = 64.dp)
                            .themeGlow(enabled = on, cornerRadius = 8.dp)
                            .background(fill)
                            .selectable(selected = on, enabled = enabled, role = Role.RadioButton) { onSelect(choice.value) }
                            .padding(horizontal = 12.dp),
                ) {
                    Text(choice.label, style = MaterialTheme.typography.labelLarge, color = ink, maxLines = 1)
                }
            }
            val tip = tips?.getOrNull(index)
            if (tip != null) Hint(label = tip) { segment() } else segment()
        }
    }
}

/** Rozbalovací výběr z možností volby. */
@Composable
private fun Select(label: String, choices: List<SchemaChoice>, selected: String, enabled: Boolean, onSelect: (String) -> Unit) {
    val palette = LocalSamarPalette.current
    var open by rememberSaveable(label) { mutableStateOf(false) }
    val current = choices.firstOrNull { it.value == selected }?.label ?: selected
    Box {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier =
                Modifier
                    .heightIn(min = 48.dp)
                    .widthIn(min = 160.dp, max = 320.dp)
                    .clip(MaterialTheme.shapes.small)
                    .border(1.dp, palette.border, MaterialTheme.shapes.small)
                    .background(palette.selection)
                    .clickable(enabled = enabled, role = Role.DropdownList, onClickLabel = label) { open = true }
                    .semantics { stateDescription = current }
                    .padding(horizontal = 12.dp),
        ) {
            Text(current, style = MaterialTheme.typography.bodyMedium, color = palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            Icon(Lucide.ChevronDown, contentDescription = null, tint = palette.fg, modifier = Modifier.size(18.dp))
        }
        SamarDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            choices.forEach { choice ->
                DropdownMenuItem(
                    text = { Text(choice.label, color = if (choice.value == selected) palette.accent else palette.fg) },
                    onClick = {
                        open = false
                        if (choice.value != selected) onSelect(choice.value)
                    },
                    trailingIcon = if (choice.value == selected) ({ Icon(Lucide.Check, contentDescription = null, tint = palette.accent) }) else null,
                    modifier = Modifier.heightIn(min = 48.dp),
                )
            }
        }
    }
}

/** Krokování čísla: − pole + (krok podle rozsahu jako na počítači), pole jde přepsat. */
@Composable
private fun Stepper(row: OptionRow, saving: Boolean, onWrite: (JsonElement) -> Unit) {
    val setting = row.setting
    val palette = LocalSamarPalette.current
    val min = setting.min ?: 0L
    val max = setting.max ?: Long.MAX_VALUE
    val value = row.value.longOrNull ?: setting.default.longOrNull ?: min
    val step = stepOf(setting)
    // Meze a hodnota v zobrazené jednotce (prodleva uložení v sekundách), zapisuje se uložená.
    val minText = shownNumber(setting, min)
    val maxText = shownWithUnit(setting, max)
    val decimal = decimalsOf(setting) > 0
    val fieldLabel = stringResource(R.string.settings_value_field, setting.label, minText, maxText)
    val stored = shownNumber(setting, value)
    var draft by rememberSaveable(setting.key, stored) { mutableStateOf(stored) }
    var error by remember(setting.key, stored) { mutableStateOf(false) }
    val commit: () -> Unit = {
        when (val parsed = parseOption(setting, draft)) {
            is OptionInput.Valid -> {
                error = false
                if (draft.trim() != stored) onWrite(parsed.value)
            }
            is OptionInput.OutOfRange -> error = true
        }
    }
    Column(horizontalAlignment = Alignment.End) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            StepButton(
                symbol = "−",
                tip = stringResource(R.string.settings_step_down, shownWithUnit(setting, step), shownWithUnit(setting, min)),
                enabled = !saving && value > min,
                onClick = { onWrite(JsonPrimitive(stepped(value, -step, min, max))) },
            )
            var focused by remember { mutableStateOf(false) }
            OutlinedTextField(
                value = draft,
                onValueChange = {
                    draft = it.filter { c -> c.isDigit() || c == '-' || (decimal && (c == ',' || c == '.')) }
                    error = false
                },
                singleLine = true,
                enabled = !saving,
                isError = error,
                textStyle = MaterialTheme.typography.bodyMedium.copy(textAlign = TextAlign.Center),
                suffix = if (setting.unit != null) ({ Text(setting.unit, color = palette.muted) }) else null,
                keyboardOptions =
                    KeyboardOptions(
                        keyboardType = if (decimal) KeyboardType.Decimal else KeyboardType.Number,
                        imeAction = ImeAction.Done,
                    ),
                keyboardActions = KeyboardActions(onDone = { commit() }),
                modifier =
                    Modifier
                        .width(104.dp)
                        .semantics { contentDescription = fieldLabel }
                        .onFocusChanged { state ->
                            if (focused && !state.isFocused) commit()
                            focused = state.isFocused
                        },
            )
            StepButton(
                symbol = "+",
                tip = stringResource(R.string.settings_step_up, shownWithUnit(setting, step), maxText),
                enabled = !saving && value < max,
                onClick = { onWrite(JsonPrimitive(stepped(value, step, min, max))) },
            )
        }
        if (error) {
            Text(stringResource(if (decimal) R.string.settings_error_range_decimal else R.string.settings_error_range, minText, maxText), style = MaterialTheme.typography.labelSmall, color = palette.error)
        }
    }
}

@Composable
private fun StepButton(symbol: String, tip: String, enabled: Boolean, onClick: () -> Unit) {
    val palette = LocalSamarPalette.current
    Hint(label = tip) {
        Box(
            contentAlignment = Alignment.Center,
            modifier =
                Modifier
                    .size(48.dp)
                    .clip(MaterialTheme.shapes.extraSmall)
                    .clickable(enabled = enabled, role = Role.Button, onClickLabel = tip, onClick = onClick)
                    .semantics { contentDescription = tip },
        ) {
            Text(symbol, style = MaterialTheme.typography.titleLarge, color = if (enabled) palette.fg else palette.muted)
        }
    }
}

/** Textové pole; uloží se klávesou Hotovo, tlačítkem ✓ nebo odchodem z pole. */
@Composable
private fun TextOption(row: OptionRow, saving: Boolean, onWrite: (JsonElement) -> Unit) {
    val setting = row.setting
    val palette = LocalSamarPalette.current
    val stored = row.value.content
    var draft by rememberSaveable(setting.key, stored) { mutableStateOf(stored) }
    val dirty = draft != stored
    val commit: () -> Unit = {
        val parsed = parseOption(setting, draft)
        if (dirty && parsed is OptionInput.Valid) onWrite(parsed.value)
    }
    // Formát data periodické poznámky: náhled názvu podle dnešního data.
    val dateFormat = DateFormatPreview.isDateFormat(setting.key)
    val sample = remember(setting.key) { DateFormatPreview.sampleDate(setting.key, LocalDate.now()) }
    val preview =
        if (dateFormat) {
            DateFormatPreview.format(draft, sample)?.let { stringResource(R.string.settings_date_preview, it) }
                ?: stringResource(R.string.settings_date_preview_none)
        } else {
            null
        }
    var focused by remember { mutableStateOf(false) }
    OutlinedTextField(
        value = draft,
        onValueChange = { draft = it },
        singleLine = true,
        enabled = !saving,
        placeholder = { if (setting.default.content.isNotEmpty()) Text(setting.default.content, color = palette.muted) },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done, autoCorrectEnabled = false),
        keyboardActions = KeyboardActions(onDone = { commit() }),
        trailingIcon = {
            when {
                saving -> CircularProgressIndicator(modifier = Modifier.size(20.dp), strokeWidth = 2.dp)
                dirty ->
                    HintIconButton(icon = Lucide.Check, label = stringResource(R.string.settings_text_save), onClick = commit)
                else -> {}
            }
        },
        supportingText = preview?.let { text -> { Text(text, color = palette.fg) } },
        modifier =
            Modifier
                .widthIn(min = 200.dp, max = 360.dp)
                .fillMaxWidth()
                .semantics { contentDescription = setting.label }
                .onFocusChanged { state ->
                    // Klepnutí jinam neztratí rozepsanou hodnotu.
                    if (focused && !state.isFocused) commit()
                    focused = state.isFocused
                },
    )
}

/**
 * Přepínač s popisem jako řádek (zapnutí modulu). S [wholeRow] je celý řádek jeden dotykový cíl,
 * bez něj přepíná jen přepínač vpravo, aby se klepnutím vedle nic nestalo.
 */
@Composable
internal fun ToggleLine(
    title: String,
    description: String?,
    checked: Boolean,
    enabled: Boolean,
    onChange: (Boolean) -> Unit,
    dot: Boolean = false,
    wholeRow: Boolean = true,
) {
    val palette = LocalSamarPalette.current
    val rowToggle =
        if (wholeRow) {
            Modifier.toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onChange)
        } else {
            Modifier
        }
    Column(Modifier.fillMaxWidth()) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = RowMinHeight)
                    .then(rowToggle)
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(title, style = MaterialTheme.typography.bodyLarge, color = palette.heading)
                    if (dot) StatusDot(checked)
                }
                if (!description.isNullOrEmpty()) {
                    Text(description, style = MaterialTheme.typography.bodySmall, color = palette.muted)
                }
            }
            Switch(
                checked = checked,
                onCheckedChange = onChange.takeUnless { wholeRow },
                enabled = enabled,
                // Samostatný přepínač nemá u sebe název, čtečka ho dostane tady.
                modifier =
                    Modifier
                        .themeGlow(enabled = checked, cornerRadius = 16.dp)
                        .then(if (wholeRow) Modifier else Modifier.semantics { contentDescription = title }),
            )
        }
        HorizontalDivider(color = palette.border)
    }
}

/** Tečka stavu modulu: zapnutý svítí zvýrazněním, vypnutý je tlumený. */
@Composable
internal fun StatusDot(on: Boolean, modifier: Modifier = Modifier) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val color by animateColorAsState(if (on) palette.accent else palette.border, motion.spec(MotionDurations.SHORT), label = "tečka")
    Box(
        modifier
            .size(8.dp)
            .themeGlow(enabled = on, cornerRadius = 4.dp)
            .background(color, androidx.compose.foundation.shape.CircleShape),
    )
}
