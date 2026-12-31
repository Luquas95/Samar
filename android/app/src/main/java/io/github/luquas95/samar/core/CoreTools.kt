package io.github.luquas95.samar.core

import kotlinx.coroutines.Dispatchers

/**
 * Funkce jádra, které nepotřebují otevřený vault: zvýraznění, doplňování, vlastnosti,
 * vykreslení obrázků a synchronizace. Výpočetní běží na `Dispatchers.Default`, práce se sítí
 * a soubory na `Dispatchers.IO`.
 */
object CoreTools {
    /** Ověří, že knihovna jádra odpovídá kontraktu ([SamarCore.CONTRACT_VERSION]). */
    suspend fun version(): VersionInfo =
        coreCall(Dispatchers.IO) {
            val info = decode<VersionInfo>(SamarCore.version())
            if (info.contract != SamarCore.CONTRACT_VERSION) {
                throw SamarException(
                    ErrorCode.INTERNAL,
                    "Knihovna jádra má kontrakt ${info.contract}, aplikace čeká ${SamarCore.CONTRACT_VERSION}.",
                )
            }
            info
        }

    suspend fun highlight(text: String): HighlightResult =
        coreCall(Dispatchers.Default) { decode(SamarCore.highlight(text)) }

    /** Co se doplňuje u kurzoru ([cursor] v UTF-16); `null` = nic. */
    suspend fun completionAt(text: String, cursor: Int): Completion? =
        coreCall(Dispatchers.Default) { decode(SamarCore.completionAt(text, cursor)) }

    suspend fun properties(text: String): PropertiesResult =
        coreCall(Dispatchers.Default) { decode(SamarCore.properties(text)) }

    /** Nastaví vlastnost ([input] podle typu; seznam oddělený čárkou), `null` ji odebere. */
    suspend fun setProperty(text: String, key: String, kind: PropertyKind, input: String?): TextEdit? =
        coreCall(Dispatchers.Default) { decode(SamarCore.setProperty(text, key, kind.wire, input)) }

    /** Nadpisy poznámky pro osnovu (stejný rozbor jako desktop). */
    suspend fun headings(text: String): List<NoteHeading> =
        coreCall(Dispatchers.Default) { decode(SamarCore.headings(text)) }

    /** Řádkový rozdíl dvou textů (historie verzí). */
    suspend fun diffLines(old: String, new: String): List<DiffLine> =
        coreCall(Dispatchers.Default) { decode(SamarCore.diffLines(old, new)) }

    /** PNG diagramu Mermaid; [scale] = `LocalDensity.current.density`. */
    suspend fun renderMermaid(source: String, theme: DiagramTheme, scale: Float): ByteArray =
        coreCall(Dispatchers.Default) { SamarCore.renderMermaid(source, CoreJson.encodeToString(DiagramTheme.serializer(), theme), scale) }

    /** PNG vzorce; [fontSize] v bodech, [colorArgb] = `Color.toArgb()`. */
    suspend fun renderMath(
        latex: String,
        display: Boolean,
        fontSize: Float,
        colorArgb: Int,
        scale: Float,
    ): ByteArray = coreCall(Dispatchers.Default) { SamarCore.renderMath(latex, display, fontSize, colorArgb, scale) }

    /** Synchronizace složky vaultu [vaultRoot] (WorkManager; nepotřebuje otevřený vault). */
    suspend fun syncRun(vaultRoot: String, request: SyncRequest): SyncReport =
        coreCall(Dispatchers.IO) {
            decode(SamarCore.syncRun(vaultRoot, CoreJson.encodeToString(SyncRequest.serializer(), request)))
        }

    /**
     * Synchronizace úkolů vaultu [vaultRoot] s kalendářem CalDAV (WorkManager i obrazovka;
     * nepotřebuje otevřený vault). [globalConfig] = globální `config.toml` aplikace.
     */
    suspend fun caldavRun(vaultRoot: String, globalConfig: String, request: CalDavRequest): CalDavReport =
        coreCall(Dispatchers.IO) {
            decode(SamarCore.caldavRun(vaultRoot, globalConfig, CoreJson.encodeToString(CalDavRequest.serializer(), request)))
        }

    /** Kalendáře pro úkoly, které má účet na serveru (adresa může být server, účet i kalendář). */
    suspend fun caldavDiscover(login: CalDavLogin): List<CalDavCollection> =
        coreCall(Dispatchers.IO) {
            decode(SamarCore.caldavDiscover(CoreJson.encodeToString(CalDavLogin.serializer(), login)))
        }

    /** Ověří adresu kalendáře a přihlášení; na server nic nezapíše. */
    suspend fun caldavCheck(login: CalDavLogin): CalDavCheck =
        coreCall(Dispatchers.IO) {
            decode(SamarCore.caldavCheck(CoreJson.encodeToString(CalDavLogin.serializer(), login)))
        }

    /** Poslední běh a čekající mazání podle stavového souboru vaultu; `null` = ještě nikdy. */
    suspend fun caldavEarlier(vaultRoot: String): CalDavEarlier? =
        coreCall(Dispatchers.IO) { decode(SamarCore.caldavEarlier(vaultRoot)) }
}
