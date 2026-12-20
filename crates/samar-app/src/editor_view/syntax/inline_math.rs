//! Inline vzorce `$…$` v Live Preview a ve čtení (ADR 0033).
//!
//! Vzorec se nedá vložit do textu, který sází cosmic-text, proto se použije stejný trik jako
//! u tabulek a zaškrtávátek úkolů: zdroj `$…$` zůstane v sazbě, ale zprůhlední a každý znak
//! dostane mezeru (`letter_spacing`), která srovná jeho šířku na šířku vysázeného vzorce.
//! Obrázek se pak kreslí přes pozice glyfů (`EditorState::inline_math_decorations`). Řádek
//! s kurzorem ukazuje zdroj. Vzorec, který se nevysází nebo se zalomí přes dva řádky, zůstane
//! jako zdroj.
//!
//! Stejně se kreslí obrázek uprostřed řádku s dalším textem (`text ![[obr.png]] text`, UX-08):
//! zdroj zprůhlední, srovná se na šířku obrázku a řádek se zvýší na jeho výšku. Obrázek, který
//! tvoří celý řádek, kreslí `EditorState::image_rects` místo řádku. Obrázek v buňce vykreslené
//! tabulky se srovná dřív než sloupce (`align_table`), aby sloupec znal jeho šířku.

use std::ops::Range;

use iced::advanced::graphics::text::cosmic_text::{Buffer, FontSystem};
use samar_md::MATH_LANGUAGE;
use samar_render::math::measure;

use super::{Env, LINE_HEIGHT_FACTOR, Styler, math_style};
use crate::editor_view::images::{self, LoadedImage};

/// Obrázek v buňce tabulky je nejvýš tak široký jako tato část editoru…
const TABLE_IMAGE_WIDTH: f32 = 0.4;
/// …a nejvýš tak vysoký jako tolik velikostí písma (`display_size` bere 80 % výšky pohledu).
const TABLE_IMAGE_HEIGHT: f32 = 12.0;

/// Vykreslený inline vzorec: kde je ve zdroji řádku a jak je velký.
#[derive(Debug, Clone)]
pub(crate) struct InlineMath {
    /// Rozsah včetně obou `$` (u obrázku celý zápis `![[…]]`, `![…](…)`).
    pub range: Range<usize>,
    pub body: InlineBody,
    /// Rozměry vysázeného vzorce v bodech.
    pub width: f32,
    pub height: f32,
    /// Mezera za každým znakem zdroje (em, může být záporná), kterou se jeho šířka srovná
    /// na šířku vzorce.
    pub spacing: f32,
}

/// Co se kreslí přes skrytý zdroj.
#[derive(Debug, Clone)]
pub(crate) enum InlineBody {
    /// Vzorec v LaTeXu.
    Math(String),
    /// Obrázek z vaultu nebo z internetu.
    Image(LoadedImage),
}

/// Co sazba řádku potřebuje vědět o skrytém zdroji vzorce.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct MathHide {
    pub range: Range<usize>,
    pub spacing: f32,
    /// Výška řádku, aby se vzorec vešel.
    pub height: f32,
}

impl Styler {
    /// Vykreslené inline vzorce řádku.
    pub(crate) fn inline_math(&self, line: usize) -> &[InlineMath] {
        self.inline_math.get(&line).map_or(&[], Vec::as_slice)
    }

    pub(super) fn math_hides(&self, line: usize) -> Vec<MathHide> {
        // Řádek s kurzorem ukazuje zdroj, i než se přeměří.
        if self.is_active(line) {
            return Vec::new();
        }
        self.inline_math(line)
            .iter()
            .map(|math| MathHide {
                range: math.range.clone(),
                spacing: math.spacing,
                height: math.height,
            })
            .collect()
    }

    /// Řádek se má znovu změřit (změnil se text, režim, kurzor nebo šířka editoru).
    pub(super) fn mark_math(&self, line: usize) {
        self.math_pending.borrow_mut().insert(line);
    }

    /// Řádek vykreslené tabulky: jeho obrázky zarovnává tabulka (`align_table`), protože šířka
    /// obrázku mění šířku sloupce.
    pub(super) fn is_table_row(&self, line: usize) -> bool {
        !self.tables_off
            && self
                .marks
                .get(line)
                .is_some_and(|marks| marks.table.is_some())
    }

    /// Řádek má ukazovat vykreslené vzorce a obrázky, ne zdroj. V tabulce jen obrázky.
    fn shows_math(&self, buffer: &Buffer, env: &Env, line: usize) -> bool {
        let table = self.is_table_row(line);
        self.rendered(line)
            && line < buffer.lines.len()
            && self.marks.get(line).is_some_and(|marks| {
                let math = !table && env.blocks.contains(MATH_LANGUAGE) && !marks.math.is_empty();
                let images = env.images.is_some() && !marks.images.is_empty();
                // Řádek se vzorci tabulky (`<!-- TBLFM: … $2*$3 -->`) je skrytý, `$` v něm
                // nejsou matematika (#213).
                (math || images) && marks.block.is_none() && !marks.table_formula
            })
    }

