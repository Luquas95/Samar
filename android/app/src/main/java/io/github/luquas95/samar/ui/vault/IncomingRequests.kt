package io.github.luquas95.samar.ui.vault

import android.content.ActivityNotFoundException
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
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

/** Autorita FileProvideru pro otevření příloh v jiné aplikaci (viz požadavek na manifest). */
internal fun filesAuthority(context: Context): String = "${context.packageName}.files"

/**
 * Otevře soubor [absolutePath] v jiné aplikaci (přílohy, dokumenty). Vrátí false, když to nejde
 * (chybí FileProvider, žádná aplikace soubor neumí).
 */
internal fun openExternally(context: Context, absolutePath: String, chooserTitle: String): Boolean {
    val file = File(absolutePath)
    val uri =
        try {
            FileProvider.getUriForFile(context, filesAuthority(context), file)
        } catch (error: IllegalArgumentException) {
            return false
        }
    val extension = file.extension.lowercase()
    val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "*/*"
    val view =
        Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    return try {
        context.startActivity(Intent.createChooser(view, chooserTitle).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        true
    } catch (error: ActivityNotFoundException) {
        false
    }
}
