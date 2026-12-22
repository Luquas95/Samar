package io.github.luquas95.samar.ui.settings

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ModuleIds
import io.github.luquas95.samar.ui.common.HintIconButton
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.MotionDurations

/** Ikona oddílu skupiny Samar (sada Lucide přibalená v aplikaci). */
internal fun sectionIcon(id: String): ImageVector =
    when (id) {
        AndroidSettings.GENERAL -> Lucide.Wrench
        AndroidSettings.APPEARANCE -> Lucide.Palette
        AndroidSettings.HOME -> Lucide.House
        AndroidSettings.EDITOR -> Lucide.Pencil
        AndroidSettings.FILES -> Lucide.FolderOpen
        AndroidSettings.ABOUT -> Lucide.Info
        else -> Lucide.Blocks
    }

/** Ikona modulu: moduly se sekcí v řadě ikon mají stejnou, ostatní obecnou (jako počítač). */
internal fun moduleIcon(id: String): ImageVector =
    when (id) {
        ModuleIds.TASKS, ModuleIds.TASK_VIEWS -> Lucide.CircleCheck
        ModuleIds.CALENDAR, ModuleIds.DAILY_NOTES -> Lucide.Calendar
        ModuleIds.TEMPLATES -> Lucide.FileText
        ModuleIds.SYNC -> Lucide.RefreshCw
        ModuleIds.HISTORY -> Lucide.History
        else -> Lucide.Blocks
    }

/**
 * Navigace nastavení (issue #306): pole „Hledat v nastavení…“, skupina Samar, skupina
 * „Moduly · N z M zapnuto“ s tečkou stavu a „Všechny moduly…“. Na tabletu je v levém panelu,
 * na telefonu je to první obrazovka Nastavení. [current] = otevřený oddíl (zvýrazněný).
 */
@Composable
internal fun SettingsNav(
    state: SettingsUiState,
    current: String?,
    onSearch: (String) -> Unit,
    onSection: (String) -> Unit,
    modifier: Modifier = Modifier,
    /** Obsah pod polem hledání místo skupin (výsledky hledání na telefonu). */
    replacement: (@Composable ColumnScope.() -> Unit)? = null,
) {
    val palette = LocalSamarPalette.current
    Column(modifier) {
        OutlinedTextField(
            value = state.query,
            onValueChange = onSearch,
            singleLine = true,
            placeholder = { Text(stringResource(R.string.settings_search_hint), color = palette.muted) },
            leadingIcon = { Icon(Lucide.Search, contentDescription = null, tint = palette.muted, modifier = Modifier.size(18.dp)) },
            trailingIcon =
                if (state.query.isNotEmpty()) {
                    { HintIconButton(icon = Lucide.X, label = stringResource(R.string.settings_search_clear), onClick = { onSearch("") }) }
                } else {
                    null
                },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search, autoCorrectEnabled = false),
            keyboardActions = KeyboardActions(onSearch = {}),
            shape = MaterialTheme.shapes.small,
            modifier =
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 6.dp),
        )
        if (replacement != null) {
            replacement()
            return@Column
        }
        val sections = AndroidSettings.sections(state.schema)
        val modules = AndroidSettings.navModules(state.schema, state.modules)
        val (on, total) = AndroidSettings.moduleCount(state.modules)
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 8.dp)) {
            item(key = "samar") { GroupLabel(stringResource(R.string.settings_group_samar)) }
            items(sections, key = { "s-" + it.first }) { (id, name) ->
                NavItem(
                    icon = sectionIcon(id),
                    label = name,
                    tip = stringResource(R.string.settings_nav_section_tip, name),
                    selected = id == current && !state.searching,
                    onClick = { onSection(id) },
                )
            }
            if (state.hasVault && state.modules.isNotEmpty()) {
                item(key = "modules") { GroupLabel(stringResource(R.string.settings_group_modules, on, total)) }
                items(modules, key = { "m-" + it.id }) { module ->
                    NavItem(
                        icon = moduleIcon(module.id),
                        label = moduleName(module),
                        tip = stringResource(R.string.settings_nav_module_tip, moduleName(module)),
                        selected = module.id == current && !state.searching,
                        onClick = { onSection(module.id) },
                        moduleOn = module.enabled,
                    )
                }
                item(key = "all") {
                    NavItem(
                        icon = Lucide.Blocks,
                        label = stringResource(R.string.settings_all_modules_link),
                        tip = stringResource(R.string.settings_nav_section_tip, stringResource(R.string.settings_all_modules)),
                        selected = current == AndroidSettings.ALL_MODULES && !state.searching,
                        onClick = { onSection(AndroidSettings.ALL_MODULES) },
                    )
                }
            }
        }
    }
}

/** Název modulu na Androidu (některé moduly tu mají výstižnější název). */
@Composable
internal fun moduleName(module: io.github.luquas95.samar.core.ModuleInfo): String =
    ModuleTexts.name(module.id)?.let { stringResource(it) } ?: module.name

@Composable
private fun GroupLabel(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelMedium,
        color = LocalSamarPalette.current.muted,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp).semantics { heading() },
    )
}

/** Položka navigace: ikona, název, u modulu tečka stavu; vybraná má podklad výběru. */
@Composable
private fun NavItem(
    icon: ImageVector,
    label: String,
    tip: String,
    selected: Boolean,
    onClick: () -> Unit,
    moduleOn: Boolean? = null,
) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val background by animateColorAsState(if (selected) palette.selection else Color.Transparent, motion.spec(MotionDurations.SHORT), label = "oddíl")
    val ink by animateColorAsState(if (selected) palette.accent else palette.fg, motion.spec(MotionDurations.SHORT), label = "oddíl-text")
    val select = onClick
    val stateText = moduleOn?.let { stringResource(if (it) R.string.settings_module_state_on else R.string.settings_module_state_off) }
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp)
                .heightIn(min = 48.dp)
                .clip(MaterialTheme.shapes.extraSmall)
                .background(background)
                .selectable(selected = selected, role = Role.Tab, onClick = onClick)
                .semantics {
                    onClick(label = tip) {
                        select()
                        true
                    }
                    if (stateText != null) stateDescription = stateText
                }
                .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(icon, contentDescription = null, tint = if (selected) palette.accent else palette.muted, modifier = Modifier.size(18.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = ink, modifier = Modifier.weight(1f))
        if (moduleOn != null) StatusDot(moduleOn, Modifier.padding(end = 8.dp))
    }
}
