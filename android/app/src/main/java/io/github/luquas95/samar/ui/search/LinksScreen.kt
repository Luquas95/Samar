package io.github.luquas95.samar.ui.search

import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.Backlink
import io.github.luquas95.samar.core.Mention
import io.github.luquas95.samar.ui.theme.LocalSamarPalette

/** Karty obrazovky Odkazy (na úzkém displeji). */
private enum class LinksTab { BACKLINKS, MENTIONS, OUTGOING, PROPERTIES }

/**
 * Odkazy poznámky: zpětné odkazy, odchozí odkazy a vlastnosti. Na telefonu jako karty, na
 * širokém displeji vedle sebe.
 */
@Composable
internal fun LinksScreen(
    links: LinksViewModel,
    properties: PropertiesViewModel,
    onOpen: (OpenRequest) -> Unit,
    onPropertiesChanged: (String) -> Unit,
    onBack: () -> Unit,
) {
    val state by links.state.collectAsStateWithLifecycle()
    val propertiesState by properties.state.collectAsStateWithLifecycle()
    var tab by rememberSaveable { mutableIntStateOf(LinksTab.BACKLINKS.ordinal) }
    var pendingCreate by rememberSaveable { mutableStateOf<String?>(null) }

    LaunchedEffect(state.open) {
        val request = state.open ?: return@LaunchedEffect
        links.onOpened()
        onOpen(request)
    }
    LaunchedEffect(propertiesState.revision) {
        if (propertiesState.revision > 0) onPropertiesChanged(propertiesState.path)
    }

    SearchScaffold(
        title = stringResource(R.string.search_links_title, titleOf(state.path)),
        onBack = onBack,
        actions = {
            IconButton(
                onClick = {
                    links.refresh()
                    properties.refresh()
                },
            ) {
                Icon(Icons.Filled.Refresh, contentDescription = stringResource(R.string.search_action_refresh))
            }
        },
    ) { padding ->
        WidthAware(modifier = Modifier.screenContent(padding)) { maxWidth ->
            val backlinksPane: @Composable (Modifier) -> Unit = { modifier ->
                BacklinksPane(state, onOpen = onOpen, onRetry = links::refresh, modifier = modifier)
            }
            val mentionsPane: @Composable (Modifier) -> Unit = { modifier ->
                MentionsPane(state, onOpen = onOpen, onRetry = links::refresh, modifier = modifier)
            }
            val outgoingPane: @Composable (Modifier) -> Unit = { modifier ->
                OutgoingPane(
                    state = state,
                    onOpen = onOpen,
                    onCreate = { pendingCreate = it },
                    onRetry = links::refresh,
                    modifier = modifier,
                )
            }
            val propertiesPane: @Composable (Modifier) -> Unit = { modifier ->
                PropertiesPane(
                    state = propertiesState,
                    onSet = properties::set,
                    onRemove = properties::remove,
                    onRetry = properties::refresh,
                    onDismissError = properties::dismissSaveError,
                    modifier = modifier,
                )
            }
            if (maxWidth >= ThreePaneWidth) {
                val border = LocalSamarPalette.current.border
                Row(modifier = Modifier.fillMaxSize()) {
                    Column(modifier = Modifier.weight(1f).fillMaxHeight()) {
                        PaneColumn(stringResource(R.string.search_links_backlinks), Modifier.weight(1f)) { backlinksPane(it) }
                        PaneColumn(stringResource(R.string.search_links_mentions), Modifier.weight(1f)) { mentionsPane(it) }
                    }
                    VerticalDivider(color = border)
                    PaneColumn(stringResource(R.string.search_links_outgoing), Modifier.weight(1f)) { outgoingPane(it) }
                    VerticalDivider(color = border)
                    PaneColumn(stringResource(R.string.search_links_properties), Modifier.weight(1f)) { propertiesPane(it) }
                }
            } else {
                Column(modifier = Modifier.fillMaxSize()) {
                    PrimaryTabRow(selectedTabIndex = tab) {
                        LinksTab.entries.forEach { entry ->
                            val (title, count) =
                                when (entry) {
                                    LinksTab.BACKLINKS -> R.string.search_links_backlinks to state.backlinkCount
                                    LinksTab.MENTIONS -> R.string.search_links_mentions to state.mentionCount
                                    LinksTab.OUTGOING -> R.string.search_links_outgoing to state.outgoingCount
                                    LinksTab.PROPERTIES -> R.string.search_links_properties to null
                                }
                            val name = stringResource(title)
                            val label = tabLabel(title, count)
                            // Čtyři záložky se na šířku telefonu nevejdou s počtem v řádku:
                            // počet je pod názvem, aby se název nezkracoval.
                            Tab(
                                selected = tab == entry.ordinal,
                                onClick = { tab = entry.ordinal },
                                modifier = Modifier.semantics { contentDescription = label },
                            ) {
                                Column(
                                    modifier = Modifier.padding(horizontal = 4.dp, vertical = 8.dp),
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                ) {
                                    Text(name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text(count?.toString() ?: "", style = MaterialTheme.typography.labelSmall, maxLines = 1)
                                }
                            }
                        }
                    }
                    val content = Modifier.fillMaxSize()
                    when (LinksTab.entries[tab]) {
                        LinksTab.BACKLINKS -> backlinksPane(content)
                        LinksTab.MENTIONS -> mentionsPane(content)
                        LinksTab.OUTGOING -> outgoingPane(content)
                        LinksTab.PROPERTIES -> propertiesPane(content)
                    }
                }
            }
        }
    }

    val createTarget = pendingCreate
    if (createTarget != null) {
        val notePath = newNotePathFor(createTarget)
        AlertDialog(
            onDismissRequest = { pendingCreate = null },
            title = { Text(stringResource(R.string.search_links_create_title)) },
            text = { Text(stringResource(R.string.search_links_create_text, notePath ?: createTarget)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        pendingCreate = null
                        links.createMissing(createTarget)
                    },
                ) { Text(stringResource(R.string.search_action_create)) }
            },
            dismissButton = {
                TextButton(onClick = { pendingCreate = null }) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }
    val createError = state.createError
    if (createError != null) {
        val (message, hint) = errorMessage(createError)
        AlertDialog(
            onDismissRequest = links::dismissCreateError,
            title = { Text(stringResource(R.string.error_title)) },
            text = { Text(if (hint != null) "$message\n\n$hint" else message) },
            confirmButton = { TextButton(onClick = links::dismissCreateError) { Text(stringResource(R.string.action_ok)) } },
        )
    }
}

@Composable
private fun tabLabel(@StringRes title: Int, count: Int?): String {
    val base = stringResource(title)
    return if (count == null) base else stringResource(R.string.search_links_tab_count, base, count)
}

/** Sloupec širokého rozložení s nadpisem. */
@Composable
private fun PaneColumn(title: String, modifier: Modifier, content: @Composable (Modifier) -> Unit) {
    Column(modifier = modifier.fillMaxHeight()) {
        SectionHeader(title)
        content(Modifier.fillMaxWidth().weight(1f))
    }
}

@Composable
private fun BacklinksPane(
    state: LinksState,
    onOpen: (OpenRequest) -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier,
) {
    when (val load = state.backlinks) {
        Load.Loading -> LoadingState(modifier)
        is Load.Failed -> ErrorState(load.error, onRetry, modifier)
        is Load.Ready ->
            if (load.value.isEmpty()) {
                MessageState(
                    text = stringResource(R.string.search_links_no_backlinks),
                    detail = stringResource(R.string.search_links_no_backlinks_detail),
                    modifier = modifier,
                )
            } else {
                val listState = rememberLazyListState()
                LazyColumn(state = listState, modifier = modifier) {
                    load.value.forEach { group -> backlinkGroup(group, onOpen) }
                }
            }
    }
}

private fun LazyListScope.backlinkGroup(group: BacklinkGroup, onOpen: (OpenRequest) -> Unit) {
    item(key = "note:${group.path}") {
        NoteRow(path = group.path, onClick = { onOpen(OpenRequest(group.path)) })
    }
    itemsIndexed(group.links, key = { index, _ -> "link:${group.path}:$index" }) { _, link ->
        BacklinkRow(link, onClick = { onOpen(OpenRequest(link.path, link.line)) })
    }
    item(key = "divider:${group.path}") { RowDivider() }
}

@Composable
private fun BacklinkRow(link: Backlink, onClick: () -> Unit) {
    val label = stringResource(R.string.search_action_open_line, link.line + 1)
    val target =
        listOfNotNull(link.heading?.let { "#$it" }, link.block?.let { "#^$it" }).joinToString(" ")
    ListItem(
        overlineContent = {
            Text(
                text =
                    if (target.isEmpty()) {
                        stringResource(R.string.search_line, link.line + 1)
                    } else {
                        stringResource(R.string.search_line_with_target, link.line + 1, target)
                    },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        },
        headlineContent = {
            Text(
                text = link.snippet.trim(),
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        },
        modifier = Modifier.clickable(onClickLabel = label, role = Role.Button, onClick = onClick),
    )
}

/** Nepropojené zmínky: poznámky, které název této poznámky píšou bez odkazu. */
@Composable
private fun MentionsPane(
    state: LinksState,
    onOpen: (OpenRequest) -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier,
) {
    when (val load = state.mentions) {
        Load.Loading -> LoadingState(modifier)
        is Load.Failed -> ErrorState(load.error, onRetry, modifier)
        is Load.Ready ->
            if (load.value.isEmpty()) {
                MessageState(
                    text = stringResource(R.string.search_links_no_mentions),
                    detail = stringResource(R.string.search_links_no_mentions_detail),
                    modifier = modifier,
                )
            } else {
                LazyColumn(state = rememberLazyListState(), modifier = modifier) {
                    load.value.forEach { group ->
                        item(key = "mnote:${group.path}") {
                            NoteRow(path = group.path, onClick = { onOpen(OpenRequest(group.path)) })
                        }
                        itemsIndexed(group.mentions, key = { index, _ -> "mention:${group.path}:$index" }) { _, mention ->
                            MentionRow(mention, onClick = { onOpen(OpenRequest(mention.path, mention.line)) })
                        }
                        item(key = "mdivider:${group.path}") { RowDivider() }
                    }
                }
            }
    }
}

@Composable
private fun MentionRow(mention: Mention, onClick: () -> Unit) {
    val label = stringResource(R.string.search_action_open_line, mention.line + 1)
    ListItem(
        overlineContent = {
            Text(text = stringResource(R.string.search_line, mention.line + 1), maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
        headlineContent = {
            Text(
                text = mention.snippet.trim(),
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        },
        modifier = Modifier.clickable(onClickLabel = label, role = Role.Button, onClick = onClick),
    )
}

@Composable
private fun OutgoingPane(
    state: LinksState,
    onOpen: (OpenRequest) -> Unit,
    onCreate: (String) -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier,
) {
    when (val load = state.outgoing) {
        Load.Loading -> LoadingState(modifier)
        is Load.Failed -> ErrorState(load.error, onRetry, modifier)
        is Load.Ready -> {
            val sections = load.value
            if (sections.isEmpty) {
                MessageState(
                    text = stringResource(R.string.search_links_no_outgoing),
                    detail = stringResource(R.string.search_links_no_outgoing_detail),
                    modifier = modifier,
                )
            } else {
                OutgoingList(sections, onOpen, onCreate, modifier)
            }
        }
    }
}

@Composable
private fun OutgoingList(
    sections: OutgoingSections,
    onOpen: (OpenRequest) -> Unit,
    onCreate: (String) -> Unit,
    modifier: Modifier,
) {
    val uriHandler = LocalUriHandler.current
    val listState = rememberLazyListState()
    val notesTitle = stringResource(R.string.search_links_section_notes)
    val missingTitle = stringResource(R.string.search_links_section_missing)
    val attachmentsTitle = stringResource(R.string.search_links_section_attachments)
    val externalTitle = stringResource(R.string.search_links_section_external)
    LazyColumn(state = listState, modifier = modifier) {
        outgoingSection("notes", notesTitle, sections.notes) { item ->
            item.link.resolved?.let { onOpen(OpenRequest(it)) }
        }
        outgoingSection("missing", missingTitle, sections.missing) { item ->
            if (item.type == OutgoingType.MISSING_NOTE) onCreate(item.link.target)
        }
        outgoingSection("attachments", attachmentsTitle, sections.attachments, onClick = null)
        outgoingSection("external", externalTitle, sections.external) { item ->
            // Žádný prohlížeč nebo neplatná adresa (AndroidUriHandler hlásí obojí jako
            // IllegalArgumentException): odkaz se jen neotevře.
            try {
                uriHandler.openUri(item.link.target)
            } catch (ignored: IllegalArgumentException) {
                // Nic k otevření.
            }
        }
    }
}

private fun LazyListScope.outgoingSection(
    id: String,
    title: String,
    entries: List<OutgoingItem>,
    onClick: ((OutgoingItem) -> Unit)?,
) {
    if (entries.isEmpty()) return
    item(key = "section:$id") { SectionHeader("$title (${entries.size})") }
    entries.forEachIndexed { index, entry ->
        item(key = "out:$id:$index") {
            OutgoingRow(entry, onClick?.let { handler -> { handler(entry) } })
            RowDivider()
        }
    }
}

@Composable
private fun OutgoingRow(item: OutgoingItem, onClick: (() -> Unit)?) {
    val link = item.link
    val palette = LocalSamarPalette.current
    val anchor = listOfNotNull(link.heading?.let { "#$it" }, link.block?.let { "#^$it" }).joinToString(" ")
    val name =
        when (item.type) {
            OutgoingType.NOTE -> titleOf(link.resolved ?: link.target)
            OutgoingType.EXTERNAL -> link.alias ?: link.target
            else -> link.target.substringAfterLast('/')
        }
    val headline = if (link.alias != null && item.type != OutgoingType.EXTERNAL) "${link.alias} → $name" else name
    val detail =
        when (item.type) {
            OutgoingType.NOTE, OutgoingType.ATTACHMENT -> listOf(link.resolved ?: link.target, anchor)
            OutgoingType.EXTERNAL -> listOf(if (link.alias != null) link.target else "")
            OutgoingType.MISSING_NOTE -> listOf(stringResource(R.string.search_links_missing_note), anchor)
            OutgoingType.MISSING_ATTACHMENT -> listOf(stringResource(R.string.search_links_missing_attachment))
        }.filter { it.isNotEmpty() }.joinToString("  ")
    val embed = link.kind == "embed"
    val clickLabel =
        when (item.type) {
            OutgoingType.NOTE -> stringResource(R.string.search_action_open_note)
            OutgoingType.MISSING_NOTE -> stringResource(R.string.search_action_create)
            OutgoingType.EXTERNAL -> stringResource(R.string.search_action_open_web)
            else -> null
        }
    val missing = item.type == OutgoingType.MISSING_NOTE || item.type == OutgoingType.MISSING_ATTACHMENT
    ListItem(
        overlineContent =
            if (embed) {
                { Text(stringResource(R.string.search_links_embed)) }
            } else {
                null
            },
        headlineContent = {
            Text(
                text = headline,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                color = if (missing) palette.warning else MaterialTheme.colorScheme.onSurface,
            )
        },
        supportingContent =
            if (detail.isNotEmpty()) {
                { Text(detail, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall) }
            } else {
                null
            },
        modifier =
            if (onClick != null && clickLabel != null) {
                Modifier.clickable(onClickLabel = clickLabel, role = Role.Button, onClick = onClick)
            } else {
                Modifier
            },
    )
}
