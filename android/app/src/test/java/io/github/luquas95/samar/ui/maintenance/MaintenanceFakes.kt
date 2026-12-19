package io.github.luquas95.samar.ui.maintenance

import io.github.luquas95.samar.core.DeletedItems
import io.github.luquas95.samar.core.DiffKind
import io.github.luquas95.samar.core.DiffLine
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.NoteVersion
import io.github.luquas95.samar.core.OrphanHistory
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.core.TrashItem

/** Falešný vault pro koš a historii; zaznamenává volání. */
class FakeMaintenanceBackend(override val root: String = "/vault") : MaintenanceBackend {
    val trash = mutableListOf<TrashItem>()
    val orphans = mutableListOf<OrphanHistory>()
    val versions = linkedMapOf<String, String>()
    var current: String? = null
    val calls = mutableListOf<String>()
    var failWith: ErrorCode? = null

    /** Obnova pod jiným názvem (obsazená cesta): původní cesta → výsledná. */
    val restoredAs = mutableMapOf<String, String>()

    private fun check() {
        failWith?.let { throw SamarException(it, "selhalo") }
    }

    override suspend fun deletedItems(): DeletedItems {
        calls += "deletedItems"
        check()
        return DeletedItems(trash.toList(), orphans.toList())
    }

    override suspend fun restoreTrashed(path: String): String {
        calls += "restore:$path"
        check()
        trash.removeAll { it.path == path }
        return restoredAs[path] ?: path
    }

    override suspend fun purgeTrashed(path: String?) {
        calls += "purge:${path ?: "*"}"
        check()
        if (path == null) {
            trash.clear()
            orphans.clear()
        } else {
            trash.removeAll { it.path == path }
        }
    }

    override suspend fun restoreOrphan(path: String): String {
        calls += "restoreOrphan:$path"
        check()
        orphans.removeAll { it.path == path }
        return restoredAs[path] ?: path
    }

    override suspend fun forgetHistory(path: String) {
        calls += "forget:$path"
        check()
        orphans.removeAll { it.path == path }
    }

    override suspend fun noteVersions(path: String): List<NoteVersion> {
        calls += "versions:$path"
        check()
        return versions.map { (time, text) -> NoteVersion(time, text.length.toLong()) }
    }

    override suspend fun readVersion(path: String, time: String): String {
        calls += "read:$time"
        check()
        return versions[time] ?: throw SamarException(ErrorCode.NOT_FOUND, "chybí")
    }

    override suspend fun readCurrent(path: String): String? = current

    /** Jednoduchý rozdíl po řádcích: shodné na stejné pozici, jinak odebrané a přidané. */
    override suspend fun diffLines(old: String, new: String): List<DiffLine> {
        calls += "diff"
        val a = old.lines()
        val b = new.lines()
        val out = mutableListOf<DiffLine>()
        for (i in 0 until maxOf(a.size, b.size)) {
            val x = a.getOrNull(i)
            val y = b.getOrNull(i)
            when {
                x == y && x != null -> out += DiffLine(DiffKind.SAME, x)
                else -> {
                    if (x != null) out += DiffLine(DiffKind.REMOVED, x)
                    if (y != null) out += DiffLine(DiffKind.ADDED, y)
                }
            }
        }
        return out
    }
}
