package io.github.luquas95.samar.resources

import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.VectorPath
import io.github.luquas95.samar.ui.editor.EditorIcons
import io.github.luquas95.samar.ui.maintenance.MaintenanceIcons
import io.github.luquas95.samar.ui.vault.VaultIcons
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Vlastní ikony se skládají z cest SVG až při prvním použití (`by lazy`); chybná cesta by
 * aplikaci shodila až na obrazovce, která ikonu kreslí. Test sestaví všechny ikony bez zařízení.
 */
class IconsTest {
    @Test
    fun everyCustomIconBuilds() {
        var count = 0
        listOf(EditorIcons, VaultIcons, MaintenanceIcons).forEach { holder ->
            holder.javaClass.methods
                .filter { it.parameterCount == 0 && it.returnType == ImageVector::class.java && it.name.startsWith("get") }
                .forEach { getter ->
                    val icon = getter.invoke(holder) as ImageVector
                    val path = icon.root.iterator().asSequence().filterIsInstance<VectorPath>().firstOrNull()
                    assertTrue("${holder.javaClass.simpleName}.${getter.name}", path != null && path.pathData.isNotEmpty())
                    assertEquals(24f, icon.viewportWidth)
                    count++
                }
        }
        assertTrue("ikon: $count", count >= 20)
    }
}
