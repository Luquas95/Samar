package io.github.luquas95.samar.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.CalDavCheck
import io.github.luquas95.samar.core.CalDavCollection
import io.github.luquas95.samar.core.CalDavEarlier
import io.github.luquas95.samar.core.CalDavHeld
import io.github.luquas95.samar.core.CalDavLogin
import io.github.luquas95.samar.core.CalDavReport
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.sync.CalDavConfig
import io.github.luquas95.samar.sync.CalDavConfigStore
import io.github.luquas95.samar.sync.CalDavProblem
import io.github.luquas95.samar.sync.CalDavRecord
import io.github.luquas95.samar.sync.CalDavSecrets
import io.github.luquas95.samar.sync.hrefsOf
import io.github.luquas95.samar.sync.loginOf
import io.github.luquas95.samar.sync.sameCalendar
import io.github.luquas95.samar.sync.samePasswordOwner
import io.github.luquas95.samar.sync.validateCalDav
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Běh a síť pro oddíl Úkoly v kalendáři (rozhraní kvůli testům; skutečné je nad `CalDavServices`). */
interface CalDavControl {
    /** Kořen vaultu, jehož úkoly se právě synchronizují; `null` = nic neběží. */
    val running: Flow<String?>

    /** Poslední běh podle kořene vaultu. */
    val last: Flow<Map<String, CalDavRecord>>

    /** Ruční běh; `null` = jiný běh úkolů už probíhá. */
    suspend fun run(root: String, approveFirst: Boolean, confirmedDeletes: List<String>): CalDavRecord?

    suspend fun check(login: CalDavLogin): CalDavCheck

    suspend fun discover(login: CalDavLogin): List<CalDavCollection>

    /** Poslední běh a čekající mazání podle stavového souboru vaultu. */
    suspend fun earlier(root: String): CalDavEarlier?

    /** Přeplánuje běh na pozadí podle uloženého připojení. */
    fun reschedule(root: String)

    /** Smaže připojení i heslo kalendáře vaultu a zruší běh na pozadí. */
    fun disconnect(root: String)
}

/** Rozepsaný formulář připojení kalendáře (bez hesla). */
data class CalDavForm(
    val url: String = "",
    val user: String = "",
    val allowHttp: Boolean = false,
    val intervalMinutes: Int = 0,
) {
    /** Připojení k uložení; [firstApproved] se přebírá z uloženého, jen když jde o tentýž kalendář. */
    fun toConfig(saved: CalDavConfig?): CalDavConfig {
        val next = CalDavConfig(url = url.trim(), user = user.trim(), allowHttp = allowHttp, intervalMinutes = intervalMinutes)
        return next.copy(firstApproved = saved != null && saved.firstApproved && sameCalendar(saved, next))
    }

    companion object {
        fun of(config: CalDavConfig?): CalDavForm =
            if (config == null) {
                CalDavForm()
            } else {
                CalDavForm(config.url, config.user, config.allowHttp, nearestInterval(config.intervalMinutes))
            }
    }
}

/** Co oddíl právě dělá na síti nebo s úložištěm. */
enum class CalDavBusy { CHECKING, FINDING }

/** Jednorázové hlášení pro uživatele. */
sealed interface CalDavNotice {
    data object Saved : CalDavNotice

    data object Disconnected : CalDavNotice

    /** Jiný běh úkolů už probíhá. */
    data object AlreadyRunning : CalDavNotice

    /** Na adrese se nenašel žádný kalendář pro úkoly. */
    data object NoneFound : CalDavNotice

    data class SaveFailed(val message: String) : CalDavNotice

    /** Věta z jádra (výsledek ověření, chyba sítě). */
    data class Text(val message: String, val bad: Boolean) : CalDavNotice
}

