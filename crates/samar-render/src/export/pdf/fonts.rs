//! Písma PDF: jen přibalená, aby export dopadl všude stejně a nepotřeboval písma systému.

use std::borrow::Cow;
use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, FontInfoOverride, SourceCache};
use parley::{FontContext, FontFamily, FontFamilyName};

use crate::math::SYMBOL_FONT;

/// Libertinus Serif, písmo textu.
const TEXT: &str = "Samar Text";
/// DejaVu Sans Mono, písmo kódu.
const MONO: &str = "Samar Mono";
/// Matematický řez New Computer Modern pro symboly mimo textová písma.
const SYMBOL: &str = "Samar Symbol";

static FONTS: [(&str, &[u8]); 7] = [
    (
        TEXT,
        include_bytes!("../../../assets/fonts/LibertinusSerif-Regular.otf"),
    ),
    (
        TEXT,
        include_bytes!("../../../assets/fonts/LibertinusSerif-Bold.otf"),
    ),
    (
        TEXT,
        include_bytes!("../../../assets/fonts/LibertinusSerif-Italic.otf"),
    ),
    (
        TEXT,
        include_bytes!("../../../assets/fonts/LibertinusSerif-BoldItalic.otf"),
    ),
    (
        MONO,
        include_bytes!("../../../assets/fonts/DejaVuSansMono.ttf"),
    ),
    (
        MONO,
        include_bytes!("../../../assets/fonts/DejaVuSansMono-Bold.ttf"),
    ),
    (SYMBOL, SYMBOL_FONT),
];

/// Sbírka jen s přibalenými písmy.
pub(super) fn context() -> FontContext {
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: false,
    });
    for (family, data) in FONTS {
        let named = FontInfoOverride {
            family_name: Some(family),
            ..FontInfoOverride::default()
        };
        collection.register_fonts(Blob::new(Arc::new(data)), Some(named));
    }
    FontContext {
        collection,
        source_cache: SourceCache::default(),
    }
}

/// Písma v pořadí, ve kterém se v nich hledá znak. Znak, který nemá žádné z nich (emoji, čínština),
/// se nakreslí jako prázdný rámeček prvního písma; v textu PDF zůstane a jde ho najít i zkopírovat.
pub(super) fn family(mono: bool) -> FontFamily<'static> {
    const fn named(name: &'static str) -> FontFamilyName<'static> {
        FontFamilyName::Named(Cow::Borrowed(name))
    }
    const TEXT_FIRST: &[FontFamilyName<'static>] = &[named(TEXT), named(SYMBOL), named(MONO)];
    const MONO_FIRST: &[FontFamilyName<'static>] = &[named(MONO), named(TEXT), named(SYMBOL)];
    FontFamily::List(Cow::Borrowed(if mono { MONO_FIRST } else { TEXT_FIRST }))
}
