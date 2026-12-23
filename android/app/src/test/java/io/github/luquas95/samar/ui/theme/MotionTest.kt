package io.github.luquas95.samar.ui.theme

import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.SnapSpec
import androidx.compose.animation.core.TweenSpec
import io.github.luquas95.samar.ui.shell.SidePanelState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Animace (issue #300): systémové „Odstranit animace“ (měřítko délky animací 0) je vypíná stejně
 * jako volba „Omezit animace“, včetně komponent Material (bubliny, nabídky).
 */
class MotionTest {
    @Test
    fun `systemove odstraneni animaci je jako volba v aplikaci`() {
        val system = Motion.of(userReduced = false, animatorScale = 0f)
        val option = Motion.of(userReduced = true, animatorScale = 1f)
        assertTrue(system.reduced)
        assertEquals(option, system)
        assertTrue(Motion.of(userReduced = true, animatorScale = 0f).reduced)
    }

    @Test
    fun `bez omezeni se animuje`() {
        assertFalse(Motion.of(userReduced = false, animatorScale = 1f).reduced)
        // Zpomalené nebo zrychlené animace (vývojářské volby) nejsou vypnuté.
        assertFalse(Motion.of(userReduced = false, animatorScale = 0.5f).reduced)
        assertFalse(Motion.of(userReduced = false, animatorScale = 10f).reduced)
        assertTrue(animationsOff(0f))
        assertFalse(animationsOff(1f))
    }

    @Test
    fun `omezeny pohyb ma vsechny prechody okamzite`() {
        val reduced = Motion.of(userReduced = false, animatorScale = 0f)
        assertTrue(reduced.spec<Float>() is SnapSpec)
        assertTrue(reduced.offset() is SnapSpec)
        assertEquals(EnterTransition.None, reduced.expand())
        assertEquals(ExitTransition.None, reduced.collapse())
        val scheme = reduced.materialScheme()
        assertTrue(scheme.fastEffectsSpec<Float>() is SnapSpec)
        assertTrue(scheme.fastSpatialSpec<Float>() is SnapSpec)
        assertTrue(scheme.defaultEffectsSpec<Float>() is SnapSpec)
        assertTrue(scheme.defaultSpatialSpec<Float>() is SnapSpec)
        assertTrue(scheme.slowEffectsSpec<Float>() is SnapSpec)
        assertTrue(scheme.slowSpatialSpec<Float>() is SnapSpec)
    }

    @Test
    fun `bez omezeni plynule prechody`() {
        val motion = Motion.of(userReduced = false, animatorScale = 1f)
        assertTrue(motion.spec<Float>() is TweenSpec)
        assertFalse(motion.materialScheme().fastEffectsSpec<Float>() is SnapSpec)
    }

    @Test
    fun `telefon zacina se zavrenym panelem, tablet s otevrenym`() {
        val phone = SidePanelState().apply { docked = false }
        assertFalse(phone.open)
        val tablet = SidePanelState().apply { docked = true }
        assertTrue(tablet.open)
    }
}
