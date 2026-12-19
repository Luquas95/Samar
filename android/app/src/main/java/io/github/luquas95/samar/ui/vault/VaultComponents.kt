package io.github.luquas95.samar.ui.vault

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/** Šířka, od které se používá rozložení pro tablet (Material: střední šířka okna). */
internal val WideLayoutMinWidth: Dp = 600.dp

/** Nejmenší výška dotykového řádku (ADR 0039). */
internal val TouchTarget: Dp = 48.dp

/** Jednorázová oznámení ve snackbaru; po zobrazení (nebo akci) je ViewModel smaže. */
@Composable
internal fun NoticeEffect(
    notices: List<Notice>,
    snackbar: SnackbarHostState,
    onShown: (Long) -> Unit,
    onAction: (NoticeAction) -> Unit = {},
) {
    val resources = LocalContext.current.resources
    val shown by rememberUpdatedState(onShown)
    val action by rememberUpdatedState(onAction)
    val notice = notices.firstOrNull()
    val actionLabel =
        when (notice?.action) {
            NoticeAction.REBUILD_INDEX -> stringResource(R.string.vault_action_rebuild_index)
            NoticeAction.RETRY_REFRESH -> stringResource(R.string.action_retry)
            is NoticeAction.UndoTrash, is NoticeAction.UndoMove -> stringResource(R.string.vault_action_undo)
            null -> null
        }
    LaunchedEffect(notice?.id) {
        if (notice == null) return@LaunchedEffect
        val result =
            snackbar.showSnackbar(
                message = notice.message.resolve(resources),
                actionLabel = actionLabel,
                withDismissAction = true,
                duration = if (actionLabel != null) SnackbarDuration.Long else SnackbarDuration.Short,
            )
        if (result == SnackbarResult.ActionPerformed) notice.action?.let(action)
        shown(notice.id)
    }
}

/** Načítání přes celou plochu, s textem pro čtečku obrazovky. */
@Composable
internal fun LoadingContent(label: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier.fillMaxSize().padding(24.dp).semantics { liveRegion = LiveRegionMode.Polite },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
    ) {
        CircularProgressIndicator()
        Text(label, style = MaterialTheme.typography.bodyLarge, textAlign = TextAlign.Center)
    }
}

/** Prázdný stav nebo chyba s volitelným tlačítkem. */
@Composable
internal fun MessageContent(
    title: String,
    modifier: Modifier = Modifier,
    text: String? = null,
    icon: ImageVector? = null,
    isError: Boolean = false,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    Column(
        modifier = modifier.fillMaxSize().padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
    ) {
        if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = if (isError) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(48.dp),
            )
        }
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            color = if (isError) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
            textAlign = TextAlign.Center,
            modifier = Modifier.widthIn(max = 560.dp),
        )
        if (text != null) {
            Text(
                text = text,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.widthIn(max = 560.dp),
            )
        }
        if (actionLabel != null && onAction != null) {
            Spacer(Modifier.height(4.dp))
            OutlinedButton(onClick = onAction, modifier = Modifier.heightIn(min = TouchTarget)) {
                Text(actionLabel)
            }
        }
    }
}

/** Textové pole jména s chybou pod polem a potvrzením klávesou Hotovo. */
@Composable
internal fun NameField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    error: String?,
    onDone: () -> Unit,
    modifier: Modifier = Modifier,
    suffix: String? = null,
    enabled: Boolean = true,
) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        singleLine = true,
        enabled = enabled,
        isError = error != null,
        suffix = if (suffix != null) { { Text(suffix) } } else null,
        supportingText = if (error != null) { { Text(error) } } else null,
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { onDone() }),
        modifier = modifier.fillMaxWidth().focusRequester(focus),
    )
}

/** Jméno složky vaultu pro uživatele (kořen = „Kořen vaultu“). */
@Composable
internal fun folderLabel(path: String): String = if (path.isEmpty()) stringResource(R.string.vault_folder_root) else path

/** Výběr jedné složky ze seznamu (přesun, kopie do vaultu). */
@Composable
internal fun FolderChoiceList(
    folders: List<String>,
    selected: String?,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
    maxHeight: Dp = 320.dp,
) {
    val palette = LocalSamarPalette.current
    val listState = rememberLazyListState()
    // Předvybraná složka (např. složka nových poznámek) má být vidět hned po otevření.
    LaunchedEffect(folders.isNotEmpty()) {
        val index = folders.indexOf(selected)
        if (index > 0) listState.scrollToItem((index - 1).coerceAtLeast(0))
    }
    LazyColumn(modifier = modifier.fillMaxWidth().heightIn(max = maxHeight).selectableGroup(), state = listState) {
        items(folders, key = { it.ifEmpty { "/" } }) { folder ->
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = TouchTarget)
                        .selectable(selected = folder == selected, role = Role.RadioButton, onClick = { onSelect(folder) })
                        .padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(selected = folder == selected, onClick = null)
                Icon(
                    imageVector = if (folder.isEmpty()) VaultIcons.Storage else VaultIcons.Folder,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.padding(horizontal = 12.dp).size(20.dp),
                )
                Text(
                    text = folderLabel(folder),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodyLarge,
                )
            }
            HorizontalDivider(color = palette.border)
        }
    }
}

/** Hlavní a vedlejší tlačítko pod sebou (dialog s víc možnostmi). */
@Composable
internal fun StackedButtons(
    primaryLabel: String,
    onPrimary: () -> Unit,
    secondaryLabel: String?,
    onSecondary: (() -> Unit)?,
    enabled: Boolean,
) {
    Column(modifier = Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = onPrimary, enabled = enabled, modifier = Modifier.fillMaxWidth().heightIn(min = TouchTarget)) {
            Text(primaryLabel)
        }
        if (secondaryLabel != null && onSecondary != null) {
            OutlinedButton(
                onClick = onSecondary,
                enabled = enabled,
                modifier = Modifier.fillMaxWidth().heightIn(min = TouchTarget),
            ) {
                Text(secondaryLabel)
            }
        }
    }
}

/** Ukazatel průběhu na místě, kde jinak stojí obsah dialogu. */
@Composable
internal fun InlineProgress(modifier: Modifier = Modifier) {
    Box(modifier = modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) {
        CircularProgressIndicator()
    }
}
