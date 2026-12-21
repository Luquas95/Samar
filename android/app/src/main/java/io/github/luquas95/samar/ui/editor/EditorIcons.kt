package io.github.luquas95.samar.ui.editor

import androidx.compose.ui.graphics.vector.ImageVector
import io.github.luquas95.samar.ui.theme.Lucide

/** Ikony editoru (režim čtení, osnova, lišta formátování): sada Lucide ([Lucide]). */
internal object EditorIcons {
    val Visibility: ImageVector get() = Lucide.Eye
    val Toc: ImageVector get() = Lucide.ListTree
    val Undo: ImageVector get() = Lucide.Undo
    val Redo: ImageVector get() = Lucide.Redo
    val Bold: ImageVector get() = Lucide.Bold
    val Italic: ImageVector get() = Lucide.Italic
    val Bullet: ImageVector get() = Lucide.List
    val Numbered: ImageVector get() = Lucide.ListOrdered
    val Task: ImageVector get() = Lucide.SquareCheck
    val Link: ImageVector get() = Lucide.Link
    val Code: ImageVector get() = Lucide.Code
    val Strike: ImageVector get() = Lucide.Strikethrough
    val Indent: ImageVector get() = Lucide.IndentIncrease
    val Outdent: ImageVector get() = Lucide.IndentDecrease
    val Title: ImageVector get() = Lucide.Heading
    val Functions: ImageVector get() = Lucide.Sigma
    val Table: ImageVector get() = Lucide.Table
}
