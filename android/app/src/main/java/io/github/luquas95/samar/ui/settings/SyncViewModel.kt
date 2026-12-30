package io.github.luquas95.samar.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.ConfigScope
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.sync.INTERVAL_CHOICES
import io.github.luquas95.samar.sync.ManualWorkState
import io.github.luquas95.samar.sync.MIN_PASSPHRASE_LENGTH
import io.github.luquas95.samar.sync.SecretKind
import io.github.luquas95.samar.sync.SyncConfig
import io.github.luquas95.samar.sync.SyncConfigStore
import io.github.luquas95.samar.sync.SyncProblem
import io.github.luquas95.samar.sync.SyncRunner
import io.github.luquas95.samar.sync.SyncSecrets
import io.github.luquas95.samar.sync.SyncState
import io.github.luquas95.samar.sync.normalizeUrl
import io.github.luquas95.samar.sync.validate
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.intOrNull

/** Plánování ve WorkManageru (rozhraní kvůli testům; skutečné je `SyncScheduler`). */
interface SyncControl {
    val manualState: Flow<ManualWorkState>

    fun runNow()

    fun cancelManual()

    fun reschedule(config: SyncConfig, configured: Boolean)
}

/** Otevřený vault pro obrazovku Synchronizace: kořen a zápis voleb `sync.*` do globální vrstvy. */
data class SyncVault(val root: String, val backend: SettingsBackend)

/** Rozepsaný formulář (bez hesel). */
data class SyncForm(
    val url: String = "",
    val user: String = "",
    val allowHttp: Boolean = false,
    val encrypt: Boolean = false,
    val intervalMinutes: Int = 0,
    val wifiOnly: Boolean = true,
    val settings: Boolean = true,
) {
    fun toConfig(vaultRoot: String): SyncConfig =
        SyncConfig(
            vaultRoot = vaultRoot,
            url = url.trim(),
            user = user.trim(),
            allowHttp = allowHttp,
            encrypt = encrypt,
            intervalMinutes = intervalMinutes,
            wifiOnly = wifiOnly,
            settings = settings,
        )

    companion object {
        fun of(config: SyncConfig): SyncForm =
            SyncForm(
                url = config.url,
                user = config.user,
                allowHttp = config.allowHttp,
                encrypt = config.encrypt,
                intervalMinutes = config.intervalMinutes,
                wifiOnly = config.wifiOnly,
                settings = config.settings,
            )
    }
}

/** Výsledek uložení formuláře. */
sealed interface SaveOutcome {
    data object Saved : SaveOutcome

    /** Uloženo, ale zápis do `config.toml` hlásí varování nebo chybu. */
    data class SavedWithWarnings(val warnings: List<String>) : SaveOutcome

    data class Failed(val message: String) : SaveOutcome
}

/** Pole formuláře, na které jde skočit z hlášení chyby. */
enum class SyncField { URL, USER, PASSWORD, PASSPHRASE }

/** Pole, ve kterém se [problem] opravuje; `null` = ve formuláři takové není. */
fun fieldOf(problem: SyncProblem): SyncField? =
    when (problem) {
        SyncProblem.NO_VAULT -> null
        SyncProblem.NO_URL, SyncProblem.BAD_URL, SyncProblem.HTTP_NOT_ALLOWED -> SyncField.URL
        SyncProblem.NO_USER -> SyncField.USER
        SyncProblem.NO_PASSWORD -> SyncField.PASSWORD
        SyncProblem.NO_PASSPHRASE, SyncProblem.SHORT_PASSPHRASE -> SyncField.PASSPHRASE
    }

/**
 * „Synchronizovat teď“ se nespustilo kvůli [problem]. [attempt] odlišuje opakované klepnutí, aby
 * obrazovka na pole skočila znovu.
 */
data class SyncRefusal(val problem: SyncProblem, val attempt: Int)

