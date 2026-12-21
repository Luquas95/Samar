package io.github.luquas95.samar.ui.search

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.common.hintOf
import io.github.luquas95.samar.ui.shell.TopBarNavigation
import io.github.luquas95.samar.ui.shell.samarTopBarColors
import io.github.luquas95.samar.ui.theme.ArtLayout
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.SkinSpot
import io.github.luquas95.samar.ui.theme.skinArt
import io.github.luquas95.samar.ui.theme.Lucide
import kotlinx.coroutines.launch

/** Šířka, od které se obsah rozloží do dvou panelů (tablet, telefon na šířku). */
internal val TwoPaneWidth: Dp = 600.dp

/** Šířka, od které mají Odkazy všechny panely vedle sebe. */
internal val ThreePaneWidth: Dp = 840.dp

/** Nejvyšší šířka jednoho sloupce výsledků, aby řádky na tabletu nebyly přes celou obrazovku. */
internal val ContentMaxWidth: Dp = 720.dp

/** Obrazovka balíku: horní lišta se zpět, čára pod ní (žádná šedá plocha, DESIGN.md). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SearchScaffold(
    title: String,
    onBack: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
    snackbarHost: @Composable () -> Unit = {},
    content: @Composable (PaddingValues) -> Unit,
) {
    val palette = LocalSamarPalette.current
    Scaffold(
        snackbarHost = snackbarHost,
        topBar = {
            Column {
                TopAppBar(
                    colors = samarTopBarColors(),
                    title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = { TopBarNavigation(onBack = onBack) },
                    actions = actions,
                )
                HorizontalDivider(color = palette.border)
            }
        },
        content = content,
    )
}

/** Obsah vystředěný na [ContentMaxWidth] (na telefonu přes celou šířku). */
@Composable
internal fun CenteredColumn(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Box(modifier = Modifier.widthIn(max = ContentMaxWidth).fillMaxSize()) { content() }
    }
}

/** Šířka dostupná obrazovce (pro rozhodnutí telefon / tablet). */
@Composable
internal fun WidthAware(modifier: Modifier = Modifier, content: @Composable (maxWidth: Dp) -> Unit) {
    BoxWithConstraints(modifier = modifier.fillMaxSize()) { content(maxWidth) }
}

/** Pole dotazu s ikonou hledání a tlačítkem pro smazání. */
@Composable
internal fun QueryField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    onSubmit: () -> Unit,
    modifier: Modifier = Modifier,
    focusRequester: FocusRequester? = null,
    imeAction: ImeAction = ImeAction.Search,
) {
    val palette = LocalSamarPalette.current
    val base = modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        modifier = if (focusRequester != null) base.focusRequester(focusRequester) else base,
        singleLine = true,
        placeholder = { Text(placeholder, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = { Icon(Lucide.Search, contentDescription = null) },
        trailingIcon = {
            if (value.isNotEmpty()) {
                IconButton(onClick = { onValueChange("") }) {
                    Icon(Lucide.X, contentDescription = stringResource(R.string.search_action_clear_query))
                }
            }
        },
        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = imeAction),
        keyboardActions = KeyboardActions(onSearch = { onSubmit() }, onGo = { onSubmit() }, onDone = { onSubmit() }),
        colors =
            OutlinedTextFieldDefaults.colors(
                unfocusedBorderColor = palette.border,
                focusedBorderColor = palette.accent,
            ),
    )
}

/** Tenký pruh průběhu (nezabírá místo, když se nenačítá, aby obsah neposkakoval). */
@Composable
internal fun LoadingBar(loading: Boolean, modifier: Modifier = Modifier) {
    Box(modifier = modifier.fillMaxWidth().height(2.dp)) {
        if (loading) LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
    }
}

/** Vystředěný indikátor načítání pro celé zobrazení. */
@Composable
internal fun LoadingState(modifier: Modifier = Modifier) {
    val description = stringResource(R.string.search_loading)
    Box(
        modifier = modifier.fillMaxSize().semantics { liveRegion = LiveRegionMode.Polite },
        contentAlignment = Alignment.Center,
    ) {
        CircularProgressIndicator(modifier = Modifier.semantics { this.contentDescription = description })
    }
}

/** Vystředěná zpráva (prázdný stav), případně s tlačítkem. */
@Composable
internal fun MessageState(
    text: String,
    modifier: Modifier = Modifier,
    detail: String? = null,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
    isError: Boolean = false,
    art: SkinSpot? = null,
) {
    // Skin tématu (UFO): ilustrace nad zprávou a hvězdy, jen když se vejdou vedle textu.
    val skin = art?.let { skinArt(it) }
    if (skin == null) {
        MessageBody(text, modifier.fillMaxSize(), detail, actionLabel, onAction, isError)
    } else {
        ArtLayout(hero = skin, modifier = modifier.fillMaxSize(), stars = true) {
            MessageBody(text, Modifier, detail, actionLabel, onAction, isError)
        }
    }
}

