package io.github.luquas95.samar.ui.settings

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.DarkPalette
import io.github.luquas95.samar.ui.theme.DefaultPalette
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.MotionDurations
import io.github.luquas95.samar.ui.theme.SamarPalette
import io.github.luquas95.samar.ui.theme.ThemeId
import io.github.luquas95.samar.ui.theme.paletteOf
import io.github.luquas95.samar.ui.theme.themeGlow

/** Název a popis tématu v Nastavení. */
internal fun ThemeId.title(): Int =
    when (this) {
        ThemeId.DEFAULT -> R.string.settings_theme_default
        ThemeId.DARK -> R.string.settings_theme_dark
        ThemeId.OCEAN -> R.string.settings_theme_ocean
        ThemeId.X -> R.string.settings_theme_x
        ThemeId.UFO -> R.string.settings_theme_ufo
        ThemeId.AMOLED -> R.string.settings_theme_amoled
        ThemeId.SYSTEM -> R.string.settings_theme_system
    }

internal fun ThemeId.summary(): Int =
    when (this) {
        ThemeId.DEFAULT -> R.string.settings_theme_default_desc
        ThemeId.DARK -> R.string.settings_theme_dark_desc
        ThemeId.OCEAN -> R.string.settings_theme_ocean_desc
        ThemeId.X -> R.string.settings_theme_x_desc
        ThemeId.UFO -> R.string.settings_theme_ufo_desc
        ThemeId.AMOLED -> R.string.settings_theme_amoled_desc
        ThemeId.SYSTEM -> R.string.settings_theme_system_desc
    }

/**
 * Vzhled: výběr tématu s náhledem barev (sedm témat, issue #300) a volba „Omezit animace“.
 * Téma i omezení animací se ukládají na zařízení (`ThemeStore`, klíče `theme.preset`
 * a `appearance.reduce-motion`), ne do `config.toml` vaultu.
 */
@Composable
internal fun ThemeSection(
    theme: ThemeId,
    onTheme: (ThemeId) -> Unit,
    reduceMotion: Boolean,
    onReduceMotion: (Boolean) -> Unit,
) {
    SectionHeader(stringResource(R.string.settings_theme_title), divider = false)
    Column(modifier = Modifier.selectableGroup().padding(horizontal = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        ThemeId.entries.forEach { id ->
            ThemeOption(id, selected = id == theme, onClick = { onTheme(id) })
        }
    }
    SectionHeader(stringResource(R.string.settings_motion_title))
    SwitchRow(
        title = stringResource(R.string.settings_reduce_motion),
        description = stringResource(R.string.settings_reduce_motion_desc),
        checked = reduceMotion,
        onCheckedChange = onReduceMotion,
    )
}

/** Řádek tématu: náhled barev (pozadí, plocha, text, zvýraznění), název a popis. */
@Composable
private fun ThemeOption(id: ThemeId, selected: Boolean, onClick: () -> Unit) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val selectedLabel = stringResource(R.string.settings_theme_selected)
    val border by animateColorAsState(if (selected) palette.accent else palette.border, motion.spec(MotionDurations.SHORT), label = "téma")
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .heightIn(min = RowMinHeight)
                .themeGlow(enabled = selected, cornerRadius = 8.dp)
                .clip(MaterialTheme.shapes.small)
                .border(if (selected) 2.dp else 1.dp, border, MaterialTheme.shapes.small)
                .background(if (selected) palette.selection else Color.Transparent)
                .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
                .semantics { if (selected) stateDescription = selectedLabel }
                .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (id == ThemeId.SYSTEM) {
            // Systém: půl Default, půl Dark.
            Row(Modifier.clip(MaterialTheme.shapes.extraSmall)) {
                ThemePreview(DefaultPalette, Modifier.width(28.dp))
                ThemePreview(DarkPalette, Modifier.width(28.dp))
            }
        } else {
            ThemePreview(paletteOf(id, systemDark = false), Modifier.width(56.dp).clip(MaterialTheme.shapes.extraSmall))
        }
        Column(Modifier.weight(1f)) {
            Text(stringResource(id.title()), style = MaterialTheme.typography.bodyLarge, color = palette.heading)
            Text(stringResource(id.summary()), style = MaterialTheme.typography.bodySmall, color = palette.muted)
        }
        if (selected) Icon(Lucide.Check, contentDescription = null, tint = palette.accent, modifier = Modifier.size(20.dp))
    }
}

/** Náhled barev tématu: pozadí s plochou, řádek textu a tečka zvýraznění. */
@Composable
private fun ThemePreview(colors: SamarPalette, modifier: Modifier = Modifier) {
    Box(modifier.heightIn(min = 40.dp).background(colors.bg).border(1.dp, colors.border)) {
        Column(Modifier.padding(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Box(Modifier.fillMaxWidth().heightIn(min = 6.dp).background(colors.heading, CircleShape))
            Box(Modifier.fillMaxWidth(0.7f).heightIn(min = 4.dp).background(colors.fg, CircleShape))
            Box(Modifier.size(10.dp).background(colors.accent, CircleShape))
        }
    }
}
