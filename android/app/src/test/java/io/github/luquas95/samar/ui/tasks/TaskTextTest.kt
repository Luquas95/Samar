package io.github.luquas95.samar.ui.tasks

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TaskTextTest {
    @Test
    fun wikilinkySeAliasemICilem() {
        assertEquals("Projít testovací vault", TaskText.readable("Projít [[README|testovací vault]]"))
        assertEquals("Přečíst README", TaskText.readable("Přečíst [[README]]"))
        assertEquals("Viz Cil › Druhý nadpis", TaskText.readable("Viz [[Cil#Druhý nadpis]]"))
        assertEquals("Blok Cil", TaskText.readable("Blok [[Cil#^blok1]]"))
        assertEquals("Obrázek ukazka.png", TaskText.readable("Obrázek ![[ukazka.png]]"))
        assertEquals("a a b", TaskText.readable("[[a]] [[x|a]] [[b]]"))
    }

    @Test
    fun markdownOdkazy() {
        assertEquals("Otevřít web", TaskText.readable("Otevřít [web](https://example.com)"))
        assertEquals("https://example.com", TaskText.readable("[](https://example.com)"))
    }

    @Test
    fun textBezOdkazuZustane() {
        assertEquals("Koupit mléko [2 ks]", TaskText.readable("Koupit mléko [2 ks]"))
        assertEquals("", TaskText.readable(""))
        assertEquals("Neuzavřený [[odkaz", TaskText.readable("Neuzavřený [[odkaz"))
    }

    @Test
    fun vlastniStavy() {
        assertFalse(TaskText.isCustomStatus(" "))
        assertFalse(TaskText.isCustomStatus("x"))
        assertFalse(TaskText.isCustomStatus("X"))
        assertTrue(TaskText.isCustomStatus("/"))
        assertTrue(TaskText.isCustomStatus("-"))
        assertTrue(TaskText.isCustomStatus("?"))
    }
}