/** Stav oddílu Úkoly v kalendáři. */
data class CalDavUiState(
    /** Kořen otevřeného vaultu, `null` = žádný. */
    val vaultRoot: String? = null,
    val form: CalDavForm = CalDavForm(),
    /** Uložené připojení vaultu, `null` = kalendář není připojený. */
    val saved: CalDavConfig? = null,
    val hasPassword: Boolean = false,
    /** Nové heslo (prázdné = ponechat uložené). Drží se jen v paměti. */
    val passwordDraft: String = "",
    val formProblems: List<CalDavProblem> = emptyList(),
    val busy: CalDavBusy? = null,
    /** Běží právě synchronizace úkolů tohoto vaultu? */
    val running: Boolean = false,
    /** Poslední běh tohoto vaultu od spuštění aplikace. */
    val last: CalDavRecord? = null,
    /** Stav ze stavového souboru (dokud žádný běh neproběhl). */
    val earlier: CalDavEarlier? = null,
    val notice: CalDavNotice? = null,
    /** Nalezené kalendáře k výběru (dialog). */
    val calendars: List<CalDavCollection>? = null,
    /** Plán první synchronizace k potvrzení (dialog). */
    val plan: CalDavReport? = null,
    /** Čekající mazání k potvrzení (dialog); potvrzení pošle právě tyto položky. */
    val deletes: List<CalDavHeld>? = null,
    /** Dotaz „Odpojit kalendář?“. */
    val confirmDisconnect: Boolean = false,
) {
    val connected: Boolean get() = saved != null

    /** Liší se formulář od uloženého připojení? */
    val dirty: Boolean get() = form != CalDavForm.of(saved) || passwordDraft.isNotEmpty()

    /** Nejde teď nic spustit ani měnit? */
    val locked: Boolean get() = busy != null || running
}

/**
 * Úkoly v kalendáři: formulář připojení jednoho vaultu (heslo do Keystore), hledání kalendářů,
 * ověření, ruční běh a jeho dotazy (plán první synchronizace, čekající mazání).
 *
 * Dotazy se otevírají jen na příkaz uživatele: po ručním běhu nebo po klepnutí na stav. Běh na
 * pozadí jen změní stav.
 */
