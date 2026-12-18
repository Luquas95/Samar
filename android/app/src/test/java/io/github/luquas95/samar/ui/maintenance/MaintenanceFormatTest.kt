package io.github.luquas95.samar.ui.maintenance

import java.time.ZoneId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MaintenanceFormatTest {
    @Test
    fun utcNaMistniCas() {
        assertEquals("17. 12. 2026 9:30", MaintenanceFormat.utcToLocal("2026-12-17T08:30:00Z", ZoneId.of("Europe/Prague")))
        assertNull(MaintenanceFormat.utcToLocal(null))
        assertNull(MaintenanceFormat.utcToLocal("nesmysl"))
    }

    @Test
    fun mistniCasVerze() {
        assertEquals("16. 12. 2026 10:05:00", MaintenanceFormat.localTime("2026-12-16T10:05:00"))
        assertEquals("18. 12. 2026 21:42:51", MaintenanceFormat.localTime("2026-12-18T21:42:51"))
        assertEquals("x", MaintenanceFormat.localTime("x"))
    }

    @Test
    fun velikost() {
        assertEquals("812 B", MaintenanceFormat.size(812))
        assertEquals("3,4 kB", MaintenanceFormat.size(3482))
        assertEquals("1,5 MB", MaintenanceFormat.size(1572864))
    }

    @Test
    fun jmenoASlozka() {
        assertEquals("a", MaintenanceFormat.title("projekty/a.md"))
        assertEquals("projekty", MaintenanceFormat.folder("projekty/a.md"))
        assertEquals("", MaintenanceFormat.folder("a.md"))
    }
}
