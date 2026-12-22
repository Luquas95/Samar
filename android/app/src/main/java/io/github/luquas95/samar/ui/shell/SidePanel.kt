@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.shell

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarColors
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.common.Hint
import io.github.luquas95.samar.ui.common.HintIconButton
import io.github.luquas95.samar.ui.theme.LocalMotion
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.Lucide
import io.github.luquas95.samar.ui.theme.MotionDurations
import io.github.luquas95.samar.ui.theme.SkinIcon
import io.github.luquas95.samar.ui.theme.skinIcon
import io.github.luquas95.samar.ui.theme.themeGlow
import io.github.luquas95.samar.ui.theme.tractorBeam
import io.github.luquas95.samar.ui.vault.PanelSection

/** Šířka panelu na tabletu (vedle obsahu) a největší šířka na telefonu (přes obsah). */
private val DockedWidth = 300.dp
private val ModalMaxWidth = 340.dp

/**
 * Stav levého panelu (issue #300). [docked] = panel vedle obsahu (tablet, šířka od 600 dp),
 * jinak se vysouvá přes obsah (telefon). Otevření se pamatuje zvlášť pro oba režimy: tablet
 * začíná s otevřeným panelem, telefon se zavřeným.
 */
@Stable
class SidePanelState(dockedOpen: Boolean = true, modalOpen: Boolean = false) {
    private var dockedOpen by mutableStateOf(dockedOpen)
    private var modalOpen by mutableStateOf(modalOpen)

    var docked by mutableStateOf(false)
        internal set

    var open: Boolean
        get() = if (docked) dockedOpen else modalOpen
        set(value) {
            if (docked) dockedOpen = value else modalOpen = value
        }

    fun toggle() {
        open = !open
    }

    /** Zavře panel přes obsah (telefon) po výběru cíle; panel vedle obsahu zůstává. */
    fun closeIfModal() {
        if (!docked) modalOpen = false
    }

    /** Ikona pro zobrazení panelu je v horní liště obsahu, když panel není vidět. */
    val toggleInContent: Boolean get() = !open || !docked

    companion object {
        val Saver: Saver<SidePanelState, Any> =
            listSaver<SidePanelState, Boolean>(save = { listOf(it.dockedOpen, it.modalOpen) }, restore = { SidePanelState(it[0], it[1]) })
    }
}

/** Panel aktuální obrazovky; `null` = obrazovka bez panelu (výběr vaultu). */
val LocalSidePanel = staticCompositionLocalOf<SidePanelState?> { null }

/** Stav panelu, který přežije otočení a obnovení procesu; [docked] podle šířky okna. */
@Composable
fun rememberSidePanelState(docked: Boolean): SidePanelState {
    val state = rememberSaveable(saver = SidePanelState.Saver) { SidePanelState() }
    state.docked = docked
    return state
}

/** Je okno široké (tablet, telefon na šířku): panel vedle obsahu. */
@Composable
fun isWideWindow(): Boolean {
    val density = LocalDensity.current
    return with(density) { LocalWindowInfo.current.containerSize.width.toDp() } >= 600.dp
}

/** Barvy horní lišty podle tématu (role „lišty“). */
@Composable
fun samarTopBarColors(): TopAppBarColors {
    val palette = LocalSamarPalette.current
    return TopAppBarDefaults.topAppBarColors(
        containerColor = palette.bars,
        scrolledContainerColor = palette.bars,
        titleContentColor = palette.heading,
        navigationIconContentColor = palette.fg,
        actionIconContentColor = palette.fg,
    )
}

/**
 * Ikona skrytí a zobrazení panelu. Je vždy vidět: při otevřeném panelu vlevo v řadě ikon, při
 * skrytém na stejném místě vlevo v horní liště obsahu ([TopBarNavigation]).
 */
@Composable
fun PanelToggleButton(state: SidePanelState) {
    val label = stringResource(if (state.open) R.string.panel_hide else R.string.panel_show)
    HintIconButton(
        icon = if (state.open) Lucide.PanelLeftClose else Lucide.PanelLeftOpen,
        label = label,
        shortcut = "Ctrl+B",
        onClick = state::toggle,
    )
}

/**
 * Levá část horní lišty obrazovky: ikona panelu (když panel není vidět) a tlačítko Zpět
 * ([onBack] `null` = bez něj).
 */
@Composable
fun TopBarNavigation(onBack: (() -> Unit)?) {
    val panel = LocalSidePanel.current
    Row(verticalAlignment = Alignment.CenterVertically) {
        if (panel != null && panel.toggleInContent) PanelToggleButton(panel)
        if (onBack != null) {
            HintIconButton(icon = Lucide.ArrowLeft, label = stringResource(R.string.action_back), onClick = onBack)
        }
    }
}

/**
 * Rozvržení s panelem: na tabletu panel vedle [content], na telefonu přes obsah se ztmavením
 * zbytku obrazovky (klepnutí panel zavře, Zpět také). [panel] = obsah panelu, [state] `null` =
 * bez panelu. [content] je vždy na stejném místě stromu složení (uložený stav obrazovek).
 */