/** Stav obrazovky Synchronizace. */
data class SyncUiState(
    val form: SyncForm = SyncForm(),
    /** Formulář, jak ho obrazovka naposledy načetla, předvyplnila nebo uložila (bez úprav uživatele). */
    val baseline: SyncForm = SyncForm(),
    val saved: SyncConfig = SyncConfig(),
    val hasPassword: Boolean = false,
    val hasPassphrase: Boolean = false,
    /** Nové heslo (prázdné = ponechat uložené). Drží se jen v paměti. */
    val passwordDraft: String = "",
    val passphraseDraft: String = "",
    /** Kořen otevřeného vaultu, `null` = žádný. */
    val vaultRoot: String? = null,
    /** Chyby formuláře po pokusu o uložení. */
    val formProblems: List<SyncProblem> = emptyList(),
    /** Proč se „Synchronizovat teď“ nespustilo; ukazuje se přímo u tlačítka. */
    val refusal: SyncRefusal? = null,
    val saving: Boolean = false,
    val saveOutcome: SaveOutcome? = null,
    /** Odchod z obrazovky čeká na odpověď „Zahodit neuložené změny?“. */
    val confirmLeave: Boolean = false,
    val running: Boolean = false,
    val manual: ManualWorkState = ManualWorkState.IDLE,
    val sync: SyncState = SyncState(),
) {
    /** Liší se formulář od uloženého nastavení? */
    val dirty: Boolean
        get() =
            form != SyncForm.of(saved) || passwordDraft.isNotEmpty() || passphraseDraft.isNotEmpty() ||
                (vaultRoot != null && saved.url.isNotEmpty() && saved.vaultRoot != vaultRoot)

    /** Rozepsal uživatel ve formuláři něco, co by odchodem z obrazovky zmizelo? */
    val unsavedEdits: Boolean
        get() = form != baseline || passwordDraft.isNotEmpty() || passphraseDraft.isNotEmpty()

    /** Chybí v uloženém nastavení něco pro běh? */
    val savedProblems: List<SyncProblem>
        get() = validate(saved, if (hasPassword) 1 else 0, if (hasPassphrase) MIN_PASSPHRASE_LENGTH else 0)

    /** Je synchronizace nastavená pro jiný vault, než je otevřený? */
    val otherVault: Boolean
        get() = vaultRoot != null && saved.vaultRoot.isNotEmpty() && saved.vaultRoot != vaultRoot

    /** Běží nebo čeká běh? */
    val busy: Boolean get() = running || manual != ManualWorkState.IDLE
}

/** Hodnota volby [key] (cesta s tečkami) ve vrstvě [config]; chybí nebo `null` = `null`. */
internal fun lookup(config: JsonObject, key: String): JsonElement? {
    var node: JsonElement = config
    for (part in key.split('.')) {
        node = (node as? JsonObject)?.get(part) ?: return null
    }
    return node.takeUnless { it is JsonNull }
}

