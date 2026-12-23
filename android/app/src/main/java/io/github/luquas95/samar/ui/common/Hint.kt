@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.common

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipAnchorPosition
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/**
 * Bublina s popisem (ADR 0056): jediný pomocník pro popis ovládacího prvku. Na dotykovém displeji
 * se ukáže po dlouhém stisku, s myší nebo perem po najetí. [label] je název akce (stejný text
 * dostane čtečka obrazovky jako `contentDescription`), [shortcut] klávesová zkratka, je-li.
 * V tématu UFO má bublina zelenou záři (obrys v barvě záře). Objevení a zmizení řídí schéma pohybu
 * Material z tématu, takže s „Omezit animace“ nebo systémovým „Odstranit animace“ je okamžité.
 * Prvky s protějškem na počítači berou [label] ze společné tabulky [Tips].
 */
@Composable
fun Hint(
    label: String,
    modifier: Modifier = Modifier,
    shortcut: String? = null,
    position: TooltipAnchorPosition = TooltipAnchorPosition.Below,
    content: @Composable () -> Unit,
) {
    val palette = LocalSamarPalette.current
    val glow = palette.effects.glow
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(position, 4.dp),
        tooltip = {
            PlainTooltip(
                containerColor = palette.heading,
                contentColor = palette.bg,
                modifier = if (glow != null) Modifier.border(1.dp, glow, MaterialTheme.shapes.extraSmall) else Modifier,
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(label)
                    if (shortcut != null) Text(shortcut, fontFamily = FontFamily.Monospace)
                }
            }
        },
        state = rememberTooltipState(),
        modifier = modifier,
    ) {
        content()
    }
}

/**
 * Tlačítko s ikonou bez popisku: vždy s bublinou a popisem pro čtečku obrazovky ([label]).
 * Cíl dotyku má aspoň 48 dp (výchozí [IconButton]).
 */
@Composable
fun HintIconButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shortcut: String? = null,
    tint: Color = Color.Unspecified,
) {
    Hint(label = label, shortcut = shortcut) {
        IconButton(onClick = onClick, enabled = enabled, modifier = modifier) {
            Icon(
                imageVector = icon,
                contentDescription = label,
                tint = if (tint == Color.Unspecified) LocalContentColor.current else tint,
            )
        }
    }
}
