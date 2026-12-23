package io.github.luquas95.samar.ui.vault

import io.github.luquas95.samar.core.EntryKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VaultPathsTest {
    @Test
    fun parentNameAndJoin() {
        assertEquals("Projekty/2026", VaultPaths.parentOf("Projekty/2026/plán.md"))
        assertEquals("", VaultPaths.parentOf("denik.md"))
        assertEquals("plán.md", VaultPaths.nameOf("Projekty/2026/plán.md"))
        assertEquals("a.md", VaultPaths.join("", "a.md"))
        assertEquals("Projekty/a.md", VaultPaths.join("Projekty", "a.md"))
    }

    @Test
    fun sameOrInsideDoesNotMatchPrefixOfName() {
        assertTrue(VaultPaths.isSameOrInside("Projekty/a.md", "Projekty"))
        assertTrue(VaultPaths.isSameOrInside("Projekty", "Projekty"))
        assertTrue(VaultPaths.isSameOrInside("cokoli", ""))
        assertFalse(VaultPaths.isSameOrInside("Projekty2/a.md", "Projekty"))
    }

    @Test
    fun ancestorsOfNestedPath() {
        assertEquals(setOf("a", "a/b"), VaultPaths.ancestors("a/b/c.md"))
        assertEquals(emptySet<String>(), VaultPaths.ancestors("c.md"))
    }

    @Test
    fun displayNameStripsMdOnlyForNotes() {
        assertEquals("Úvod", VaultPaths.displayName("Úvod.md", EntryKind.NOTE))
        assertEquals("obr.png", VaultPaths.displayName("obr.png", EntryKind.ATTACHMENT))
        assertEquals("v1.md", VaultPaths.displayName("v1.md", EntryKind.FOLDER))
        assertEquals("Úvod.md", VaultPaths.noteFileName(" Úvod "))
        assertEquals("Úvod.MD", VaultPaths.noteFileName("Úvod.MD"))
    }

    @Test
    fun validateName() {
        assertNull(VaultPaths.validateName("Poznámka 1"))
        assertEquals(NameProblem.EMPTY, VaultPaths.validateName("   "))
        assertEquals(NameProblem.RESERVED, VaultPaths.validateName(".."))
        assertEquals(NameProblem.HIDDEN, VaultPaths.validateName(".skryte"))
        assertEquals(NameProblem.FORBIDDEN_CHAR, VaultPaths.validateName("a/b"))
        assertEquals(NameProblem.FORBIDDEN_CHAR, VaultPaths.validateName("co?"))
        assertEquals(NameProblem.TOO_LONG, VaultPaths.validateName("ž".repeat(200)))
    }

    @Test
    fun validateNoteNameRejectsBareExtension() {
        assertEquals(NameProblem.EMPTY, VaultPaths.validateNoteName(".md"))
        assertNull(VaultPaths.validateNoteName("Plán.md"))
        assertNull(VaultPaths.validateNoteName("Plán"))
    }

    @Test
    fun nextCandidateCounts() {
        assertEquals("a 2.md", VaultPaths.nextCandidate("a.md"))
        assertEquals("a 3.md", VaultPaths.nextCandidate("a 2.md"))
        assertEquals("v1.2 2", VaultPaths.nextCandidate("v1.2", hasExtension = false))
        assertEquals("Projekty 2", VaultPaths.nextCandidate("Projekty", hasExtension = false))
    }

    @Test
    fun expandedFollowsRenameAndTrash() {
        val expanded = setOf("A", "A/B", "AB", "C")
        assertEquals(setOf("X", "X/B", "AB", "C"), VaultPaths.renameExpanded(expanded, "A", "X"))
        assertEquals(setOf("AB", "C"), VaultPaths.removeExpanded(expanded, "A"))
    }

    @Test
    fun moveTargetsSkipParentAndOwnSubtree() {
        val folders = listOf("A", "A/B", "C")
        assertEquals(listOf("", "A/B", "C"), VaultPaths.moveTargets(folders, "A/x.md", entryIsFolder = false))
        assertEquals(listOf("", "C"), VaultPaths.moveTargets(folders, "A/B", entryIsFolder = true))
        assertEquals(listOf("C"), VaultPaths.moveTargets(folders, "A", entryIsFolder = true))
    }

    @Test
    fun relativeToVault() {
        val root = "/storage/emulated/0/projekty"
        assertEquals("a/b.md", VaultPaths.relativeToVault(root, "/storage/emulated/0/projekty/a/b.md"))
        assertEquals("b.md", VaultPaths.relativeToVault("$root/", "/storage/emulated/0/projekty/./x/../b.md"))
        assertNull(VaultPaths.relativeToVault(root, "/storage/emulated/0/projekty2/b.md"))
        assertNull(VaultPaths.relativeToVault(root, root))
    }

    @Test
    fun relativeToVaultIgnoringCaseOfRoot() {
        val root = "/storage/emulated/0/documents/Vault"
        val file = "/storage/emulated/0/Documents/Vault/Základy.md"
        assertNull(VaultPaths.relativeToVault(root, file))
        assertEquals("Základy.md", VaultPaths.relativeToVault(root, file, ignoreCase = true))
        assertNull(VaultPaths.relativeToVault(root, "/storage/emulated/0/Documents/Vault2/a.md", ignoreCase = true))
        assertTrue(VaultPaths.isCaseInsensitiveStorage(root))
        assertTrue(VaultPaths.isCaseInsensitiveStorage("/sdcard/Documents"))
        assertFalse(VaultPaths.isCaseInsensitiveStorage("/data/user/0/app/files"))
        assertFalse(VaultPaths.isCaseInsensitiveStorage("/storagex/a"))
    }

    @Test
    fun matchCaseUsesRealNamesFromListing() {
        val listing =
            mapOf(
                "/storage/emulated/0" to listOf("Documents", "Download"),
                "/storage/emulated/0/Documents" to listOf("Vault", "vault.md"),
            )
        val children = { dir: String -> listing[dir] }
        assertEquals(
            "/storage/emulated/0/Documents/Vault",
            VaultPaths.matchCase("/storage/emulated/0/documents/VAULT", "/storage/emulated/0", children),
        )
        // Přesná shoda má přednost, neznámá část zůstane, cesta mimo kořen se jen normalizuje.
        assertEquals(
            "/storage/emulated/0/Documents/vault.md/nové",
            VaultPaths.matchCase("/storage/emulated/0/documents/vault.md/nové", "/storage/emulated/0", children),
        )
        assertEquals("/data/x", VaultPaths.matchCase("/data//x", "/storage/emulated/0", children))
        assertEquals("/storage/emulated/0", VaultPaths.matchCase("/storage/emulated/0/", "/storage/emulated/0", children))
    }

    @Test
    fun realCasePathIgnoresCanonicalPathOutsideStorage() {
        val listing =
            mapOf(
                "/storage/emulated/0" to listOf("Documents", "Download"),
                "/storage/emulated/0/Documents" to listOf("projekty"),
            )
        val children = { dir: String -> listing[dir] }
        val storage = "/storage/emulated/0"
        // canonicalPath na úložišti FUSE může vrátit cestu jinde: velikost písmen se opraví i tak.
        assertEquals(
            "/storage/emulated/0/Documents/projekty",
            VaultPaths.realCasePath("/storage/emulated/0/documents/projekty", storage, "/mnt/user/0/emulated/0/documents/projekty", children),
        )
        // Odkaz /sdcard vede do kořene úložiště.
        assertEquals("/storage/emulated/0/Documents/projekty", VaultPaths.realCasePath("/sdcard/documents/projekty/", storage, null, children))
        // Mimo úložiště se vezme canonicalPath (jen normalizovaná, bez výpisu).
        assertEquals("/data/x", VaultPaths.realCasePath("/odkaz/x", storage, "/data//x", children))
    }

    @Test
    fun storagePathOfContentUris() {
        val storage = "/storage/emulated/0"
        assertEquals(
            "/storage/emulated/0/projekty/a.md",
            VaultPaths.storagePathOf(VaultPaths.EXTERNAL_STORAGE_AUTHORITY, "primary:projekty/a.md", null, storage),
        )
        assertEquals(
            "/storage/emulated/0/projekty/a.md",
            VaultPaths.storagePathOf("cz.example.files", null, "/root/storage/emulated/0/projekty/a.md", storage),
        )
        assertNull(VaultPaths.storagePathOf("cz.example.mail", null, "/attachment/42", storage))
    }

    @Test
    fun suggestNoteName() {
        assertEquals("Nákup", VaultPaths.suggestNoteName("Nákup", "cokoli"))
        assertEquals("Nadpis textu", VaultPaths.suggestNoteName(null, "\n# Nadpis textu\nDalší řádek"))
        assertEquals("a b c", VaultPaths.suggestNoteName(" ", "a/b:c"))
        assertEquals("", VaultPaths.suggestNoteName(null, "\n\n"))
        assertEquals(60, VaultPaths.suggestNoteName(null, "x".repeat(100)).length)
    }

    @Test
    fun appendBlockAddsParagraph() {
        assertEquals("text\n", VaultPaths.appendBlock("", "text"))
        assertEquals("# Den\n\ntext\n", VaultPaths.appendBlock("# Den\n", "text\n"))
        assertEquals("a  \n\nb\n", VaultPaths.appendBlock("a  \n\n\n", "b"))
    }

    @Test
    fun normalizeText() {
        assertEquals("a\nb\nc", VaultPaths.normalizeText("\uFEFFa\r\nb\rc"))
    }

    @Test
    fun storageDisplayPathDropsStorageRoot() {
        val storage = "/storage/emulated/0"
        assertEquals("Documents/SamarTest", VaultPaths.storageDisplayPath("/storage/emulated/0/Documents/SamarTest", storage))
        assertEquals("Documents/SamarTest", VaultPaths.storageDisplayPath("/storage/emulated/0/Documents/SamarTest/", "$storage/"))
        // Velikost písmen se nemění (jen zobrazení), předpona se pozná i jinak napsaná.
        assertEquals("documents/projekty", VaultPaths.storageDisplayPath("/Storage/Emulated/0/documents/projekty", storage))
        assertEquals("Documents/projekty", VaultPaths.storageDisplayPath("/sdcard/Documents/projekty", storage))
        // Mimo sdílené úložiště (karta, aplikace) zůstane celá cesta.
        assertEquals("/storage/1234-5678/Poznámky", VaultPaths.storageDisplayPath("/storage/1234-5678/Poznámky", storage))
        assertEquals("/storage/emulated/0", VaultPaths.storageDisplayPath("/storage/emulated/0", storage))
        // Složka jen začínající stejně jako kořen úložiště není uvnitř.
        assertEquals("/storage/emulated/01/x", VaultPaths.storageDisplayPath("/storage/emulated/01/x", storage))
    }
}