/** Volby `sync.*` z globální vrstvy `config.toml` (desktopové klíče) jako formulář. */
fun formFromGlobal(global: JsonObject): SyncForm? {
    val url = (lookup(global, "sync.url") as? JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty()
    if (url.isBlank()) return null
    val interval = (lookup(global, "sync.interval") as? JsonPrimitive)?.takeUnless { it.isString }?.intOrNull ?: 0
    return SyncForm(
        url = url,
        user = (lookup(global, "sync.user") as? JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty(),
        allowHttp = (lookup(global, "sync.allow-http") as? JsonPrimitive)?.booleanOrNull ?: false,
        encrypt = (lookup(global, "sync.encrypt") as? JsonPrimitive)?.booleanOrNull ?: false,
        intervalMinutes = nearestInterval(interval),
        settings = (lookup(global, "sync.settings") as? JsonPrimitive)?.booleanOrNull ?: true,
    )
}

/** Nejbližší nabízený interval (0 zůstane 0). */
fun nearestInterval(minutes: Int): Int =
    if (minutes <= 0) 0 else INTERVAL_CHOICES.filter { it > 0 }.minBy { kotlin.math.abs(it - minutes) }

/**
 * Synchronizace: formulář nastavení (hesla do Keystore), ruční běh, poslední výsledek, potvrzení
 * plánu první synchronizace a zadrženého mazání.
 */
class SyncViewModel(
    private val configStore: SyncConfigStore,
    private val secrets: SyncSecrets,
    private val runner: SyncRunner,
    private val control: SyncControl,
    vaults: Flow<SyncVault?>,
) : ViewModel() {
    private val mutable = MutableStateFlow(initialState())
    val state: StateFlow<SyncUiState> = mutable.asStateFlow()

    private var vault: SyncVault? = null

    /** Kolikrát se „Synchronizovat teď“ nespustilo. */
    private var refusals = 0

    private fun initialState(): SyncUiState {
        val saved = configStore.load()
        return SyncUiState(
            form = SyncForm.of(saved),
            baseline = SyncForm.of(saved),
            saved = saved,
            hasPassword = secrets.has(SecretKind.PASSWORD),
            hasPassphrase = secrets.has(SecretKind.PASSPHRASE),
            sync = runner.state.value,
        )
    }

    init {
        viewModelScope.launch { runner.state.collect { sync -> mutable.update { it.copy(sync = sync) } } }
        viewModelScope.launch { runner.running.collect { running -> mutable.update { it.copy(running = running) } } }
        viewModelScope.launch { control.manualState.collect { manual -> mutable.update { it.copy(manual = manual) } } }
        viewModelScope.launch {
            vaults.collect { next ->
                vault = next
                mutable.update { it.copy(vaultRoot = next?.root) }
                if (next != null) importFromGlobal(next)
            }
        }
    }

    /** Nic uloženého na Androidu, ale `config.toml` má `sync.*`: předvyplnit formulář. */
    private suspend fun importFromGlobal(target: SyncVault) {
        val current = mutable.value
        if (current.saved.url.isNotEmpty() || current.form.url.isNotEmpty()) return
        val form =
            try {
                formFromGlobal(target.backend.readConfig(ConfigScope.GLOBAL))
            } catch (error: SamarException) {
                null
            } ?: return
        // Předvyplnění není úprava uživatele: odchod bez dalších změn se neptá.
        mutable.update { if (it.form.url.isEmpty()) it.copy(form = form, baseline = form) else it }
    }

    /**
     * Uživatel chce odejít (systémové Zpět, šipka v liště). `true` = odejít hned; s rozepsanými
     * změnami se nejdřív zeptá ([SyncUiState.confirmLeave]) a vrátí `false`.
     */
    fun requestLeave(): Boolean {
        if (!mutable.value.unsavedEdits) return true
        mutable.update { it.copy(confirmLeave = true) }
        return false
    }

    /** Odpověď „Zůstat“: formulář zůstane rozepsaný. */
    fun stay() {
        mutable.update { it.copy(confirmLeave = false) }
    }

    /** Odpověď „Zahodit“: formulář se vrátí k uloženému stavu; obrazovka pak odejde. */
    fun discardEdits() {
        mutable.update {
            it.copy(
                confirmLeave = false,
                form = it.baseline,
                passwordDraft = "",
                passphraseDraft = "",
                formProblems = emptyList(),
                refusal = null,
            )
        }
    }

    fun onForm(transform: (SyncForm) -> SyncForm) {
        mutable.update { it.copy(form = transform(it.form), formProblems = emptyList(), refusal = null, saveOutcome = null) }
    }

    fun onPasswordDraft(value: String) {
        mutable.update { it.copy(passwordDraft = value, formProblems = emptyList(), refusal = null, saveOutcome = null) }
    }

    fun onPassphraseDraft(value: String) {
        mutable.update { it.copy(passphraseDraft = value, formProblems = emptyList(), refusal = null, saveOutcome = null) }
    }

    /** Smaže uložené heslo ([SecretKind]). */
    fun forgetSecret(kind: SecretKind) {
        try {
            secrets.write(kind, null)
        } catch (error: Exception) {
            mutable.update { it.copy(saveOutcome = SaveOutcome.Failed(error.message.orEmpty())) }
            return
        }
        val saved = configStore.load()
        mutable.update {
            it.copy(
                hasPassword = secrets.has(SecretKind.PASSWORD),
                hasPassphrase = secrets.has(SecretKind.PASSPHRASE),
            )
        }
        control.reschedule(saved, mutable.value.savedProblems.isEmpty())
    }

    /** Problémy formuláře před uložením (s rozepsanými hesly). */
    private fun formProblems(current: SyncUiState, root: String): List<SyncProblem> {
        val password = current.passwordDraft.length.takeIf { it > 0 } ?: if (current.hasPassword) 1 else 0
        val passphrase =
            current.passphraseDraft.length.takeIf { it > 0 } ?: if (current.hasPassphrase) MIN_PASSPHRASE_LENGTH else 0
        return validate(current.form.toConfig(root), password, passphrase)
    }

    /**
     * Uloží formulář: hesla do Keystore, volby do SharedPreferences a do globálního `config.toml`
     * (`sync.*` jako na desktopu), přeplánuje běh na pozadí. [then] se spustí po úspěchu.
     */
    fun save(then: (() -> Unit)? = null) {
        val current = mutable.value
        if (current.saving) return
        val root = current.vaultRoot ?: current.saved.vaultRoot
        val problems = formProblems(current, root)
        if (problems.isNotEmpty()) {
            mutable.update { it.copy(formProblems = problems) }
            return
        }
        mutable.update { it.copy(saving = true, formProblems = emptyList(), refusal = null, saveOutcome = null) }
        viewModelScope.launch {
            val config = current.form.toConfig(root)
            try {
                if (current.passwordDraft.isNotEmpty()) secrets.write(SecretKind.PASSWORD, current.passwordDraft)
                if (current.passphraseDraft.isNotEmpty()) secrets.write(SecretKind.PASSPHRASE, current.passphraseDraft)
            } catch (error: Exception) {
                mutable.update { it.copy(saving = false, saveOutcome = SaveOutcome.Failed(error.message.orEmpty())) }
                return@launch
            }
            if (normalizeUrl(current.saved.url) != config.normalizedUrl || current.saved.vaultRoot != config.vaultRoot) {
                // Jiný server nebo vault: potvrzení plánu a mazání se nepřenáší.
                runner.resetDecisions()
            }
            configStore.save(config)
            val warnings = mirrorToGlobal(config)
            mutable.update {
                it.copy(
                    saving = false,
                    saved = config,
                    form = SyncForm.of(config),
                    baseline = SyncForm.of(config),
                    passwordDraft = "",
                    passphraseDraft = "",
                    hasPassword = secrets.has(SecretKind.PASSWORD),
                    hasPassphrase = secrets.has(SecretKind.PASSPHRASE),
                    saveOutcome = if (warnings.isEmpty()) SaveOutcome.Saved else SaveOutcome.SavedWithWarnings(warnings),
                )
            }
            control.reschedule(config, mutable.value.savedProblems.isEmpty())
            then?.invoke()
        }
    }

    /** Zapíše `sync.*` (bez hesel) do globální vrstvy otevřeného vaultu; vrátí varování. */
    private suspend fun mirrorToGlobal(config: SyncConfig): List<String> {
        val target = vault?.backend ?: return emptyList()
        val values =
            listOf(
                "sync.url" to JsonPrimitive(config.url),
                "sync.user" to JsonPrimitive(config.user),
                "sync.allow-http" to JsonPrimitive(config.allowHttp),
                "sync.encrypt" to JsonPrimitive(config.encrypt),
                "sync.interval" to JsonPrimitive(config.intervalMinutes),
                "sync.settings" to JsonPrimitive(config.settings),
            )
        return try {
            var warnings: List<String> = emptyList()
            for ((key, value) in values) {
                warnings = target.writeSetting(ConfigScope.GLOBAL, key, value)
            }
            warnings
        } catch (error: SamarException) {
            listOf(error.message.orEmpty())
        }
    }

    fun saveOutcomeShown() {
        mutable.update { it.copy(saveOutcome = null) }
    }

    /** „Synchronizovat teď“; rozepsaný formulář se nejdřív uloží. */
    fun syncNow() {
        val current = mutable.value
        if (current.busy) return
        if (current.dirty) {
            save { control.runNow() }
            refuse(mutable.value.formProblems)
            return
        }
        val problems = current.savedProblems
        if (problems.isNotEmpty()) {
            refuse(problems)
            return
        }
        control.runNow()
    }

    /** Ohlásí u tlačítka první z chyb [problems], kvůli kterým se synchronizace nespustila. */
    private fun refuse(problems: List<SyncProblem>) {
        val first = problems.firstOrNull() ?: return
        refusals++
        mutable.update { it.copy(formProblems = problems, refusal = SyncRefusal(first, refusals)) }
    }

    /** Zruší běh, který čeká na síť. */
    fun cancelWaiting() {
        control.cancelManual()
    }

    /** Potvrdí plán první synchronizace a spustí ji. */
    fun approvePlan() {
        val url = mutable.value.sync.last?.url ?: mutable.value.saved.url
        runner.approvePlan(url)
        control.runNow()
    }

    /** Potvrdí zadržená mazání a spustí synchronizaci, která je provede. */
    fun confirmDeletes() {
        val pending = mutable.value.sync.pendingDeletes
        if (pending.isEmpty()) return
        runner.confirmDeletes(pending)
        control.runNow()
    }

    /** Odmítne zadržená mazání (soubory zůstanou). */
    fun declineDeletes() {
        val pending = mutable.value.sync.pendingDeletes
        if (pending.isEmpty()) return
        runner.declineDeletes(pending)
    }
}
