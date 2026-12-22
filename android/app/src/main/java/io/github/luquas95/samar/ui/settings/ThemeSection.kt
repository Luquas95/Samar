package io.github.luquas95.samar.ui.settings

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.SchemaChoice
import io.github.luquas95.samar.ui.theme.DarkPalette
import io.github.luquas95.samar.ui.theme.DefaultPalette
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.MotionDurations
import io.github.luquas95.samar.ui.theme.SamarPalette
import io.github.luquas95.samar.ui.theme.ThemeId
import io.github.luquas95.samar.ui.theme.paletteOf
import io.github.luquas95.samar.ui.theme.themeGlow

/** Barvy náhledu tématu v dlaždici: pozadí, lišty, text, tlumený text, zvýraznění. */
private fun swatches(palette: SamarPalette): List<Color> = listOf(palette.bg, palette.bars, palette.fg, palette.muted, palette.accent)

/**
 * Výběr tématu z dlaždic s náhledem barev (jako na počítači). [choices] jsou možnosti volby
 * `theme.preset` ze schématu jádra (stejné názvy jako na počítači), [selected] = id tématu.
 * Téma se ukládá na zařízení (`ThemeStore`), ne do `config.toml` vaultu.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ThemeTiles(choices: List<SchemaChoice>, selected: String, onSelect: (String) -> Unit, modifier: Modifier = Modifier) {
    FlowRow(
        modifier = modifier.selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        choices.forEach { choice ->
            val id = ThemeId.of(choice.value) ?: return@forEach
            ThemeTile(id, choice.label, selected = choice.value == selected, onClick = { onSelect(choice.value) })
        }
    }
}

@Composable
private fun ThemeTile(id: ThemeId, label: String, selected: Boolean, onClick: () -> Unit) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val selectedLabel = stringResource(R.string.settings_theme_selected)
    val border by animateColorAsState(if (selected) palette.accent else palette.border, motion.spec(MotionDurations.SHORT), label = "téma")
    val colors: List<Color> =
        if (id == ThemeId.SYSTEM) {
            // Podle systému: půl Default, půl Dark.
            swatches(DefaultPalette).take(3) + swatches(DarkPalette).takeLast(2)
        } else {
            swatches(paletteOf(id, systemDark = false))
        }
    Column(
        modifier =
            Modifier
                // Pevná šířka: dlaždice zůstanou kompaktní a ve FlowRow se řadí vedle sebe.
                .width(112.dp)
                .themeGlow(enabled = selected, cornerRadius = 8.dp)
                .clip(MaterialTheme.shapes.small)
                .border(if (selected) 2.dp else 1.dp, border, MaterialTheme.shapes.small)
                .background(if (selected) palette.selection else Color.Transparent)
                .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
                .semantics { if (selected) stateDescription = selectedLabel }
                .heightIn(min = 56.dp)
                .padding(6.dp),
    ) {
        Row(Modifier.clip(MaterialTheme.shapes.extraSmall)) {
            colors.forEach { color -> Box(Modifier.width(18.dp).height(22.dp).background(color)) }
        }
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            color = if (selected) palette.accent else palette.fg,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 4.dp).fillMaxWidth(),
        )
    }
}
