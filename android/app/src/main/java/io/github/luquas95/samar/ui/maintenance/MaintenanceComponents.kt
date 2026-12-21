package io.github.luquas95.samar.ui.maintenance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.theme.ArtLayout
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.SkinSpot
import io.github.luquas95.samar.ui.theme.skinArt

/** Kostra obrazovky údržby: lišta s tlačítkem Zpět, akcemi a hláškami, oddělená čarou. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun MaintenanceScaffold(
    title: String,
    onBack: () -> Unit,
    snackbar: SnackbarHostState,
    subtitle: String? = null,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable (PaddingValues) -> Unit,
) {
    val palette = LocalSamarPalette.current
    Scaffold(
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            Column {
                TopAppBar(
                    colors = samarTopBarColors(),
                    navigationIcon = { TopBarNavigation(onBack = onBack) },
                    title = {
                        Column {
                            Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                            if (subtitle != null) {
                                Text(
                                    subtitle,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = palette.muted,
                                )
                            }
                        }
                    },
                    actions = actions,
                )
                HorizontalDivider(color = palette.border)
            }
        },
        content = content,
    )
}

/** Zpráva přes celou plochu (načítání, prázdný stav, chyba) s volitelným tlačítkem. */
@Composable
internal fun CenteredInfo(
    text: String,
    progress: Boolean = false,
    action: String? = null,
    onAction: () -> Unit = {},
    modifier: Modifier = Modifier,
    art: SkinSpot? = null,
) {
    // Skin tématu (UFO): ilustrace nad zprávou a hvězdy, jen když se vejdou vedle textu.
    val skin = art?.let { skinArt(it) }
    if (skin == null) {
        InfoBody(text, progress, action, onAction, modifier.fillMaxSize())
    } else {
        ArtLayout(hero = skin, modifier = modifier.fillMaxSize(), stars = true) {
            InfoBody(text, progress, action, onAction, Modifier)
        }
    }
}

@Composable
private fun InfoBody(text: String, progress: Boolean, action: String?, onAction: () -> Unit, modifier: Modifier) {
    val palette = LocalSamarPalette.current
    Column(
        modifier = modifier.padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (progress) CircularProgressIndicator(color = palette.accent)
        Text(
            text = text,
            style = MaterialTheme.typography.bodyMedium,
            color = palette.muted,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(top = 16.dp),
        )
        if (action != null) {
            TextButton(onClick = onAction, modifier = Modifier.padding(top = 8.dp)) { Text(action) }
        }
    }
}
