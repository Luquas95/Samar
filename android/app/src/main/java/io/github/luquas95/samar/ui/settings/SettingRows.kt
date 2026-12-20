package io.github.luquas95.samar.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.ui.common.hintOf
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import kotlinx.coroutines.flow.collectLatest
import java.time.LocalDate
import kotlinx.serialization.json.JsonPrimitive

/** Nejširší obsah na tabletu: řádky se nenatahují přes celou šířku. */
internal val ContentMaxWidth = 720.dp

/** Nejmenší výška dotykového řádku (ADR 0039: cíle aspoň 48 dp). */
internal val RowMinHeight = 56.dp

/** Obsah obrazovky vycentrovaný a s omezenou šířkou (telefon i tablet). */
@Composable
internal fun CenteredContent(modifier: Modifier = Modifier, content: @Composable (Modifier) -> Unit) {
    BoxWithConstraints(modifier = modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        val horizontal = if (maxWidth > ContentMaxWidth) 24.dp else 0.dp
        content(Modifier.widthIn(max = ContentMaxWidth).fillMaxWidth().padding(horizontal = horizontal))
    }
}

/** Text chyby jádra s případnou radou. */
@Composable
internal fun errorText(error: UiError): String {
    val hint = hintOf(SamarException(error.code, error.message))
    return if (hint == null) error.message else error.message + "\n" + stringResource(hint)
}

/** Nadpis oddílu s čarou nad ním (oddělení čarou, ne plochou: DESIGN.md). */
@Composable
internal fun SectionHeader(title: String, modifier: Modifier = Modifier, divider: Boolean = true) {
    Column(modifier = modifier.fillMaxWidth()) {
        if (divider) HorizontalDivider(color = LocalSamarPalette.current.border)
        // Nadpis oddílu je výraznější než volby pod ním (NAS-6): titleMedium tučně.
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 24.dp, bottom = 8.dp).semantics { heading() },
        )
    }
}

