package io.github.luquas95.samar.ui.theme

import io.github.luquas95.samar.ui.vault.PanelSection
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Skin tématu UFO (issue #303): data skinu a pravidlo „ilustrace neubírají místo obsahu“. */
class SkinTest {
    @Test
    fun `skin ma jen UFO`() {
        val others = listOf(DefaultPalette, DarkPalette, OceanPalette, XPalette, AmoledPalette)
        others.forEach { assertNull(it.skin) }
        assertNotNull(UfoPalette.skin)
    }

    @Test
    fun `UFO ma ikonu pro kazdou sekci panelu, Nastaveni a ilustraci pro kazde misto`() {
        val skin = checkNotNull(UfoPalette.skin)
        PanelSection.entries.forEach { assertNotNull(it.name, skin.icons[it.skinIcon]) }
        assertNotNull(skin.icons[SkinIcon.SETTINGS])
        SkinSpot.entries.forEach { assertNotNull(it.name, skin.art[it]) }
        // Vznáší se jen talíř prázdného stavu Domů.
        assertEquals(listOf(SkinSpot.EMPTY_HOME), skin.art.filterValues { it.floats }.keys.toList())
        skin.art.values.forEach { assertTrue(it.aspect > 0f) }
    }

    @Test
    fun `obrazek dostane jen misto, ktere obsah nepotrebuje`() {
        // 800 px výšky, obsah 300, mezera 16: obrázek až do 220.
        assertEquals(ArtPlan(220, false), planArt(800, 300, 16, 220, 96, band = 0))
        // Málo místa: obrázek se zmenší…
        assertEquals(ArtPlan(150, false), planArt(466, 300, 16, 220, 96, band = 0))
        // …a pod nejmenší velikostí zmizí.
        assertEquals(ArtPlan(0, false), planArt(400, 300, 16, 220, 96, band = 0))
    }

    @Test
    fun `obsah vyssi nez plocha nema zadnou ilustraci`() {
        assertEquals(ArtPlan(0, false), planArt(200, 300, 16, 220, 96, band = 50))
    }

    @Test
    fun `pas dole jen kdyz se vejde vedle obsahu a obrazku`() {
        // Místo pro vše.
        assertEquals(ArtPlan(220, true), planArt(800, 300, 16, 220, 96, band = 150))
        // S pásem by se obrázek zmenšil, ale pořád vejde.
        assertEquals(ArtPlan(134, true), planArt(600, 300, 16, 220, 96, band = 150))
        // S pásem by obrázek zmizel: obrázek má přednost, pás se nezobrazí.
        assertEquals(ArtPlan(184, false), planArt(500, 300, 16, 220, 96, band = 150))
        // Bez obrázku jen pás.
        assertEquals(ArtPlan(0, true), planArt(450, 300, 16, 0, 96, band = 150))
        assertEquals(ArtPlan(0, false), planArt(449, 300, 16, 0, 96, band = 150))
    }

    @Test
    fun `misto pod seznamem jen kdyz je videt cely`() {
        // Prázdný seznam: volná je celá výška.
        assertEquals(500, freeBelow(total = 0, lastIndex = null, lastEnd = 0, viewportEnd = 500))
        // Poslední položka je vidět a končí na 320.
        assertEquals(180, freeBelow(total = 10, lastIndex = 9, lastEnd = 320, viewportEnd = 500))
        // Seznam pokračuje pod okrajem: žádné místo.
        assertEquals(0, freeBelow(total = 30, lastIndex = 12, lastEnd = 500, viewportEnd = 500))
        // Poslední položka přesahuje okraj.
        assertEquals(0, freeBelow(total = 10, lastIndex = 9, lastEnd = 520, viewportEnd = 500))
    }

    @Test
    fun `pas pod plochou Domu je vzdy cely a nikdy pres obsah`() {
        // Vejde se pod obsah: přikotvený dole v plné výšce.
        assertEquals(FootPlan(FootBand.ANCHORED, 200), planFootBand(viewport = 800, content = 600, band = 200))
        assertEquals(FootPlan(FootBand.ANCHORED, 200), planFootBand(viewport = 800, content = 300, band = 200))
        // Delší obsah: pás až za koncem, celý po dorolování.
        assertEquals(FootPlan(FootBand.END, 200), planFootBand(viewport = 800, content = 801, band = 200))
        // Téma bez pásu.
        assertEquals(FootPlan(FootBand.HIDDEN, 0), planFootBand(viewport = 800, content = 100, band = 0))
    }

    @Test
    fun `pas se zmensi az na sedesat procent, pak zmizi`() {
        // Pod obsahem zbývá 150 z 200 px: pás zmenšený na volnou výšku, ne useknutý.
        assertEquals(FootPlan(FootBand.ANCHORED, 150), planFootBand(viewport = 800, content = 650, band = 200))
        // Přesně 60 %.
        assertEquals(FootPlan(FootBand.ANCHORED, 120), planFootBand(viewport = 800, content = 680, band = 200))
        // Méně než 60 % plné výšky: nekreslí se.
        assertEquals(FootPlan(FootBand.HIDDEN, 0), planFootBand(viewport = 800, content = 700, band = 200))
        assertEquals(FootPlan(FootBand.HIDDEN, 0), planFootBand(viewport = 800, content = 800, band = 200))
    }
}
