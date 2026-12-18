package io.github.luquas95.samar.ui.common

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import java.io.File

/**
 * Autorita FileProvideru pro otevření příloh v jiné aplikaci. Musí sedět s `android:authorities`
 * v AndroidManifest.xml (`${applicationId}.files`, cesty v `res/xml/vault_file_paths.xml`).
 */
fun filesAuthority(context: Context): String = "${context.packageName}.files"

/**
 * Otevře soubor [absolutePath] v jiné aplikaci (přílohy, dokumenty) přes výběr aplikace s nadpisem
 * [chooserTitle]. Vrátí false, když to nejde (soubor mimo sdílené úložiště, žádná aplikace ho
 * neumí). Používá strom (ui/vault) i editor (ui/editor).
 */
fun openExternally(context: Context, absolutePath: String, chooserTitle: String): Boolean {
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

/**
 * Pošle soubor [file] (export poznámky v `cacheDir/shared/`) jiné aplikaci přes systémové sdílení
 * (`ACTION_SEND`) s typem [mime]. Vrátí false, když soubor nejde sdílet nebo ho žádná aplikace
 * nepřijme. Používá editor (export a sdílení poznámky).
 */
fun shareFile(context: Context, file: File, mime: String, chooserTitle: String): Boolean {
    val uri =
        try {
            FileProvider.getUriForFile(context, filesAuthority(context), file)
        } catch (error: IllegalArgumentException) {
            return false
        }
    val send =
        Intent(Intent.ACTION_SEND)
            .setType(mime)
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    return try {
        context.startActivity(Intent.createChooser(send, chooserTitle).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        true
    } catch (error: ActivityNotFoundException) {
        false
    }
}

/** Složka pro dočasné soubory ke sdílení (`cacheDir/shared/`, sdílí ji FileProvider). */
fun sharedCacheDir(context: Context): File = File(context.cacheDir, "shared").apply { mkdirs() }