    /// Změří a zarovná inline vzorce řádků, které se od posledního volání změnily. Vrací `true`,
    /// když se změnila sazba.
    pub fn align_math(&mut self, buffer: &mut Buffer, fs: &mut FontSystem, env: &Env) -> bool {
        let pending = std::mem::take(&mut *self.math_pending.borrow_mut());
        if self.colors.is_none() {
            return false;
        }
        let mut changed = false;
        for line in pending {
            // Řádky tabulek zarovnala tabulka, i s obrázky v buňkách.
            if self.is_table_row(line) {
                continue;
            }
            changed |= self.align_math_line(buffer, fs, env, line);
        }
        // Řádky se při zarovnání samy zapsaly mezi čekající.
        self.math_pending.borrow_mut().clear();
        changed
    }

    pub(super) fn align_math_line(
        &mut self,
        buffer: &mut Buffer,
        fs: &mut FontSystem,
        env: &Env,
        line: usize,
    ) -> bool {
        let had = self.inline_math.remove(&line).is_some();
        let mut spans: Vec<InlineMath> = if self.shows_math(buffer, env, line) {
            let text_height = env.size * LINE_HEIGHT_FACTOR;
            let marks = &self.marks[line];
            // `$` uvnitř komentáře (`%% … %%`, `<!-- … -->`) nejsou matematika.
            let in_comment = |range: &Range<usize>| {
                marks.segments.iter().any(|segment| {
                    segment.style.class == samar_md::Class::Comment
                        && segment.range.start <= range.start
                        && range.end <= segment.range.end
                })
            };
            let table = self.is_table_row(line);
            // Obrázek v buňce tabulky je menší, aby tabulka zůstala čitelná.
            let view = if table {
                iced::Size::new(
                    env.view.width * TABLE_IMAGE_WIDTH,
                    TABLE_IMAGE_HEIGHT * env.size,
                )
            } else {
                env.view
            };
            let maths = marks
                .math
                .iter()
                .filter(|_| !table && env.blocks.contains(MATH_LANGUAGE))
                .filter(|math| !in_comment(&math.range))
                .filter_map(|math| {
                    let (width, height) =
                        measure(&math.latex, math_style(false, text_height, [255; 3]))?;
                    Some(InlineMath {
                        range: math.range.clone(),
                        body: InlineBody::Math(math.latex.clone()),
                        width,
                        height,
                        spacing: 0.0,
                    })
                });
            let pictures = marks
                .images
                .iter()
                .filter(|image| !in_comment(&image.range))
                .filter_map(|image| {
                    let loaded = env.images.as_ref()?.get(&image.embed.target)?;
                    let size = images::display_size(&image.embed, &loaded, view);
                    Some(InlineMath {
                        range: image.range.clone(),
                        body: InlineBody::Image(loaded),
                        width: size.width,
                        height: size.height,
                        spacing: 0.0,
                    })
                });
            let mut spans: Vec<InlineMath> = maths.chain(pictures).collect();
            spans.sort_by_key(|span| span.range.start);
            spans
        } else {
            Vec::new()
        };
        if spans.is_empty() {
            if had {
                self.apply(buffer, env, line);
            }
            return had;
        }
        // 1. Sazba se zdrojem a změření jeho šířky.
        self.apply(buffer, env, line);
        let Some(layout) = buffer.line_layout(fs, line) else {
            return had;
        };
        for span in &mut spans {
            let glyphs: Vec<f32> = layout
                .iter()
                .flat_map(|visual| visual.glyphs.iter())
                .filter(|g| g.start >= span.range.start && g.end <= span.range.end)
                .map(|g| g.w)
                .collect();
            // Rozdíl šířek se rozdělí mezi všechny znaky zdroje, aby jejich pozice zůstaly
            // souvislé zleva doprava (mezera jen za prvním by je poslala před něj).
            let natural: f32 = glyphs.iter().sum();
            span.spacing = if glyphs.is_empty() {
                0.0
            } else {
                (span.width - natural) / (glyphs.len() as f32 * env.size)
            };
        }
        // 2. Zdroj se skryje a mezera doplní šířku.
        self.inline_math.insert(line, spans);
        self.apply(buffer, env, line);
        // 3. Vzorec, který se zalomil přes dva řádky, se nedá nakreslit: zůstane zdrojem.
        let broken: Vec<Range<usize>> = {
            let Some(layout) = buffer.line_layout(fs, line) else {
                return true;
            };
            self.inline_math(line)
                .iter()
                .filter(|span| {
                    layout
                        .iter()
                        .filter(|visual| {
                            visual
                                .glyphs
                                .iter()
                                .any(|g| g.start >= span.range.start && g.end <= span.range.end)
                        })
                        .count()
                        != 1
                })
                .map(|span| span.range.clone())
                .collect()
        };
        if !broken.is_empty() {
            if let Some(spans) = self.inline_math.get_mut(&line) {
                spans.retain(|span| !broken.contains(&span.range));
                if spans.is_empty() {
                    self.inline_math.remove(&line);
                }
            }
            self.apply(buffer, env, line);
        }
        true
    }
}
