package io.github.luquas95.samar.ui.vault

import androidx.compose.ui.graphics.vector.ImageVector
import io.github.luquas95.samar.core.EntryKind
import io.github.luquas95.samar.ui.theme.Lucide

/** Ikony stromu a vaultu: sada Lucide ([Lucide]); barvu dává `Icon(tint)` z tématu. */
internal object VaultIcons {
    val Folder: ImageVector get() = Lucide.Folder
    val FolderOpen: ImageVector get() = Lucide.FolderOpen
    val Note: ImageVector get() = Lucide.FileText
    val File: ImageVector get() = Lucide.File
    val Image: ImageVector get() = Lucide.Image
    val NoteAdd: ImageVector get() = Lucide.FilePlus
    val NewFolder: ImageVector get() = Lucide.FolderPlus
    val Sort: ImageVector get() = Lucide.ArrowUpDown
    val Move: ImageVector get() = Lucide.FolderInput
    val TextSearch: ImageVector get() = Lucide.FileSearch
    val Tag: ImageVector get() = Lucide.Tag
    val Storage: ImageVector get() = Lucide.HardDrive

    /** Rychlé otevření poznámky: odlišné od lupy hledání (STR-1). */
    val FileOpen: ImageVector get() = Lucide.FileSearch

    /** Paleta příkazů. */
    val Terminal: ImageVector get() = Lucide.Terminal

    private val IMAGE_EXTENSIONS = setOf("png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "heic", "avif")

    /** Ikona řádku stromu podle druhu (a u přílohy podle přípony). */
    fun of(kind: EntryKind, name: String, expanded: Boolean): ImageVector =
        when (kind) {
            EntryKind.FOLDER -> if (expanded) FolderOpen else Folder
            EntryKind.NOTE -> Note
            EntryKind.ATTACHMENT ->
                if (name.substringAfterLast('.', "").lowercase() in IMAGE_EXTENSIONS) Image else File
            EntryKind.DOCUMENT, EntryKind.UNKNOWN -> File
        }
}
