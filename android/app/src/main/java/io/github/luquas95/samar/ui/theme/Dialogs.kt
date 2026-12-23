@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.luquas95.samar.ui.theme

import android.os.Build
import android.view.View
import android.view.ViewParent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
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
 */
@Composable
fun SamarBottomSheet(
    onDismissRequest: () -> Unit,
    modifier: Modifier = Modifier,
    sheetState: SheetState = rememberModalBottomSheetState(),
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalSamarPalette.current
    val shape = MaterialTheme.shapes.extraLarge
    val light = !palette.isDark
    ModalBottomSheet(
        onDismissRequest = onDismissRequest,
        modifier = modifier.border(dialogBorder(), shape),
        sheetState = sheetState,
        shape = shape,
        containerColor = palette.surface,
        contentColor = palette.fg,
        tonalElevation = 0.dp,
        scrimColor = Color.Black.copy(alpha = SCRIM_ALPHA),
        properties =
            ModalBottomSheetProperties(
                isAppearanceLightStatusBars = light,
                isAppearanceLightNavigationBars = light,
            ),
    ) {
        SheetWindowBars(LocalView.current)
        content()
    }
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
