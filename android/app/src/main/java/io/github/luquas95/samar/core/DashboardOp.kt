package io.github.luquas95.samar.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * Úprava plochy pro `dashboardEdit` (JSON s polem `op`, kontrakt 4). Operace nad existujícím
 * widgetem nesou jeho [DashboardWidget.index] a [DashboardWidget.kind] z posledního čtení; když
 * se soubor mezitím změnil a na místě je jiný widget, jádro úpravu odmítne ([ErrorCode.CHANGED]).
 * Pravidla (setřesení, srážky, meze mřížky, strop 200 widgetů) jsou v jádru.
 */
sealed interface DashboardOp {
    fun toJsonObject(): JsonObject

    fun toJson(): String = CoreJson.encodeToString(JsonObject.serializer(), toJsonObject())

    data class Add(val kind: String) : DashboardOp {
        override fun toJsonObject() = buildJsonObject {
            put("op", "add")
            put("kind", kind)
        }
    }

    data class Remove(val index: Int, val kind: String) : DashboardOp {
        override fun toJsonObject() = target("remove", index, kind) {}
    }

    /** Přesun nebo změna velikosti (sloupec, řádek, šířka, výška v buňkách; jádro ořízne). */
    data class Place(val index: Int, val kind: String, val x: Int, val y: Int, val w: Int, val h: Int) : DashboardOp {
        override fun toJsonObject() =
            target("place", index, kind) {
                put("x", x)
                put("y", y)
                put("w", w)
                put("h", h)
            }
    }

    /** Přesun v pořadí čtení na pozici [position] (od 0). */
    data class Reorder(val index: Int, val kind: String, val position: Int) : DashboardOp {
        override fun toJsonObject() = target("reorder", index, kind) { put("position", position) }
    }

    /** Volba widgetu (prázdný text ji odebere, `index`, `depth`, `count` jádro uloží jako číslo). */
    data class Set(val index: Int, val kind: String, val key: String, val value: String) : DashboardOp {
        override fun toJsonObject() =
            target("set", index, kind) {
                put("key", key)
                put("value", value)
            }
    }

    /** „Vrátit výchozí“. */
    data object Reset : DashboardOp {
        override fun toJsonObject() = buildJsonObject { put("op", "reset") }
    }

    companion object {
        /** Plocha Domů (`.samar/dashboards/home.toml`). */
        const val HOME = "home"

        internal fun target(
            op: String,
            index: Int,
            kind: String,
            extra: kotlinx.serialization.json.JsonObjectBuilder.() -> Unit,
        ): JsonObject =
            buildJsonObject {
                put("op", op)
                put("index", index)
                put("kind", kind)
                extra()
            }
    }
}