/** Popis volby a vrstva, kam se zapisuje. */
@Composable
private fun SettingCaption(description: String?, scope: ConfigScope?, overridden: Boolean) {
    if (!description.isNullOrEmpty()) {
        Text(
            text = description,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    if (scope != null) {
        Text(
            text =
                stringResource(
                    if (scope == ConfigScope.GLOBAL) R.string.settings_scope_device else R.string.settings_scope_vault,
                ),
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    if (overridden) {
        Text(
            text = stringResource(R.string.settings_overridden_by_vault),
            style = MaterialTheme.typography.labelSmall,
            color = LocalSamarPalette.current.warning,
        )
    }
}

/** Přepínač: celý řádek je jeden dotykový cíl s rolí Switch. */
@Composable
internal fun SwitchRow(
    title: String,
    description: String?,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    scope: ConfigScope? = null,
    overridden: Boolean = false,
) {
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .heightIn(min = RowMinHeight)
                .toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onCheckedChange)
                .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(text = title, style = MaterialTheme.typography.bodyLarge)
            SettingCaption(description, scope, overridden)
        }
        // Stav čte čtečka z řádku (toggleable), přepínač sám klik nepřijímá.
        Switch(checked = checked, onCheckedChange = null, enabled = enabled)
    }
}

/** Řádek, který otevře další obrazovku nebo dialog. */
@Composable
internal fun ClickRow(
    title: String,
    subtitle: String?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    showArrow: Boolean = true,
    trailing: @Composable (() -> Unit)? = null,
) {
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .heightIn(min = RowMinHeight)
                .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
                .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.bodyLarge,
                color = if (enabled) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (!subtitle.isNullOrEmpty()) {
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (trailing != null) {
            trailing()
        } else if (showArrow) {
            Icon(
                imageVector = Icons.AutoMirrored.Filled.KeyboardArrowRight,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** Řádek jen s textem (údaj, který nejde měnit). */
@Composable
internal fun InfoRow(title: String, value: String, modifier: Modifier = Modifier, valueColor: androidx.compose.ui.graphics.Color? = null) {
    Column(
        modifier =
            modifier
                .fillMaxWidth()
                .heightIn(min = RowMinHeight)
                .padding(horizontal = 16.dp, vertical = 8.dp)
                .semantics(mergeDescendants = true) {},
        verticalArrangement = Arrangement.Center,
    ) {
        Text(text = title, style = MaterialTheme.typography.bodyLarge)
        Text(
            text = value,
            style = MaterialTheme.typography.bodySmall,
            color = valueColor ?: MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** Výběr jedné možnosti v dialogu s přepínači. */
@Composable
internal fun ChoiceDialog(
    title: String,
    options: List<Pair<String, String>>,
    selected: String,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(modifier = Modifier.selectableGroup().verticalScroll(rememberScrollState())) {
                options.forEach { (wire, label) ->
                    Row(
                        modifier =
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = 48.dp)
                                .selectable(selected = wire == selected, role = Role.RadioButton) { onSelect(wire) },
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        RadioButton(selected = wire == selected, onClick = null)
                        Text(text = label, style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
        },
    )
}

/**
 * Řádek volby ze schématu: podle typu přepínač, výběr nebo textové pole.
 * [onWrite] s `null` vrátí výchozí hodnotu (volba se z `config.toml` odebere).
 */
@Composable
internal fun SettingRowView(
    row: SettingRow,
    showScope: Boolean = true,
    onWrite: (kotlinx.serialization.json.JsonElement?) -> Unit,
) {
    val spec = row.spec
    val title = stringResource(spec.label)
    val description = stringResource(spec.description)
    // Rozsah (vault × zařízení) jen tam, kde se liší od záhlaví oddílu (NAS-2).
    val scope = if (showScope) spec.scope else null
    val resettable = canReset(spec, row.value, row.isSet)
    when (val kind = spec.kind) {
        SettingKind.Bool -> {
            val checked = (row.value as? SettingValue.Bool)?.value ?: false
            SwitchRow(
                title = title,
                description = description,
                checked = checked,
                onCheckedChange = { onWrite(JsonPrimitive(it)) },
                enabled = !row.saving,
                scope = scope,
                overridden = row.overriddenByVault,
            )
        }
        is SettingKind.Presets -> {
            var open by rememberSaveable(spec.key) { mutableStateOf(false) }
            val current = (row.value as? SettingValue.Int)?.value ?: 0L
            val custom = kind.options.none { it.value == current }
            val customLabel = stringResource(R.string.settings_preset_custom, current)
            val options =
                (if (custom) listOf(current.toString() to customLabel) else emptyList()) +
                    kind.options.map { it.value.toString() to stringResource(it.label) }
            ClickRow(
                title = title,
                subtitle = options.firstOrNull { it.first == current.toString() }?.second,
                onClick = { open = true },
                enabled = !row.saving,
            )
            Column(modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp)) {
                SettingCaption(description, scope, row.overriddenByVault)
                ResetButton(visible = resettable, enabled = !row.saving) { onWrite(null) }
            }
            if (open) {
                ChoiceDialog(
                    title = title,
                    options = options,
                    selected = current.toString(),
                    onSelect = {
                        open = false
                        val value = it.toLongOrNull()
                        if (value != null && value != current) onWrite(JsonPrimitive(value))
                    },
                    onDismiss = { open = false },
                )
            }
        }
        is SettingKind.Choice -> {
            var open by rememberSaveable(spec.key) { mutableStateOf(false) }
            val current = (row.value as? SettingValue.Text)?.value.orEmpty()
            val options = kind.options.map { it.wire to stringResource(it.label) }
            val currentLabel = options.firstOrNull { it.first == current }?.second ?: current
            ClickRow(
                title = title,
                subtitle = currentLabel,
                onClick = { open = true },
                enabled = !row.saving,
            )
            Column(modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp)) {
                SettingCaption(description, scope, row.overriddenByVault)
                ResetButton(visible = resettable, enabled = !row.saving) { onWrite(null) }
            }
            if (open) {
                ChoiceDialog(
                    title = title,
                    options = options,
                    selected = current,
                    onSelect = {
                        open = false
                        if (it != current) onWrite(JsonPrimitive(it))
                    },
                    onDismiss = { open = false },
                )
            }
        }
        SettingKind.Text, is SettingKind.Int -> TextSettingRow(row, title, description, scope, resettable, onWrite)
    }
}

@Composable
private fun ResetButton(visible: Boolean, enabled: Boolean, onClick: () -> Unit) {
    if (!visible) return
    TextButton(onClick = onClick, enabled = enabled, modifier = Modifier.heightIn(min = 48.dp)) {
        Text(stringResource(R.string.settings_reset_default))
    }
}

/** Textové nebo číselné pole; uloží se tlačítkem ✓, klávesou Hotovo nebo odchodem z pole. */
@Composable
private fun TextSettingRow(
    row: SettingRow,
    title: String,
    description: String,
    scope: ConfigScope?,
    resettable: Boolean,
    onWrite: (kotlinx.serialization.json.JsonElement?) -> Unit,
) {
    val stored = inputOf(row.value)
    var draft by rememberSaveable(row.spec.key, stored) { mutableStateOf(stored) }
    var invalid by remember(row.spec.key, stored) { mutableStateOf<ParsedInput.OutOfRange?>(null) }
    val dirty = draft != stored
    val numeric = row.spec.kind is SettingKind.Int
    val commit: () -> Unit = {
        when (val parsed = parseInput(row.spec, draft)) {
            is ParsedInput.Valid -> {
                invalid = null
                if (dirty) onWrite(parsed.value)
            }
            is ParsedInput.OutOfRange -> {
                invalid = parsed
            }
            ParsedInput.Invalid -> {
                invalid = null
            }
        }
    }
    val range = invalid
    // Formát data periodické poznámky: náhled názvu (NAS-3) místo vysvětlování syntaxe.
    val dateFormat = DateFormatPreview.isDateFormat(row.spec.key)
    val sample = remember(row.spec.key) { DateFormatPreview.sampleDate(row.spec.key, LocalDate.now()) }
    val previewText =
        if (dateFormat) {
            val preview = DateFormatPreview.format(draft, sample)
            if (preview != null) {
                stringResource(R.string.settings_date_preview, preview)
            } else {
                stringResource(R.string.settings_date_preview_none)
            }
        } else {
            null
        }
    val rangeText = range?.let { stringResource(R.string.settings_error_range, it.min, it.max) }
    val supporting: (@Composable () -> Unit)? =
        when {
            rangeText != null -> {
                { Text(rangeText) }
            }
            previewText != null -> {
                { Text(text = previewText, color = MaterialTheme.colorScheme.onSurface) }
            }
            else -> null
        }
    var hadFocus by remember { mutableStateOf(false) }
    // Pole i s hláškou pod ním musí zůstat nad klávesnicí: posuvný seznam se posune při
    // zobrazení chyby a při každé změně výšky klávesnice, dokud je pole zaostřené.
    val bringIntoView = remember { BringIntoViewRequester() }
    val ime = WindowInsets.ime
    val density = LocalDensity.current
    LaunchedEffect(range) {
        if (range == null) return@LaunchedEffect
        withFrameNanos { }
        bringIntoView.bringIntoView()
    }
    LaunchedEffect(hadFocus) {
        if (!hadFocus) return@LaunchedEffect
        snapshotFlow { ime.getBottom(density) }.collectLatest { bringIntoView.bringIntoView() }
    }
    Column(
        modifier =
            Modifier.fillMaxWidth().bringIntoViewRequester(bringIntoView).padding(horizontal = 16.dp, vertical = 8.dp),
    ) {
        OutlinedTextField(
            value = draft,
            onValueChange = {
                draft = it
                invalid = null
            },
            label = { Text(title) },
            singleLine = true,
            enabled = !row.saving,
            isError = range != null,
            keyboardOptions =
                KeyboardOptions(
                    keyboardType = if (numeric) KeyboardType.Number else KeyboardType.Text,
                    imeAction = ImeAction.Done,
                    autoCorrectEnabled = false,
                ),
            keyboardActions = KeyboardActions(onDone = { commit() }),
            trailingIcon = {
                when {
                    row.saving -> CircularProgressIndicator(modifier = Modifier.size(20.dp), strokeWidth = 2.dp)
                    dirty ->
                        IconButton(onClick = { commit() }) {
                            Icon(Icons.Filled.Check, contentDescription = stringResource(R.string.action_save))
                        }
                    else -> {}
                }
            },
            supportingText = supporting,
            modifier =
                Modifier.fillMaxWidth().onFocusChanged { focus ->
                    // Klepnutí jinam neztratí rozepsanou hodnotu (dřív jen ✓ nebo Hotovo).
                    if (hadFocus && !focus.isFocused && dirty) commit()
                    hadFocus = focus.isFocused
                },
        )
        Box(modifier = Modifier.padding(top = 4.dp)) {
            Column {
                SettingCaption(description, scope, row.overriddenByVault)
                ResetButton(visible = resettable, enabled = !row.saving) { onWrite(null) }
            }
        }
    }
}
