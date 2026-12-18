package io.github.luquas95.samar

import android.content.Intent
import android.net.Uri
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Co přišlo z jiné aplikace (intent filtry v AndroidManifest.xml). */
sealed interface IncomingIntent {
    /** Otevřít soubor `.md` (`file://` nebo `content://`). */
    data class OpenFile(val uri: Uri) : IncomingIntent

    /** Sdílený text (nová poznámka nebo připojení k denní poznámce). */
    data class SharedText(val text: String, val subject: String?) : IncomingIntent
}

/**
 * Schránka na příchozí intent. MainActivity sem vkládá, balík A (ui/vault) čte [pending]
 * a po zpracování volá [consume].
 */
object IncomingIntents {
    private val state = MutableStateFlow<IncomingIntent?>(null)

    val pending: StateFlow<IncomingIntent?> = state.asStateFlow()

    fun offer(intent: Intent?) {
        parse(intent)?.let { state.value = it }
    }

    fun consume() {
        state.value = null
    }

    private fun parse(intent: Intent?): IncomingIntent? =
        when (intent?.action) {
            Intent.ACTION_VIEW -> intent.data?.let { IncomingIntent.OpenFile(it) }
            Intent.ACTION_SEND ->
                intent.getStringExtra(Intent.EXTRA_TEXT)?.let {
                    IncomingIntent.SharedText(it, intent.getStringExtra(Intent.EXTRA_SUBJECT))
                }
            else -> null
        }
}
