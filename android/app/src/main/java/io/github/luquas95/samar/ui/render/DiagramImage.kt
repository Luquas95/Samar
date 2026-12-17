package io.github.luquas95.samar.ui.render

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

// Veřejné API balíku E pro vykreslené obrázky (Mermaid, LaTeX). Balík B (editor) ho jen volá;
// signatury jsou pevné, tělo doplní balík E (CoreTools.renderMermaid / renderMath, cache PNG).

/** Diagram Mermaid jako obrázek; chyba vykreslení = zdroj s hláškou. */
@Composable
fun MermaidImage(source: String, modifier: Modifier = Modifier) {
    Text(text = source, modifier = modifier, style = MaterialTheme.typography.bodySmall)
}

/** Vzorec LaTeX; [display] = blokový (`$$…$$`), jinak řádkový (`$…$`). */
@Composable
fun MathImage(latex: String, display: Boolean, modifier: Modifier = Modifier) {
    Text(text = latex, modifier = modifier, style = MaterialTheme.typography.bodySmall)
}
