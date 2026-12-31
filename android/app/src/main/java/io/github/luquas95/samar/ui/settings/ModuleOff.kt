package io.github.luquas95.samar.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.theme.Lucide

/**
 * Totéž co [ModuleOffScreen] jako oddíl uvnitř jiné obrazovky (úkoly v kalendáři na obrazovce
 * Synchronizace): modul je vypnutý a kde ho zapnout.
 */
@Composable
internal fun ModuleOffNote(moduleName: String) {
    Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
        Text(text = stringResource(R.string.settings_module_off, moduleName), style = MaterialTheme.typography.bodyLarge)
        Text(
            text = stringResource(R.string.settings_module_off_hint),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 8.dp),
        )
    }
}

/**
 * Obrazovka vypnutého modulu (ADR 0009): na cíl se dá dostat přímou navigací (paleta, odkaz),
 * i když ho aplikace s vypnutým modulem nenabízí. [moduleName] = název modulu, [title] = titulek
 * obrazovky. Používají ho i balíky úkolů a tagů.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ModuleOffScreen(title: String, moduleName: String, onBack: () -> Unit) {
    Scaffold(
        topBar = {
            TopAppBar(
                colors = samarTopBarColors(),
                title = { Text(title) },
                navigationIcon = { TopBarNavigation(onBack = onBack) },
            )
        },
    ) { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).padding(24.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = stringResource(R.string.settings_module_off, moduleName),
                style = MaterialTheme.typography.bodyLarge,
                textAlign = TextAlign.Center,
            )
            Text(
                text = stringResource(R.string.settings_module_off_hint),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = 8.dp),
            )
        }
    }
}
