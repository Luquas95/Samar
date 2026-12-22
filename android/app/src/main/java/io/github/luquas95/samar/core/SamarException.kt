package io.github.luquas95.samar.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Strojový kód chyby jádra (interní dokument FFI, oddíl „Chyby“; `crates/samar-ffi/src/error.rs`). */
@Serializable
enum class ErrorCode {
    @SerialName("invalid_argument") INVALID_ARGUMENT,
    @SerialName("invalid_handle") INVALID_HANDLE,
    @SerialName("not_found") NOT_FOUND,
    @SerialName("already_exists") ALREADY_EXISTS,
    @SerialName("outside_vault") OUTSIDE_VAULT,

    /** Systém odepřel přístup: chybí oprávnění „Přístup ke všem souborům“. */
    @SerialName("permission_denied") PERMISSION_DENIED,
    @SerialName("io") IO,
    @SerialName("invalid_file") INVALID_FILE,

    /** Soubor se mezitím změnil; obnovit a zkusit znovu. */
    @SerialName("changed") CHANGED,
    @SerialName("index") INDEX,
    @SerialName("config") CONFIG,
    @SerialName("template") TEMPLATE,
    @SerialName("sync") SYNC,
    @SerialName("render") RENDER,

    /** Funkce jádra zatím nemá tělo (rozpracovaná verze). */
    @SerialName("not_implemented") NOT_IMPLEMENTED,
    @SerialName("panic") PANIC,
    @SerialName("internal") INTERNAL,

    /** Kód, který tato verze aplikace nezná (novější jádro). */
    UNKNOWN,
}

/** Zpráva výjimky z Rustu: `{"code":"not_found","message":"…"}`. */
@Serializable
internal data class ErrorPayload(
    val code: ErrorCode = ErrorCode.UNKNOWN,
    val message: String = "",
)

/**
 * Chyba jádra. [message] je český text pro uživatele, [code] říká, co s ní dělat.
 *
 * Rust ji vyhazuje přes JNI `ThrowNew` konstruktorem s jedním `String` (JSON [ErrorPayload]);
 * pravidlo v `proguard-rules.pro` ho chrání před odstraněním.
 */
class SamarException(
    val code: ErrorCode,
    message: String,
    cause: Throwable? = null,
) : Exception(message, cause) {
    /** Konstruktor pro JNI: [encoded] je JSON `{"code","message"}`. */
    constructor(encoded: String) : this(decode(encoded))

    private constructor(payload: ErrorPayload) : this(payload.code, payload.message)

    private companion object {
        fun decode(encoded: String): ErrorPayload =
            runCatching { CoreJson.decodeFromString(ErrorPayload.serializer(), encoded) }
                .getOrElse { ErrorPayload(ErrorCode.INTERNAL, encoded) }
    }
}