@Composable
private fun MessageBody(
    text: String,
    modifier: Modifier,
    detail: String?,
    actionLabel: String?,
    onAction: (() -> Unit)?,
    isError: Boolean,
) {
    Column(
        modifier = modifier.padding(24.dp).semantics(mergeDescendants = true) {
            liveRegion = LiveRegionMode.Polite
        },
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.titleMedium,
            color = if (isError) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
            textAlign = TextAlign.Center,
        )
        if (detail != null) {
            Text(
                text = detail,
                modifier = Modifier.padding(top = 8.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
        if (actionLabel != null && onAction != null) {
            OutlinedButton(onClick = onAction, modifier = Modifier.padding(top = 16.dp)) { Text(actionLabel) }
        }
    }
}

/** Text chyby pro uživatele: zpráva jádra a případná rada. */
@Composable
internal fun errorMessage(error: LoadError): Pair<String, String?> =
    when (error) {
        LoadError.NoVault -> stringResource(R.string.search_error_no_vault) to null
        LoadError.Conflict -> stringResource(R.string.search_error_conflict) to null
        is LoadError.Core -> {
            val message = error.error.message?.takeIf { it.isNotBlank() } ?: stringResource(R.string.error_title)
            message to hintOf(error.error)?.let { stringResource(it) }
        }
    }

/** Celoplošná chyba s tlačítkem „Zkusit znovu“. */
@Composable
internal fun ErrorState(error: LoadError, onRetry: () -> Unit, modifier: Modifier = Modifier) {
    val (message, hint) = errorMessage(error)
    MessageState(
        text = message,
        detail = hint,
        actionLabel = stringResource(R.string.action_retry),
        onAction = onRetry,
        isError = true,
        modifier = modifier,
    )
}

/** Nadpis oddílu seznamu (pro čtečku obrazovky jako nadpis). */
@Composable
internal fun SectionHeader(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        modifier = modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp).semantics { heading() },
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.primary,
    )
}

/** Čára mezi řádky seznamu. */
@Composable
internal fun RowDivider() {
    HorizontalDivider(color = LocalSamarPalette.current.border)
}

/** Styl zvýraznění nalezených znaků a slov. */
@Composable
internal fun matchStyle(): SpanStyle = SpanStyle(color = LocalSamarPalette.current.accent, fontWeight = FontWeight.Bold)

/** [text] se zvýrazněnými úseky [marks]. */
internal fun highlighted(text: String, marks: List<IntRange>, style: SpanStyle): AnnotatedString =
    buildAnnotatedString {
        append(text)
        for (mark in marks) {
            val start = mark.first.coerceIn(0, text.length)
            val end = (mark.last + 1).coerceIn(start, text.length)
            if (end > start) addStyle(style, start, end)
        }
    }

/** Plocha pro obsah pod horní lištou. */
internal fun Modifier.screenContent(padding: PaddingValues): Modifier = this.fillMaxSize().padding(padding)

/** Řádek s počtem výsledků; čtečka obrazovky ho ohlásí po změně. */
internal fun Modifier.screenCount(): Modifier =
    this.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp).semantics { liveRegion = LiveRegionMode.Polite }

/**
 * Vymazání historie s hláškou „Historie je vymazaná“ a akcí „Vrátit“ (HLE-1). [clear] vymaže
 * a vrátí seznam před vymazáním, [restore] ho po klepnutí na „Vrátit“ vrátí.
 */
@Composable
internal fun rememberClearWithUndo(
    snackbar: SnackbarHostState,
    clear: () -> List<String>,
    restore: (List<String>) -> Unit,
): () -> Unit {
    val scope = rememberCoroutineScope()
    val message = stringResource(R.string.search_history_cleared)
    val undo = stringResource(R.string.search_action_undo)
    val currentClear by rememberUpdatedState(clear)
    val currentRestore by rememberUpdatedState(restore)
    return remember(snackbar, scope, message, undo) {
        {
            val previous = currentClear()
            if (previous.isNotEmpty()) {
                scope.launch {
                    snackbar.currentSnackbarData?.dismiss()
                    val result = snackbar.showSnackbar(message, actionLabel = undo, duration = SnackbarDuration.Long)
                    if (result == SnackbarResult.ActionPerformed) currentRestore(previous)
                }
            }
        }
    }
}
