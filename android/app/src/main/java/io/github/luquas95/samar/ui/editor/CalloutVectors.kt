package io.github.luquas95.samar.ui.editor

import androidx.compose.ui.graphics.vector.ImageVector
import io.github.luquas95.samar.ui.theme.Lucide

/** Obrázek ikony calloutu ([calloutIcon]): stejné ikony Lucide jako v Obsidianu. */
internal fun calloutIconVector(icon: CalloutIcon): ImageVector =
    when (icon) {
        CalloutIcon.NOTE -> Lucide.Pencil
        CalloutIcon.INFO -> Lucide.Info
        CalloutIcon.TIP -> Lucide.Flame
        CalloutIcon.SUCCESS -> Lucide.Check
        CalloutIcon.QUESTION -> Lucide.CircleHelp
        CalloutIcon.WARNING -> Lucide.TriangleAlert
        CalloutIcon.FAILURE -> Lucide.X
        CalloutIcon.DANGER -> Lucide.Zap
        CalloutIcon.BUG -> Lucide.Bug
        CalloutIcon.EXAMPLE -> Lucide.List
        CalloutIcon.QUOTE -> Lucide.Quote
        CalloutIcon.TODO -> Lucide.CircleCheck
        CalloutIcon.ABSTRACT -> Lucide.ClipboardList
    }
