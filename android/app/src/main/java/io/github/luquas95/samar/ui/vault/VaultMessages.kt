package io.github.luquas95.samar.ui.vault

import android.content.res.Resources
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.ui.common.hintOf

/** Text pro uživatele, který ViewModel skládá bez přístupu ke zdrojům. */
sealed interface UiMessage {
    /** Chyba jádra: český text z Rustu a případná rada ([hintOf]). */
    data class Core(val text: String, @param:StringRes val hint: Int?) : UiMessage

    /** Text ze zdrojů balíku. */
    data class Res(@param:StringRes val id: Int, val args: List<Any> = emptyList()) : UiMessage

    /** Množné číslo ze zdrojů ([count] je i prvním argumentem). */
    data class Plural(@param:PluralsRes val id: Int, val count: Int) : UiMessage

    companion object {
        fun of(error: SamarException): UiMessage = Core(error.message.orEmpty(), hintOf(error))
    }
}

/** Akce u oznámení (tlačítko ve snackbaru). */
sealed interface NoticeAction {
    data object REBUILD_INDEX : NoticeAction

    data object RETRY_REFRESH : NoticeAction

    /** „Vrátit“ po smazání do koše: obnoví položku [path] z koše (nejnovější smazání té cesty). */
    data class UndoTrash(val path: String) : NoticeAction

    /** „Vrátit“ po přesunu: přesune [to] zpět na [from] (odkazy stejně jako při přesunu). */
    data class UndoMove(val from: String, val to: String, val updateLinks: Boolean) : NoticeAction
}

/** Jednorázové oznámení (snackbar); [id] odliší dvě stejné zprávy. */
data class Notice(val id: Long, val message: UiMessage, val action: NoticeAction? = null)

/** Text zprávy mimo kompozici (snackbar v `LaunchedEffect`). */
fun UiMessage.resolve(resources: Resources): String =
    when (this) {
        is UiMessage.Core -> {
            val hintText = hint?.let { resources.getString(it) }
            if (hintText == null) text else resources.getString(R.string.vault_error_with_hint, text, hintText)
        }
        is UiMessage.Res -> resources.getString(id, *args.toTypedArray())
        is UiMessage.Plural -> resources.getQuantityString(id, count, count)
    }

@Composable
fun UiMessage.text(): String =
    when (this) {
        is UiMessage.Core -> {
            val hintText = hint?.let { stringResource(it) }
            if (hintText == null) text else stringResource(R.string.vault_error_with_hint, text, hintText)
        }
        is UiMessage.Res -> stringResource(id, *args.toTypedArray())
        is UiMessage.Plural -> pluralStringResource(id, count, count)
    }

@StringRes
fun NameProblem.messageRes(): Int =
    when (this) {
        NameProblem.EMPTY -> R.string.vault_name_empty
        NameProblem.RESERVED -> R.string.vault_name_reserved
        NameProblem.HIDDEN -> R.string.vault_name_hidden
        NameProblem.FORBIDDEN_CHAR -> R.string.vault_name_forbidden
        NameProblem.TOO_LONG -> R.string.vault_name_too_long
    }

@StringRes
fun FolderProblem.messageRes(): Int =
    when (this) {
        FolderProblem.NOT_FOUND -> R.string.vault_folder_not_found
        FolderProblem.NOT_READABLE -> R.string.vault_folder_not_readable
        FolderProblem.EXISTS -> R.string.vault_folder_exists
        FolderProblem.CREATE_FAILED -> R.string.vault_folder_create_failed
    }

@StringRes
fun ImportProblem.messageRes(): Int =
    when (this) {
        ImportProblem.UNREADABLE -> R.string.vault_import_unreadable
        ImportProblem.NOT_TEXT -> R.string.vault_import_not_text
        ImportProblem.TOO_LARGE -> R.string.vault_import_too_large
    }
