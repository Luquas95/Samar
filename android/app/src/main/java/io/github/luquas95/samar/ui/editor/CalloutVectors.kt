package io.github.luquas95.samar.ui.editor

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Done
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Warning
import androidx.compose.ui.graphics.vector.ImageVector

/** Obrázek ikony calloutu ([calloutIcon]); sada Material nemá všechny ikony Obsidianu. */
@Suppress("DEPRECATION")
internal fun calloutIconVector(icon: CalloutIcon): ImageVector =
    when (icon) {
        CalloutIcon.NOTE -> Icons.Filled.Edit
        CalloutIcon.INFO -> Icons.Filled.Info
        CalloutIcon.TIP -> Icons.Filled.Star
        CalloutIcon.SUCCESS -> Icons.Filled.Done
        CalloutIcon.QUESTION -> Icons.Filled.Search
        CalloutIcon.WARNING -> Icons.Filled.Warning
        CalloutIcon.FAILURE -> Icons.Filled.Close
        CalloutIcon.DANGER -> Icons.Filled.Warning
        CalloutIcon.BUG -> Icons.Filled.Build
        CalloutIcon.EXAMPLE -> Icons.Filled.List
        CalloutIcon.QUOTE -> Icons.Filled.MoreVert
        CalloutIcon.TODO -> Icons.Filled.CheckCircle
        CalloutIcon.ABSTRACT -> Icons.Filled.List
    }
