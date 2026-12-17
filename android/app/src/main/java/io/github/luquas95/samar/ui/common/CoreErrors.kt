package io.github.luquas95.samar.ui.common

import androidx.annotation.StringRes
import io.github.luquas95.samar.R
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.SamarException

/**
 * Text chyby jádra pro uživatele. Jádro posílá český text; u chyb, kde pomůže rada (oprávnění,
 * nedokončená funkce), se připojí rada z [hintOf].
 */
@StringRes
fun hintOf(error: SamarException): Int? =
    when (error.code) {
        ErrorCode.PERMISSION_DENIED -> R.string.error_hint_permission
        ErrorCode.NOT_IMPLEMENTED -> R.string.error_hint_not_implemented
        ErrorCode.CHANGED -> R.string.error_hint_changed
        ErrorCode.INVALID_HANDLE -> R.string.error_hint_vault_closed
        else -> null
    }
