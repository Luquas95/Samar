package io.github.luquas95.samar.sync

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Která hesla synchronizace se ukládají. [prefKey] = klíč v SharedPreferences `sync_secrets`. */
enum class SecretKind(val prefKey: String) {
    /** Heslo k WebDAV (u Nextcloudu heslo aplikace). */
    PASSWORD("password"),

    /** Heslo k šifrování obsahu (`sync.encrypt`). */
    PASSPHRASE("passphrase"),
}

/**
 * Hesla synchronizace. Nikdy se nezapisují do `config.toml` ani jinam v čitelné podobě.
 * Rozhraní kvůli testům; skutečná implementace je [KeystoreSyncSecrets].
 */
interface SyncSecrets {
    /** Uložené heslo, `null` = není uložené nebo nejde rozšifrovat (klíč zmizel). */
    fun read(kind: SecretKind): String?

    /** Uloží heslo; `null` nebo prázdné ho smaže. */
    fun write(kind: SecretKind, value: String?)

    /** Je heslo uložené (bez rozšifrování)? */
    fun has(kind: SecretKind): Boolean
}

/**
 * Zašifrovaný záznam v SharedPreferences: `v1:<iv base64>:<šifrový text base64>`.
 * Čistá logika bez Androidu (testy).
 */
object SecretCodec {
    private const val VERSION = "v1"

    fun encode(iv: ByteArray, cipherText: ByteArray): String {
        val encoder = Base64.getEncoder()
        return "$VERSION:${encoder.encodeToString(iv)}:${encoder.encodeToString(cipherText)}"
    }

    /** Rozloží záznam na (iv, šifrový text); `null` = neplatný nebo neznámá verze. */
    fun decode(stored: String): Pair<ByteArray, ByteArray>? {
        val parts = stored.split(':')
        if (parts.size != 3 || parts[0] != VERSION) return null
        return runCatching {
            val decoder = Base64.getDecoder()
            val iv = decoder.decode(parts[1])
            val text = decoder.decode(parts[2])
            if (iv.isEmpty() || text.isEmpty()) null else iv to text
        }.getOrNull()
    }
}

/**
 * Hesla zašifrovaná klíčem AES-256-GCM v `AndroidKeyStore`. Klíč z úložiště klíčů nejde vyjmout;
 * v SharedPreferences `sync_secrets` je jen šifrový text. Jméno hesla je přidané jako AAD,
 * takže záznamy nejde mezi sebou prohodit.
 */
class KeystoreSyncSecrets(context: Context) : SyncSecrets {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    override fun has(kind: SecretKind): Boolean = prefs.contains(kind.prefKey)

    override fun read(kind: SecretKind): String? {
        val stored = prefs.getString(kind.prefKey, null) ?: return null
        val (iv, text) = SecretCodec.decode(stored) ?: return null
        return try {
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, iv))
            cipher.updateAAD(kind.prefKey.toByteArray(Charsets.UTF_8))
            String(cipher.doFinal(text), Charsets.UTF_8)
        } catch (error: GeneralSecurityException) {
            // Klíč zmizel (smazaná data úložiště klíčů, nová instalace): heslo je potřeba zadat znovu.
            null
        } catch (error: java.io.IOException) {
            // Úložiště klíčů nejde načíst.
            null
        }
    }

    override fun write(kind: SecretKind, value: String?) {
        if (value.isNullOrEmpty()) {
            prefs.edit().remove(kind.prefKey).apply()
            return
        }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(kind.prefKey.toByteArray(Charsets.UTF_8))
        val text = cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        prefs.edit().putString(kind.prefKey, SecretCodec.encode(cipher.iv, text)).apply()
    }

    /** Klíč z `AndroidKeyStore`, při prvním použití se vytvoří. */
    @Synchronized
    private fun key(): SecretKey {
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (store.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec
                .Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(KEY_BITS)
                .setRandomizedEncryptionRequired(true)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val PREFS = "sync_secrets"
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "samar_sync_secrets"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val TAG_BITS = 128
        const val KEY_BITS = 256
    }
}
