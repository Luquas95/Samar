package io.github.luquas95.samar.sync

import android.content.Context
import android.content.SharedPreferences
import io.github.luquas95.samar.core.CoreJson
import kotlinx.serialization.Serializable

/**
 * Nastavení synchronizace WebDAV bez hesel (hesla drží [SyncSecrets] v Android Keystore).
 *
 * Adresa, uživatel, `allow-http`, šifrování, přenos nastavení a interval se zapisují i do globálního `config.toml`
 * (`sync.*`, stejné klíče jako desktop). Pracovník WorkManageru ale běží i bez otevřeného vaultu,
 * proto je zdrojem pro běh tato kopie v SharedPreferences `sync`. Volba „jen Wi-Fi“ existuje jen
 * na Androidu, do `config.toml` se nepíše (desktop by ji hlásil jako neznámou).
 */
@Serializable
data class SyncConfig(
    /** Složka vaultu, který se synchronizuje (absolutní cesta). */
    val vaultRoot: String = "",
    /** Složka na serveru WebDAV, např. `https://dav.example.ts.net/projekty/`. */
    val url: String = "",
    val user: String = "",
    /** Povolit nešifrované `http://` (jen důvěryhodná síť). */
    val allowHttp: Boolean = false,
    /** Šifrovat obsah souborů heslem šifrování. */
    val encrypt: Boolean = false,
    /** Synchronizace na pozadí po minutách; 0 = jen ručně. */
    val intervalMinutes: Int = 0,
    /** Na pozadí jen přes Wi-Fi (neměřenou síť). */
    val wifiOnly: Boolean = true,
    /** Přenášet i nastavení vaultu (`.samar`: volby, vzhled, šablony, záložky…). */
    val settings: Boolean = true,
) {
    /** Adresa bez mezer a koncových lomítek (pro porovnání serverů). */
    val normalizedUrl: String get() = normalizeUrl(url)
}

/** Adresa bez okrajových mezer a koncových `/` (stejně jako `remote_id` v jádru). */
fun normalizeUrl(url: String): String = url.trim().trimEnd('/')

/** Co v nastavení synchronizace chybí nebo je špatně. */
@Serializable
enum class SyncProblem {
    NO_VAULT,
    NO_URL,
    BAD_URL,
    HTTP_NOT_ALLOWED,
    NO_USER,
    NO_PASSWORD,
    NO_PASSPHRASE,
    SHORT_PASSPHRASE,
}

/** Nejkratší heslo šifrování (stejně jako desktop). */
const val MIN_PASSPHRASE_LENGTH = 8

/** Minimum periodické práce WorkManageru. */
const val MIN_PERIODIC_MINUTES = 15

/** Nejdelší interval (jako `sync.interval` na desktopu). */
const val MAX_INTERVAL_MINUTES = 1440

/** Nabízené intervaly v minutách; 0 = jen ručně. */
val INTERVAL_CHOICES: List<Int> = listOf(0, 15, 30, 60, 120, 360, 720, 1440)

/**
 * Ověří nastavení před během. [passwordLength] a [passphraseLength] jsou délky uložených hesel
 * (0 = chybí); hesla sama se sem nepředávají.
 */
fun validate(config: SyncConfig, passwordLength: Int, passphraseLength: Int): List<SyncProblem> {
    val problems = mutableListOf<SyncProblem>()
    if (config.vaultRoot.isBlank()) problems += SyncProblem.NO_VAULT
    val url = config.url.trim()
    val lower = url.lowercase()
    when {
        url.isEmpty() -> problems += SyncProblem.NO_URL
        lower.startsWith("https://") -> if (url.length <= "https://".length) problems += SyncProblem.BAD_URL
        lower.startsWith("http://") -> {
            if (url.length <= "http://".length) {
                problems += SyncProblem.BAD_URL
            } else if (!config.allowHttp) {
                problems += SyncProblem.HTTP_NOT_ALLOWED
            }
        }
        else -> problems += SyncProblem.BAD_URL
    }
    if (config.user.isBlank()) problems += SyncProblem.NO_USER
    if (passwordLength == 0) problems += SyncProblem.NO_PASSWORD
    if (config.encrypt) {
        when {
            passphraseLength == 0 -> problems += SyncProblem.NO_PASSPHRASE
            passphraseLength < MIN_PASSPHRASE_LENGTH -> problems += SyncProblem.SHORT_PASSPHRASE
        }
    }
    return problems
}

/** Interval periodické práce v minutách (nejméně [MIN_PERIODIC_MINUTES]); `null` = jen ručně. */
fun periodicMinutes(intervalMinutes: Int): Long? =
    when {
        intervalMinutes <= 0 -> null
        else -> intervalMinutes.coerceIn(MIN_PERIODIC_MINUTES, MAX_INTERVAL_MINUTES).toLong()
    }

/** Úložiště [SyncConfig]; rozhraní kvůli testům. */
interface SyncConfigStore {
    fun load(): SyncConfig

    fun save(config: SyncConfig)
}

/** [SyncConfigStore] v SharedPreferences `sync` (JSON). */
class PrefsSyncConfigStore(context: Context) : SyncConfigStore {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    override fun load(): SyncConfig {
        val json = prefs.getString(KEY, null) ?: return SyncConfig()
        return runCatching { CoreJson.decodeFromString(SyncConfig.serializer(), json) }.getOrElse { SyncConfig() }
    }

    override fun save(config: SyncConfig) {
        prefs.edit().putString(KEY, CoreJson.encodeToString(SyncConfig.serializer(), config)).apply()
    }

    private companion object {
        const val PREFS = "sync"
        const val KEY = "config"
    }
}
