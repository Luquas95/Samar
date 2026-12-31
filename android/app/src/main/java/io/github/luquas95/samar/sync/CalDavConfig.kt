package io.github.luquas95.samar.sync

import android.content.Context
import android.content.SharedPreferences
import io.github.luquas95.samar.core.CalDavLogin
import io.github.luquas95.samar.core.CoreJson
import java.net.URI
import kotlinx.serialization.Serializable

/**
 * Připojení kalendáře pro úkoly jednoho vaultu, bez hesla (heslo drží [CalDavSecrets]
 * v Android Keystore). Každý vault má vlastní záznam; klíčem je kořen vaultu.
 */
@Serializable
data class CalDavConfig(
    /** Adresa kalendáře pro úkoly, např. `https://git.example.ts.net/dav/calendars/user/ukoly/`. */
    val url: String = "",
    val user: String = "",
    /** Povolit nešifrované `http://` (jen důvěryhodná síť). */
    val allowHttp: Boolean = false,
    /** Synchronizace na pozadí po minutách; 0 = jen ručně. */
    val intervalMinutes: Int = 0,
    /**
     * Uživatel potvrdil plán první synchronizace s tímto kalendářem a ta proběhla. Dokud to
     * neplatí, na pozadí se úkoly nesynchronizují ([backgroundAllowed]).
     */
    val firstApproved: Boolean = false,
)

/** Co v připojení kalendáře chybí nebo je špatně. */
enum class CalDavProblem {
    NO_VAULT,
    NO_URL,
    BAD_URL,
    HTTP_NOT_ALLOWED,
    NO_USER,
    NO_PASSWORD,

    /** Server nebo uživatel se změnil: uložené heslo patří jinam, je potřeba ho zadat znovu. */
    PASSWORD_AGAIN,
}

/** Ověří připojení před uložením nebo během; [hasPassword] = heslo je uložené nebo rozepsané. */
fun validateCalDav(config: CalDavConfig, hasPassword: Boolean): List<CalDavProblem> {
    val problems = mutableListOf<CalDavProblem>()
    val url = config.url.trim()
    val lower = url.lowercase()
    when {
        url.isEmpty() -> problems += CalDavProblem.NO_URL
        lower.startsWith("https://") -> if (url.length <= "https://".length) problems += CalDavProblem.BAD_URL
        lower.startsWith("http://") -> {
            if (url.length <= "http://".length) {
                problems += CalDavProblem.BAD_URL
            } else if (!config.allowHttp) {
                problems += CalDavProblem.HTTP_NOT_ALLOWED
            }
        }
        else -> problems += CalDavProblem.BAD_URL
    }
    if (config.user.isBlank()) problems += CalDavProblem.NO_USER
    if (!hasPassword) problems += CalDavProblem.NO_PASSWORD
    return problems
}

/**
 * Server adresy [url] (schéma, hostitel, port) malými písmeny; u neplatné adresy celá adresa.
 * Podle něj se pozná, že se připojení přestěhovalo jinam a uložené heslo se tam nesmí poslat.
 */
fun originOf(url: String): String {
    val trimmed = url.trim()
    val uri = runCatching { URI(trimmed) }.getOrNull()
    val host = uri?.host ?: return normalizeUrl(trimmed).lowercase()
    val port = if (uri.port >= 0) ":${uri.port}" else ""
    return "${uri.scheme.orEmpty()}://$host$port".lowercase()
}

/** Patří uložené heslo připojení [saved] i k připojení [next] (stejný server i uživatel)? */
fun samePasswordOwner(saved: CalDavConfig, next: CalDavConfig): Boolean =
    originOf(saved.url) == originOf(next.url) && saved.user.trim() == next.user.trim()

/** Je [next] jiný kalendář než [saved] (potvrzení první synchronizace pro něj neplatí)? */
fun sameCalendar(saved: CalDavConfig, next: CalDavConfig): Boolean =
    normalizeUrl(saved.url) == normalizeUrl(next.url) && saved.user.trim() == next.user.trim()

/**
 * Smí se úkoly vaultu synchronizovat na pozadí? Jen se zapnutým modulem, úplným připojením,
 * nenulovým intervalem a potvrzenou první synchronizací: běh na pozadí nikdy nepotvrzuje plán
 * první synchronizace, proto se bez potvrzení nespouští vůbec.
 */
fun backgroundAllowed(config: CalDavConfig?, hasPassword: Boolean, moduleOn: Boolean): Boolean =
    config != null &&
        moduleOn &&
        config.firstApproved &&
        periodicMinutes(config.intervalMinutes) != null &&
        validateCalDav(config, hasPassword).isEmpty()

/** Interval periodické práce v minutách; `null` = na pozadí se nesynchronizuje ([backgroundAllowed]). */
fun backgroundMinutes(config: CalDavConfig?, hasPassword: Boolean, moduleOn: Boolean): Long? =
    if (config != null && backgroundAllowed(config, hasPassword, moduleOn)) periodicMinutes(config.intervalMinutes) else null

/** Přihlášení pro jádro z připojení a hesla. */
fun loginOf(config: CalDavConfig, password: String): CalDavLogin =
    CalDavLogin(url = config.url.trim(), user = config.user.trim(), password = password, allowHttp = config.allowHttp)

/** Úložiště připojení kalendářů po vaultech; rozhraní kvůli testům. */
interface CalDavConfigStore {
    /** Připojení vaultu [root], `null` = kalendář připojený není. */
    fun load(root: String): CalDavConfig?

    fun save(root: String, config: CalDavConfig)

    /** Odpojí kalendář vaultu [root]. */
    fun remove(root: String)

    /** Vaulty s připojeným kalendářem. */
    fun roots(): List<String>
}

/** [CalDavConfigStore] v SharedPreferences `caldav`: klíč je kořen vaultu, hodnota JSON. */
class PrefsCalDavConfigStore(context: Context) : CalDavConfigStore {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    override fun load(root: String): CalDavConfig? {
        val json = prefs.getString(root, null) ?: return null
        return runCatching { CoreJson.decodeFromString(CalDavConfig.serializer(), json) }.getOrNull()
    }

    override fun save(root: String, config: CalDavConfig) {
        prefs.edit().putString(root, CoreJson.encodeToString(CalDavConfig.serializer(), config)).apply()
    }

    override fun remove(root: String) {
        prefs.edit().remove(root).apply()
    }

    override fun roots(): List<String> = prefs.all.keys.sorted()

    private companion object {
        const val PREFS = "caldav"
    }
}

/**
 * Hesla kalendářů po vaultech. Nikdy se nezapisují do `config.toml` ani jinam v čitelné podobě
 * a jsou oddělená od hesel WebDAV ([SyncSecrets]). Rozhraní kvůli testům.
 */
interface CalDavSecrets {
    /** Uložené heslo kalendáře vaultu [root], `null` = není nebo nejde rozšifrovat. */
    fun read(root: String): String?

    /** Uloží heslo; `null` nebo prázdné ho smaže. */
    fun write(root: String, value: String?)

    fun has(root: String): Boolean
}

/** [CalDavSecrets] v [KeystoreBox] `caldav_secrets`; jméno záznamu je kořen vaultu. */
class KeystoreCalDavSecrets(context: Context) : CalDavSecrets {
    private val box = KeystoreBox(context, PREFS)

    override fun read(root: String): String? = box.read(root)

    override fun write(root: String, value: String?) = box.write(root, value)

    override fun has(root: String): Boolean = box.has(root)

    private companion object {
        const val PREFS = "caldav_secrets"
    }
}