class CalDavViewModel(
    private val configStore: CalDavConfigStore,
    private val secrets: CalDavSecrets,
    private val control: CalDavControl,
    vaults: Flow<String?>,
) : ViewModel() {
    private val mutable = MutableStateFlow(CalDavUiState())
    val state: StateFlow<CalDavUiState> = mutable.asStateFlow()

    private var records: Map<String, CalDavRecord> = emptyMap()
    private var runningRoot: String? = null

    init {
        viewModelScope.launch {
            control.running.collect { root ->
                runningRoot = root
                mutable.update { it.copy(running = root != null && root == it.vaultRoot) }
            }
        }
        viewModelScope.launch {
            control.last.collect { map ->
                records = map
                mutable.update { it.copy(last = it.vaultRoot?.let(map::get)) }
            }
        }
        viewModelScope.launch { vaults.collect { root -> openVault(root) } }
    }

    /** Načte připojení vaultu [root] a stav z jeho stavového souboru. */
    private suspend fun openVault(root: String?) {
        val saved = root?.let(configStore::load)
        mutable.value =
            CalDavUiState(
                vaultRoot = root,
                form = CalDavForm.of(saved),
                saved = saved,
                hasPassword = root != null && secrets.has(root),
                running = root != null && root == runningRoot,
                last = root?.let(records::get),
            )
        if (root != null && saved != null) loadEarlier(root)
    }

    private suspend fun loadEarlier(root: String) {
        val earlier =
            try {
                control.earlier(root)
            } catch (error: SamarException) {
                // Stavový soubor nejde přečíst: stav se ukáže až po prvním běhu.
                null
            }
        mutable.update { if (it.vaultRoot == root) it.copy(earlier = earlier) else it }
    }

    fun onForm(transform: (CalDavForm) -> CalDavForm) {
        mutable.update { it.copy(form = transform(it.form), formProblems = emptyList(), notice = null) }
    }

    fun onPasswordDraft(value: String) {
        mutable.update { it.copy(passwordDraft = value, formProblems = emptyList(), notice = null) }
    }

    fun noticeShown() {
        mutable.update { it.copy(notice = null) }
    }

    /**
     * Problémy formuláře. Uložené heslo platí jen pro server a uživatele, ke kterým bylo zadané:
     * jinam se neposílá a je potřeba ho napsat znovu.
     */
    private fun problemsOf(current: CalDavUiState): List<CalDavProblem> {
        if (current.vaultRoot == null) return listOf(CalDavProblem.NO_VAULT)
        val next = current.form.toConfig(current.saved)
        val storedFits = current.hasPassword && (current.saved == null || samePasswordOwner(current.saved, next))
        val problems = validateCalDav(next, hasPassword = current.passwordDraft.isNotEmpty() || storedFits)
        return if (CalDavProblem.NO_PASSWORD in problems && current.hasPassword && !storedFits) {
            problems.map { if (it == CalDavProblem.NO_PASSWORD) CalDavProblem.PASSWORD_AGAIN else it }
        } else {
            problems
        }
    }

    /** Přihlášení z formuláře (rozepsané heslo, jinak uložené); `null` = formulář má chyby, ukážou se. */
    private fun loginOrProblems(): CalDavLogin? {
        val current = mutable.value
        val problems = problemsOf(current)
        if (problems.isNotEmpty()) {
            mutable.update { it.copy(formProblems = problems) }
            return null
        }
        val root = current.vaultRoot ?: return null
        val password = current.passwordDraft.ifEmpty { secrets.read(root).orEmpty() }
        if (password.isEmpty()) {
            // Uložené heslo nejde rozšifrovat (klíč zmizel).
            mutable.update { it.copy(formProblems = listOf(CalDavProblem.NO_PASSWORD)) }
            return null
        }
        return loginOf(current.form.toConfig(current.saved), password)
    }

    /** „Ověřit připojení“: jeden dotaz na server podle formuláře, nic se neukládá. */
    fun check() {
        if (mutable.value.locked) return
        val login = loginOrProblems() ?: return
        mutable.update { it.copy(busy = CalDavBusy.CHECKING, notice = null) }
        viewModelScope.launch {
            val notice =
                try {
                    val result = control.check(login)
                    CalDavNotice.Text(result.message, bad = !result.ok)
                } catch (error: SamarException) {
                    CalDavNotice.Text(error.message.orEmpty(), bad = true)
                }
            mutable.update { it.copy(busy = null, notice = notice) }
        }
    }

    /** „Najít kalendáře“: kalendáře pro úkoly v celém účtu; jeden se pak vybere. */
    fun find() {
        if (mutable.value.locked) return
        val login = loginOrProblems() ?: return
        mutable.update { it.copy(busy = CalDavBusy.FINDING, notice = null) }
        viewModelScope.launch {
            try {
                val found = control.discover(login)
                mutable.update {
                    if (found.isEmpty()) it.copy(busy = null, notice = CalDavNotice.NoneFound) else it.copy(busy = null, calendars = found)
                }
            } catch (error: SamarException) {
                mutable.update { it.copy(busy = null, notice = CalDavNotice.Text(error.message.orEmpty(), bad = true)) }
            }
        }
    }

    /** Vybraný kalendář vyplní adresu ve formuláři (uloží se až tlačítkem Uložit). */
    fun pickCalendar(calendar: CalDavCollection) {
        mutable.update { it.copy(calendars = null, form = it.form.copy(url = calendar.url), formProblems = emptyList()) }
    }

    fun dismissCalendars() {
        mutable.update { it.copy(calendars = null) }
    }

    /**
     * Uloží připojení: heslo do Keystore, ostatní do úložiště připojení vaultu, přeplánuje běh
     * na pozadí. U jiného kalendáře přestane platit potvrzení první synchronizace. `true` = uloženo.
     */
    fun save(): Boolean {
        val current = mutable.value
        if (current.busy != null) return false
        val root = current.vaultRoot
        val problems = problemsOf(current)
        if (root == null || problems.isNotEmpty()) {
            mutable.update { it.copy(formProblems = problems) }
            return false
        }
        val config = current.form.toConfig(current.saved)
        try {
            if (current.passwordDraft.isNotEmpty()) secrets.write(root, current.passwordDraft)
        } catch (error: Exception) {
            mutable.update { it.copy(notice = CalDavNotice.SaveFailed(error.message.orEmpty())) }
            return false
        }
        configStore.save(root, config)
        control.reschedule(root)
        mutable.update {
            it.copy(
                saved = config,
                form = CalDavForm.of(config),
                passwordDraft = "",
                hasPassword = secrets.has(root),
                formProblems = emptyList(),
                notice = CalDavNotice.Saved,
            )
        }
        return true
    }

    /** „Synchronizovat úkoly teď“; rozepsaný formulář se nejdřív uloží. */
    fun syncNow() {
        val current = mutable.value
        if (current.locked) return
        if (current.dirty || !current.connected) {
            if (!save()) return
            mutable.update { it.copy(notice = null) }
        }
        run(approveFirst = false, confirmedDeletes = emptyList())
    }

    /** Ruční běh a jeho dotaz: plán první synchronizace, nebo mazání, které čeká na potvrzení. */
    private fun run(approveFirst: Boolean, confirmedDeletes: List<String>) {
        val root = mutable.value.vaultRoot ?: return
        viewModelScope.launch {
            val record = control.run(root, approveFirst, confirmedDeletes)
            // Potvrzení první synchronizace mohl běh uložit do připojení.
            val saved = configStore.load(root)
            mutable.update { state ->
                if (state.vaultRoot != root) return@update state
                val report = record?.report
                val planWaiting = record?.planWaiting == true
                state.copy(
                    saved = saved,
                    notice = if (record == null) CalDavNotice.AlreadyRunning else state.notice,
                    plan = report?.takeIf { planWaiting },
                    deletes = report?.heldDeletes?.takeIf { it.isNotEmpty() && !planWaiting },
                )
            }
        }
    }

    /** „Synchronizovat úkoly“ v dialogu plánu: první synchronizace proběhne doopravdy. */
    fun approvePlan() {
        if (mutable.value.plan == null) return
        mutable.update { it.copy(plan = null) }
        run(approveFirst = true, confirmedDeletes = emptyList())
    }

    fun dismissPlan() {
        mutable.update { it.copy(plan = null) }
    }

    /** Potvrzení dialogu mazání: další běh dostane `href` právě ukázaných položek, žádné jiné. */
    fun confirmDeletes() {
        val shown = mutable.value.deletes ?: return
        mutable.update { it.copy(deletes = null) }
        run(approveFirst = false, confirmedDeletes = hrefsOf(shown))
    }

    /** „Teď ne“: nic se nezmění, mazání čeká dál a je vidět ve stavu. */
    fun dismissDeletes() {
        mutable.update { it.copy(deletes = null) }
    }

    /**
     * Klepnutí na čekající dotaz ve stavu: známý plán nebo mazání z posledního běhu se ukáže hned;
     * po spuštění aplikace (ví se jen počet ze stavového souboru) se spustí ruční běh, který se zeptá.
     */
    fun openQuestion() {
        val current = mutable.value
        if (current.locked) return
        val last = current.last
        val report = last?.report
        when {
            report != null && last.planWaiting -> mutable.update { it.copy(plan = report) }
            report != null && report.heldDeletes.isNotEmpty() -> mutable.update { it.copy(deletes = report.heldDeletes) }
            else -> syncNow()
        }
    }

    fun askDisconnect() {
        if (mutable.value.connected && !mutable.value.locked) mutable.update { it.copy(confirmDisconnect = true) }
    }

    fun dismissDisconnect() {
        mutable.update { it.copy(confirmDisconnect = false) }
    }

    /** „Odpojit“: smaže připojení i heslo kalendáře; stavový soubor ve vaultu zůstane. */
    fun disconnect() {
        val root = mutable.value.vaultRoot ?: return
        try {
            control.disconnect(root)
        } catch (error: Exception) {
            mutable.update { it.copy(confirmDisconnect = false, notice = CalDavNotice.SaveFailed(error.message.orEmpty())) }
            return
        }
        mutable.value = CalDavUiState(vaultRoot = root, notice = CalDavNotice.Disconnected)
    }
}
