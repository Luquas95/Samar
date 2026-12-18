package io.github.luquas95.samar.ui.vault

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import io.github.luquas95.samar.IncomingIntent
import java.io.File
import java.io.IOException

/**
 * Převod příchozího intentu ([IncomingIntent]) na [IncomingRequest] bez typů Androidu.
 * `file://` a `content://` sdíleného úložiště se převedou na skutečnou cestu (soubor ve vaultu
 * se otevře přímo); ostatní `content://` se zkopírují.
 */
internal fun IncomingIntent.toRequest(storageRoot: String): IncomingRequest =
    when (this) {
        is IncomingIntent.SharedText -> IncomingRequest.ShareText(text, subject)
        is IncomingIntent.OpenFile -> uri.toRequest(storageRoot)
    }

private fun Uri.toRequest(storageRoot: String): IncomingRequest {
    when (scheme) {
        ContentResolver.SCHEME_FILE, null -> {
            val filePath = path
            if (filePath != null) return IncomingRequest.OpenPath(canonical(filePath))
        }
        ContentResolver.SCHEME_CONTENT -> {
            val documentId = runCatching { DocumentsContract.getDocumentId(this) }.getOrNull()
            val direct = VaultPaths.storagePathOf(authority, documentId, path, storageRoot)
            if (direct != null && File(direct).canRead()) return IncomingRequest.OpenPath(canonical(direct))
        }
    }
    return IncomingRequest.ImportContent(toString())
}

private fun canonical(path: String): String =
    try {
        File(path).canonicalPath
    } catch (error: IOException) {
        path
    }
