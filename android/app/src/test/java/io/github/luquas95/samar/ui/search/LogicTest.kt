package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.Backlink
import io.github.luquas95.samar.core.OutgoingLink
import io.github.luquas95.samar.core.TagCount
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TagTreeTest {
    private val tags =
        listOf(
            TagCount("projekt", 3),
            TagCount("projekt/samar", 2),
            TagCount("osobní/zdraví", 1),
            TagCount("#Archiv", 4),
        )

    @Test
    fun treeNestsTagsAndKeepsCounts() {
        val tree = buildTagTree(tags)
        assertEquals(listOf("Archiv", "osobní", "projekt"), tree.map { it.label })
        val projekt = tree.first { it.name == "projekt" }
        assertEquals(3, projekt.count)
        assertEquals(listOf("projekt/samar"), projekt.children.map { it.name })
        // Rodič, který sám jako tag není, nemá počet.
        assertNull(tree.first { it.name == "osobní" }.count)
    }

    @Test
    fun rowsShowChildrenOnlyWhenExpanded() {
        val tree = buildTagTree(tags)
        val collapsed = visibleRows(tree, emptySet())
        assertEquals(listOf("Archiv", "osobní", "projekt"), collapsed.map { it.name })
        assertTrue(collapsed.first { it.name == "projekt" }.hasChildren)

        val expanded = visibleRows(tree, setOf("projekt"))
        assertEquals(listOf("Archiv", "osobní", "projekt", "projekt/samar"), expanded.map { it.name })
        assertEquals(1, expanded.last().depth)
        assertTrue(expanded.first { it.name == "projekt" }.expanded)
    }

    @Test
    fun filterIgnoresCaseAndDiacritics() {
        val rows = filterRows(tags, "ZDRAVI")
        assertEquals(listOf("osobní/zdraví"), rows.map { it.name })
        assertEquals(listOf("projekt", "projekt/samar"), filterRows(tags, "#proj").map { it.name })
    }

    @Test
    fun ancestorsOfNestedTag() {
        assertEquals(listOf("a", "a/b"), ancestorsOf("#a/b/c"))
        assertEquals(emptyList<String>(), ancestorsOf("a"))
    }

    @Test
    fun tagOfQueryNeedsHashAndOneWord() {
        assertEquals("projekt/samar", tagOfQuery("  #projekt/samar "))
        assertNull(tagOfQuery("projekt"))
        assertNull(tagOfQuery("#"))
        assertNull(tagOfQuery("#projekt samar"))
    }

    @Test
    fun findTagIgnoresCaseAndKnowsParents() {
        assertEquals("projekt/samar", findTag(tags, "#Projekt/SAMAR"))
        assertEquals("Archiv", findTag(tags, "archiv"))
        // Rodič vnořeného tagu, který sám jako tag není.
        assertEquals("osobní", findTag(tags, "osobní"))
        assertNull(findTag(tags, "neni"))
        assertNull(findTag(tags, "#"))
    }

    @Test
    fun findTagPrefersExactCase() {
        val mixed = listOf(TagCount("Projekt/samar", 1), TagCount("projekt", 3))
        assertEquals("projekt", findTag(mixed, "#projekt"))
        assertEquals("Projekt", findTag(mixed, "#Projekt"))
    }
}

class LinksLogicTest {
    private fun link(target: String, resolved: String? = null, attachment: Boolean = false, kind: String = "wiki") =
        OutgoingLink(kind = kind, target = target, resolved = resolved, attachment = attachment)

    @Test
    fun classifiesOutgoingLinks() {
        assertEquals(OutgoingType.NOTE, classify(link("Úvod", resolved = "Projekty/Úvod.md")))
        assertEquals(OutgoingType.ATTACHMENT, classify(link("obr.png", resolved = "obr.png", attachment = true)))
        assertEquals(OutgoingType.MISSING_NOTE, classify(link("Nová")))
        assertEquals(OutgoingType.MISSING_ATTACHMENT, classify(link("chybí.png")))
        assertEquals(OutgoingType.EXTERNAL, classify(link("https://example.com", kind = "markdown")))
        assertEquals(OutgoingType.EXTERNAL, classify(link("mailto:user@user.abc", kind = "markdown")))
    }

    @Test
    fun newNotePathAddsExtension() {
        assertEquals("Nová.md", newNotePathFor("Nová"))
        assertEquals("Složka/Nová.md", newNotePathFor("/Složka/Nová/"))
        assertEquals("Hotové.md", newNotePathFor("Hotové.md"))
        assertEquals("v1.2 plán.md", newNotePathFor("v1.2 plán"))
        assertEquals("Verze 2.0.md", newNotePathFor("Verze 2.0"))
        assertNull(newNotePathFor("obr.png"))
        assertNull(newNotePathFor("../mimo"))
        assertNull(newNotePathFor(" "))
    }

    @Test
    fun backlinksAreGroupedByNote() {
        val groups =
            groupBacklinks(
                listOf(
                    Backlink("b.md", "wiki", 7, "druhý"),
                    Backlink("a.md", "wiki", 3, "x"),
                    Backlink("b.md", "wiki", 2, "první"),
                ),
            )
        assertEquals(listOf("a.md", "b.md"), groups.map { it.path })
        assertEquals(listOf(2, 7), groups[1].links.map { it.line })
    }

    @Test
    fun outgoingSectionsDeduplicateTargets() {
        val sections =
            sectionsOf(
                listOf(
                    link("Úvod", resolved = "Úvod.md"),
                    link("Úvod", resolved = "Úvod.md"),
                    link("Nová"),
                    link("obr.png", resolved = "obr.png", attachment = true, kind = "embed"),
                    link("https://example.com", kind = "markdown"),
                ),
            )
        assertEquals(1, sections.notes.size)
        assertEquals(1, sections.missing.size)
        assertEquals(1, sections.attachments.size)
        assertEquals(1, sections.external.size)
        assertEquals(4, sections.count)
    }
}

class RecentListTest {
    @Test
    fun pushMovesItemToFrontAndCaps() {
        assertEquals(listOf("c", "a", "b"), RecentList.push(listOf("a", "b", "c"), "c", 5))
        assertEquals(listOf("d", "a"), RecentList.push(listOf("a", "b", "c"), "d", 2))
        assertEquals(listOf("a"), RecentList.push(listOf("a"), " ", 5))
    }

    @Test
    fun pushQueryTrimsAndIgnoresCase() {
        assertEquals(listOf("Projekt", "jiné"), RecentList.pushQuery(listOf("projekt", "jiné"), "  Projekt "))
        assertEquals(listOf("x"), RecentList.pushQuery(listOf("x"), "   "))
    }

    @Test
    fun restoreKeepsNewerOnTopWithoutDuplicates() {
        assertEquals(listOf("n", "a", "b"), RecentList.restore(listOf("n"), listOf("a", "b"), 5))
        assertEquals(listOf("b", "a"), RecentList.restore(listOf("b"), listOf("a", "b"), 5))
        assertEquals(listOf("n", "a"), RecentList.restore(listOf("n"), listOf("a", "b"), 2))
        assertEquals(listOf("a", "b"), RecentList.restore(emptyList(), listOf("a", "b"), 5))
    }
}