@Composable
fun PanelLayout(
    state: SidePanelState?,
    panel: @Composable ColumnScope.() -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val docked = state?.docked == true
    val panelLabel = stringResource(R.string.panel_title)
    Box(modifier.fillMaxSize()) {
        Row(Modifier.fillMaxSize()) {
            if (docked) {
                AnimatedVisibility(
                    visible = state.open,
                    enter = expandHorizontally(motion.spec(MotionDurations.PANEL)) + fadeIn(motion.spec(MotionDurations.PANEL)),
                    exit = shrinkHorizontally(motion.spec(MotionDurations.PANEL)) + fadeOut(motion.spec(MotionDurations.PANEL)),
                ) {
                    Row {
                        Column(
                            Modifier
                                .width(DockedWidth)
                                .fillMaxHeight()
                                .background(palette.surface)
                                .semantics { paneTitle = panelLabel },
                            content = panel,
                        )
                        VerticalDivider(color = palette.border)
                    }
                }
            }
            Box(Modifier.weight(1f).fillMaxHeight(), content = content)
        }
        if (state != null && !docked) {
            val scrim by animateFloatAsState(if (state.open) 0.45f else 0f, motion.spec(MotionDurations.PANEL), label = "ztmavení")
            if (scrim > 0f) {
                val close = stringResource(R.string.panel_hide)
                Box(
                    Modifier
                        .fillMaxSize()
                        .graphicsLayer { alpha = scrim }
                        .background(Color.Black)
                        .clickable(interactionSource = null, indication = null, onClickLabel = close) { state.open = false }
                        .semantics { contentDescription = close },
                )
            }
            BackHandler(enabled = state.open) { state.open = false }
            AnimatedVisibility(
                visible = state.open,
                enter = slideInHorizontally(motion.offset()) { -it },
                exit = slideOutHorizontally(motion.offset()) { -it },
            ) {
                Row {
                    Column(
                        Modifier
                            .fillMaxHeight()
                            .widthIn(max = ModalMaxWidth)
                            .fillMaxWidth(0.86f)
                            .background(palette.surface)
                            .semantics { paneTitle = panelLabel },
                        content = panel,
                    )
                    VerticalDivider(color = palette.border)
                }
            }
        }
    }
}

/**
 * Řada ikon panelu: skrytí panelu (úplně vlevo) a sekce bez popisků, každá s bublinou.
 * Aktivní sekce má podklad výběru (plynulý přechod) a v UFO záři a tažný paprsek.
 */
@Composable
fun PanelIconRow(
    state: SidePanelState,
    sections: List<PanelSection>,
    active: PanelSection?,
    onSelect: (PanelSection) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 4.dp).selectableGroup(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PanelToggleButton(state)
        sections.forEach { section ->
            // Váha na vlastním Boxu: TooltipBox ji svému obsahu nepředá a první ikona by vzala celou šířku.
            Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                SectionIcon(section, selected = section == active, panelOpen = state.open, onClick = { onSelect(section) })
            }
        }
    }
    HorizontalDivider(color = LocalSamarPalette.current.border)
}

@Composable
private fun SectionIcon(
    section: PanelSection,
    selected: Boolean,
    panelOpen: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalSamarPalette.current
    val motion = LocalMotion.current
    val label = stringResource(section.label)
    val background by animateColorAsState(if (selected) palette.selection else Color.Transparent, motion.spec(MotionDurations.SHORT), label = "sekce")
    val tint by animateColorAsState(if (selected) palette.accent else palette.fg, motion.spec(MotionDurations.SHORT), label = "ikona")
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    // Paprsek: při otevření panelu pod aktivní sekcí, při stisku pod stisknutou.
    val beam: Any? = if (pressed) "stisk-$label" else if (selected && panelOpen) "aktivni-$label" else null
    Hint(label = label, modifier = modifier) {
        Box(
            contentAlignment = Alignment.Center,
            modifier =
                Modifier
                    .heightIn(min = 48.dp)
                    .fillMaxWidth()
                    .tractorBeam(beam),
        ) {
            Box(
                contentAlignment = Alignment.Center,
                modifier =
                    Modifier
                        .size(44.dp)
                        .themeGlow(enabled = selected, cornerRadius = 8.dp)
                        .clip(MaterialTheme.shapes.small)
                        .background(background)
                        .selectable(
                            selected = selected,
                            interactionSource = interaction,
                            indication = ripple(),
                            role = Role.Tab,
                            onClick = onClick,
                        ).semantics { contentDescription = label },
            ) {
                Icon(skinIcon(section.skinIcon, section.icon), contentDescription = null, tint = tint, modifier = Modifier.size(22.dp))
            }
        }
    }
}

/**
 * Patička panelu: Koš a „Otevřít složku vaultu“, pod nimi samostatně Nastavení (úplně dole).
 */
@Composable
fun PanelFooter(onTrash: () -> Unit, onOpenFolder: () -> Unit, onSettings: () -> Unit, settingsOpen: Boolean = false) {
    val palette = LocalSamarPalette.current
    HorizontalDivider(color = palette.border)
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        FooterLink(text = stringResource(R.string.panel_trash), color = palette.muted, onClick = onTrash)
        FooterLink(text = stringResource(R.string.panel_open_folder), color = palette.accent, onClick = onOpenFolder)
    }
    HorizontalDivider(color = palette.border)
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        // Otevřené Nastavení: ikona svítí zvýrazněním (jako aktivní sekce v řadě ikon).
        HintIconButton(
            icon = skinIcon(SkinIcon.SETTINGS, Lucide.Settings),
            label = stringResource(R.string.vault_nav_settings),
            onClick = onSettings,
            tint = if (settingsOpen) palette.accent else Color.Unspecified,
        )
        Spacer(Modifier.weight(1f))
    }
}

@Composable
private fun FooterLink(text: String, color: Color, onClick: () -> Unit, minHeight: Dp = 48.dp) {
    Box(
        contentAlignment = Alignment.CenterStart,
        modifier =
            Modifier
                .heightIn(min = minHeight)
                .clip(MaterialTheme.shapes.extraSmall)
                .clickable(role = Role.Button, onClick = onClick)
                .padding(horizontal = 12.dp),
    ) {
        Text(text, style = MaterialTheme.typography.labelLarge, color = color)
    }
}
