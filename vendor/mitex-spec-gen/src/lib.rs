//! Provides embedded command specifications for MiTeX.

use std::sync::LazyLock;

use mitex_spec::{CommandSpec, CommandSpecRepr};

/// The default command specification.
///
/// See [Reproducing Default Command Specification][repro-default] for more
/// information.
///
/// [repro-default]: https://github.com/mitex-rs/artifacts/blob/main/README.md#default-command-specification-since-v011
// Samar: upstream vkládá archiv rkyv 0.7 (RUSTSEC-2026-0235), který `build.rs` zkopíruje nebo
// vygeneruje přes `typst` v PATH. Tady je jeho obsah převedený beze změny do JSON (serde podoba
// `CommandSpecRepr`) a přečte se při prvním použití. Soubor je součástí crate, chyba by tedy
// znamenala poškozenou kopii; zachytí ji každý test převodu vzorce.
pub static DEFAULT_SPEC: LazyLock<CommandSpec> = LazyLock::new(|| {
    let repr: CommandSpecRepr = serde_json::from_str(include_str!("../assets/default.json"))
        .expect("assets/default.json is a valid command specification");
    CommandSpec::new(repr.commands)
});
