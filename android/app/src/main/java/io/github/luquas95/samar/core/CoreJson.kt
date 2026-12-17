package io.github.luquas95.samar.core

import java.time.LocalDate
import java.time.LocalDateTime
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import kotlinx.serialization.json.Json

/**
 * JSON pro hranici s jádrem. Neznámá pole se ignorují a neznámé hodnoty výčtů dají výchozí
 * hodnotu (UNKNOWN), aby novější jádro starší aplikaci neshodilo.
 */
val CoreJson: Json =
    Json {
        ignoreUnknownKeys = true
        coerceInputValues = true
        explicitNulls = false
        encodeDefaults = true
    }

/** Formáty dat a časů, které jádro čeká (jádro samo hodiny nečte). */
object CoreDates {
    private val DATE: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd")
    private val DATE_TIME: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss")
    private val MONTH: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM")
    private val SYNC_STAMP: DateTimeFormatter = DateTimeFormatter.ofPattern("yyyy-MM-dd HH-mm")

    /** `YYYY-MM-DD`. */
    fun date(date: LocalDate = LocalDate.now()): String = date.format(DATE)

    /** `YYYY-MM-DDTHH:MM:SS` (vteřiny vždy, i nulové). */
    fun dateTime(time: LocalDateTime = LocalDateTime.now()): String = time.format(DATE_TIME)

    /** `YYYY-MM`. */
    fun month(month: YearMonth): String = month.format(MONTH)

    /** `YYYY-MM-DD HH-MM` pro názvy kopií při konfliktu synchronizace. */
    fun syncStamp(time: LocalDateTime = LocalDateTime.now()): String = time.format(SYNC_STAMP)

    /** Datum z jádra (`YYYY-MM-DD`), `null` u neplatného. */
    fun parseDate(text: String): LocalDate? = runCatching { LocalDate.parse(text, DATE) }.getOrNull()
}
