@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.theme

import android.os.Build
import android.view.View
import android.view.ViewParent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider

/*
 * Dialogy a spodní listy aplikace na jednom místě. Plocha má barvu panelu tématu ([SamarPalette.surface])
 * a linku [SamarPalette.border] jako dlaždice plochy Domů, takže je vidět i tam, kde má panel
 * stejnou barvu jako pozadí (AMOLED: černá na černé).
 */

/** Linka okraje dialogů a listů (stejná jako u dlaždic). */
@Composable
fun dialogBorder(): BorderStroke = BorderStroke(1.dp, LocalSamarPalette.current.border)

/**
 * Potvrzovací a výběrový dialog Samaru: [AlertDialog] s plochou a okrajem podle palety tématu.
 * Parametry jako u [AlertDialog]; barvy a tvar určuje téma, ne volající.
 */
@Composable
fun SamarAlertDialog(
    onDismissRequest: () -> Unit,
    confirmButton: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    dismissButton: @Composable (() -> Unit)? = null,
    icon: @Composable (() -> Unit)? = null,
    title: @Composable (() -> Unit)? = null,
    text: @Composable (() -> Unit)? = null,
    properties: DialogProperties = DialogProperties(),
) {
    val palette = LocalSamarPalette.current
    val shape = MaterialTheme.shapes.extraLarge
    val border = dialogBorder()
    AlertDialog(
        onDismissRequest = onDismissRequest,
        confirmButton = confirmButton,
        modifier = modifier.border(border, shape),
        dismissButton = dismissButton,
        icon = icon,
        title = title,
        text = text,
        shape = shape,
        containerColor = palette.surface,
        iconContentColor = palette.accent,
        titleContentColor = palette.heading,
        textContentColor = palette.fg,
        tonalElevation = 0.dp,
        properties = properties,
    )
}

/**
 * Spodní list Samaru: [ModalBottomSheet] s plochou a okrajem podle palety tématu. List kreslí pod
 * systémovou navigační lištou barvu své plochy; ikony lišt se řídí tématem a systém nepřidává
 * vlastní (světlý) podklad pod tlačítka navigace, takže list v žádném tématu nekončí bílým pruhem.
 *
 * Rámeček obepíná celý list (úchyt, obsah i místo pod navigační lištou). Odsazení o systémové
 * lišty a klávesnici je uvnitř rámečku, pod obsahem: nic se nekreslí mimo rámeček ani pod
 * navigační lištu. List se otevírá rovnou celý (bez napůl vysunutého stavu), výška je nejvýš
 * k dolnímu okraji stavového řádku. Volající proto odsazení o lišty nepřidává.
 */
@Composable
fun SamarBottomSheet(
    onDismissRequest: () -> Unit,
    modifier: Modifier = Modifier,
    sheetState: SheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalSamarPalette.current
    val shape = MaterialTheme.shapes.extraLarge
    val light = !palette.isDark
    ModalBottomSheet(
        onDismissRequest = onDismissRequest,
        modifier = modifier,
        sheetState = sheetState,
        shape = shape,
        containerColor = palette.surface,
        contentColor = palette.fg,
        tonalElevation = 0.dp,
        scrimColor = Color.Black.copy(alpha = SCRIM_ALPHA),
        dragHandle = null,
        // Lišty a klávesnici řeší obsah uvnitř rámečku (sheetFrame), ne list kolem něj.
        contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
        properties =
            ModalBottomSheetProperties(
                isAppearanceLightStatusBars = light,
                isAppearanceLightNavigationBars = light,
            ),
    ) {
        SheetWindowBars(LocalView.current)
        Column(Modifier.sheetFrame(shape)) {
            BottomSheetDefaults.DragHandle(modifier = Modifier.align(Alignment.CenterHorizontally))
            // Obsah dostane jen výšku, která zbude nad odsazením (seznam s váhou se posouvá uvnitř).
            Column(Modifier.weight(1f, fill = false).fillMaxWidth(), content = content)
            Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.safeDrawing))
        }
    }
}

/**
 * Rámeček listu: okraj podle tématu kolem celého obsahu a největší výška po spodní okraj
 * stavového řádku (list nikdy nezajede pod něj).
 */
@Composable
private fun Modifier.sheetFrame(shape: Shape): Modifier {
    val density = LocalDensity.current
    val window = LocalWindowInfo.current.containerSize.height
    val top = WindowInsets.safeDrawing.getTop(density)
    val maxHeight = with(density) { (window - top).coerceAtLeast(0).toDp() }
    return this
        .fillMaxWidth()
        .heightIn(max = maxHeight)
        .border(dialogBorder(), shape)
}

/**
 * Rozbalovací nabídka Samaru (⋮, výběr hodnoty): [DropdownMenu] s plochou a okrajem podle palety
 * tématu jako dialogy a listy, takže v AMOLED není černá na černé.
 */
@Composable
fun SamarDropdownMenu(
    expanded: Boolean,
    onDismissRequest: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    DropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismissRequest,
        modifier = modifier,
        shape = MaterialTheme.shapes.small,
        containerColor = LocalSamarPalette.current.surface,
        tonalElevation = 0.dp,
        border = dialogBorder(),
        content = content,
    )
}

/** Průhlednost ztmavení pod listem. */
private const val SCRIM_ALPHA = 0.5f

/**
 * Okno listu je samostatné (dialog). Hlavní okno má po `enableEdgeToEdge` vynucený kontrast
 * navigační lišty vypnutý, okno listu ne: systém by pod tlačítka navigace (3 tlačítka) dal
 * průsvitný podklad podle barvy ikon, ve světlých ikonách bílý. Vypne se stejně jako v hlavním
 * okně; pod lištou je pak vidět plocha listu.
 */
@Composable
private fun SheetWindowBars(view: View) {
    SideEffect {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            var parent: ViewParent? = view.parent
            while (parent != null && parent !is DialogWindowProvider) parent = parent.parent
            (parent as? DialogWindowProvider)?.window?.isNavigationBarContrastEnforced = false
        }
    }
}
