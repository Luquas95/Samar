# JNI: jádro v Rustu (libsamar_ffi.so) hledá nativní metody a výjimku podle jména.
-keep class io.github.luquas95.samar.core.SamarCore { native <methods>; }
# `SamarException(String)` volá Rust přes ThrowNew.
-keep class io.github.luquas95.samar.core.SamarException { <init>(java.lang.String); }
