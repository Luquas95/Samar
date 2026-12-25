//! Matematika: vzorec v LaTeXu rozebere a rozloží RaTeX (míry a písma KaTeXu), obrysy vykreslí
//! `tiny-skia` do obrázku.
//!
//! Výstup je RGBA s průhledným pozadím. Barva písma se předává zvlášť, aby vzorec ladil s tématem;
//! barvy zadané ve vzorci (`\color`, `\textcolor`, `\colorbox`) mají přednost. Písma jsou
//! vestavěná, aplikace nepotřebuje žádné systémové písmo ani síť (ADR 0033).

mod colors;
mod draw;
mod fonts;
mod source;

use std::collections::HashMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, OnceLock};

use ratex_layout::{
    FallbackGlyphMetrics, LayoutOptions, layout_with_fallback_metrics, to_display_list,
    validate_layout,
};
use ratex_types::color::Color;
use ratex_types::display_item::DisplayList;
use ratex_types::math_style::MathStyle as TexStyle;

use draw::Drawing;
pub(crate) use draw::{GlyphAt, Shape};
/// Písmo se symboly, které v textových písmech nejsou (export do PDF).
pub(crate) use fonts::REGULAR as SYMBOL_FONT;

/// Nejdelší vzorec ve znacích. Čas sazby roste s délkou a sází se i při měření řádku,
/// takže omylem neuzavřené `$$` před dlouhým textem by editor zdrželo.
const MAX_LENGTH: usize = 5_000;

/// Chyba sazby vzorce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathError(pub String);

impl MathError {
    fn missing_glyph(ch: char) -> Self {
        if ch >= ratex_layout::samar::VLINE {
            return Self(r"\vline, \intertext nebo @{} je na nečekaném místě tabulky".to_owned());
        }
        Self(format!(
            "písma vzorců nemají znak „{ch}“ (U+{:04X})",
            u32::from(ch)
        ))
    }
}

impl fmt::Display for MathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MathError {}

/// Vysázený vzorec: nepředmultiplikované RGBA pixely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Jak vzorec vysázet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MathStyle {
    /// Blokový vzorec (`$$…$$`) je větší a vystředěný, inline se přizpůsobí řádku.
    pub display: bool,
    /// Velikost písma v bodech obrazovky.
    pub size: f32,
    /// Barva písma jako RGB.
    pub color: [u8; 3],
}

/// Rozloží vzorec; rozměry a souřadnice výsledku jsou v em.
fn display_list(latex: &str, style: MathStyle) -> Result<DisplayList, MathError> {
    if latex.chars().count() > MAX_LENGTH {
        return Err(MathError(format!("vzorec je delší než {MAX_LENGTH} znaků")));
    }
    #[cfg(test)]
    assert!(!latex.contains(tests::PANIC), "zkušební panika");
    let source = source::prepare(latex)?;
    let nodes = ratex_parser::parse(&source)
        .map_err(|error| MathError(fonts::readable(&error.to_string())))?;
    // Znaky, které písma KaTeXu nemají, se měří v záložním písmu, jímž se i nakreslí.
    let metrics: HashMap<char, FallbackGlyphMetrics> = source
        .chars()
        .filter(|ch| !ch.is_ascii())
        .filter_map(|ch| Some((ch, fonts::fallback(ch)?.metrics())))
        .collect();
    let [r, g, b] = style.color.map(|channel| f32::from(channel) / 255.0);
    let options = LayoutOptions {
        style: if style.display {
            TexStyle::Display
        } else {
            TexStyle::Text
        },
        color: Color::rgb(r, g, b),
        ..LayoutOptions::default()
    };
    let tree = layout_with_fallback_metrics(&nodes, &options, Arc::new(metrics));
    validate_layout(&tree).map_err(MathError)?;
    Ok(to_display_list(&tree))
}

/// Spustí sazbu tak, aby ji panika v knihovně neshodila i s aplikací: je z ní obyčejná chyba.
fn guarded<T>(work: impl FnOnce() -> Result<T, MathError>) -> Result<T, MathError> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(MathError("sazba vzorce selhala".to_owned())))
}

/// Vysází vzorec do obrysů v bodech.
fn typeset(latex: &str, style: MathStyle) -> Result<Drawing, MathError> {
    Drawing::new(&display_list(latex, style)?, style.size)
}

/// Vysázený vzorec pro PDF: obrysy v bodech, osa y míří dolů a počátek je vlevo nahoře.
#[derive(Debug)]
pub(crate) struct Formula {
    pub(crate) shapes: Vec<Shape>,
    pub(crate) width: f32,
    /// Vzdálenost účaří od horního okraje.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
}

/// Vysází vzorec do obrysů pro PDF.
pub(crate) fn formula(latex: &str, style: MathStyle) -> Result<Formula, MathError> {
    guarded(|| {
        let list = display_list(latex, style)?;
        let shapes = Drawing::new(&list, style.size)?.shapes;
        let pt = |em: f64| (em as f32 * style.size).max(0.0);
        Ok(Formula {
            shapes,
            width: pt(list.width),
            ascent: pt(list.height),
            descent: pt(list.depth),
        })
    })
}

type MeasureKey = (String, bool, u32);
type MeasureCache = Mutex<HashMap<MeasureKey, Option<(f32, f32)>>>;

/// Velikost vzorce v bodech (šířka, výška) bez vykreslení; výsledek se pamatuje, protože výšku
/// řádku s vzorcem potřebuje sazba při každém přepočtu. `None`, když se vzorec nedá vysázet.
pub fn measure(latex: &str, style: MathStyle) -> Option<(f32, f32)> {
    static CACHE: OnceLock<MeasureCache> = OnceLock::new();
    let key = (latex.to_owned(), style.display, style.size.to_bits());
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(known) = cache.lock().ok().and_then(|cache| cache.get(&key).copied()) {
        return known;
    }
    let size = guarded(|| typeset(latex, style))
        .ok()
        .map(|drawing| (drawing.width, drawing.height));
    if let Ok(mut cache) = cache.lock() {
        if cache.len() >= 512 {
            cache.clear();
        }
        cache.insert(key, size);
    }
    size
}

/// Vysází vzorec v LaTeXu a vykreslí ho do obrázku. `scale` je počet pixelů na bod (HiDPI).
pub fn render_math(latex: &str, style: MathStyle, scale: f32) -> Result<MathImage, MathError> {
    guarded(|| {
        let pixmap = typeset(latex, style)?.raster(scale.max(0.5))?;
        Ok(MathImage {
            width: pixmap.width(),
            height: pixmap.height(),
            rgba: unpremultiply(pixmap.data()),
        })
    })
}

/// Vysází vzorec a vrátí PNG s rozměry v bodech (pro export do HTML).
pub fn render_math_png(
    latex: &str,
    style: MathStyle,
    scale: f32,
) -> Result<(Vec<u8>, f32, f32), MathError> {
    guarded(|| {
        let drawing = typeset(latex, style)?;
        let png = drawing
            .raster(scale.max(0.5))?
            .encode_png()
            .map_err(|error| MathError(error.to_string()))?;
        Ok((png, drawing.width, drawing.height))
    })
}

/// tiny-skia drží předmultiplikované barvy, obrázek v aplikaci čeká nepředmultiplikované.
fn unpremultiply(data: &[u8]) -> Vec<u8> {
    data.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|px| {
            let a = u16::from(px[3]);
            if a == 0 || a == 255 {
                [px[0], px[1], px[2], px[3]]
            } else {
                let un = |c: u8| ((u16::from(c) * 255 + a / 2) / a).min(255) as u8;
                [un(px[0]), un(px[1]), un(px[2]), px[3]]
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use ratex_types::display_item::DisplayItem;
    use ratex_types::path_command::PathCommand;

    use super::*;

    /// Vzorec, na kterém sazba v testech zpanikaří, jako by selhala knihovna.
    pub(crate) const PANIC: &str = r"\zkusebniPanika";

    const STYLE: MathStyle = MathStyle {
        display: true,
        size: 16.0,
        color: [0, 170, 0],
    };

    fn has_ink(image: &MathImage) -> bool {
        image.rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0)
    }

    /// Vysází vzorec stejnou cestou jako aplikace: sazba a vykreslení.
    fn outcome(latex: &str) -> Result<(), String> {
        let image = render_math(latex, STYLE, 1.0).map_err(|error| error.0)?;
        has_ink(&image)
            .then_some(())
            .ok_or_else(|| "prázdný obrázek".to_owned())
    }

    /// Vzorce, které se musí vysázet.
    pub(crate) const WORKING: &[&str] = &[
        r"\frac{a}{b}",
        r"x^2 + a_{i,j}^{n+1}",
        r"\sum_{i=1}^{n} i^2",
        r"\int_0^\infty e^{-x^2} \, dx",
        r"\sum\limits_{k} a_k",
        r"\lim_{x \to 0} \frac{\sin x}{x}",
        r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
        r"\begin{bmatrix} 1 & 0 \\ 0 & 1 \end{bmatrix}",
        r"\begin{vmatrix} a & b \\ c & d \end{vmatrix}",
        r"\begin{cases} x & x > 0 \\ 0 & x \leq 0 \end{cases}",
        r"\begin{aligned} a &= b + c \\ &= d \end{aligned}",
        r"\begin{align*} a &= b \\ c &= d \end{align*}",
        r"\left( \frac{a}{b} \right)",
        r"\left\| x \right\|",
        r"\alpha \beta \gamma \Gamma \Omega \varphi",
        r"\mathbb{R} \mathcal{F} \mathfrak{g} \mathbf{x} \mathrm{d}",
        r"\sqrt[3]{x} + \sqrt{y}",
        r"\binom{n}{k}",
        r"\overline{AB}",
        r"\vec{v} \cdot \hat{x}",
        r"a \not= b",
        r"x \not\in C",
        r"\lvert x \rvert",
        r"\lVert x \rVert",
        r"\color{red} x",
        r"{\color{red} x} + y",
        r"\overbrace{a+b}^{n}",
        r"\underbrace{a+b}_{n}",
        r"\cancel{x}",
        r"\newcommand{\R}{\mathbb{R}} x \in \R",
        r"\begin{equation} a = b \end{equation}",
        r"\begin{align} a &= b \\ c &= d \end{align}",
        r"\begin{gather} a \\ b \end{gather}",
        r"\begin{split} a &= b \\ &= c \end{split}",
        r"\iint \oint \prod \dots \cdots \vdots \ddots",
        r"\displaystyle \sum_{i} i",
        r"\overrightarrow{CD}",
        r"f\left(x\right)' + f''",
        r#"50\% \$ \& \#"#,
        r"\widetilde{abc} \widehat{abc}",
        r"a \choose b",
        r#"\color{#ff0000} x"#,
        r"\mathbf{A}^{-1} \mathbf{b}",
        r"\label{eq:1} x = y",
        r"\textcolor{red}{x}",
        r"\text{jinak}",
        r"x \text{ je číslo}",
        r"\begin{cases} x & x > 0 \\ 0 & \text{jinak} \end{cases}",
        r"\partial f",
        r"\frac{\partial f}{\partial x}",
        r"A \cap B \cup C",
        r"\langle x, y \rangle",
        r"a \otimes b",
        r"a \oplus b",
        r"\hbar \omega",
        r"\mathscr{L}",
        r"\begin{gather*} a \\ b \end{gather*}",
        r"\operatorname{rank} A",
        r"\operatorname*{argmax}_x f",
        r"\boxed{x}",
        r"\bf x",
        r"{\rm d}x",
        r"\overset{a}{b}",
        r"\underset{c}{d}",
        r"\stackrel{!}{=}",
        r"\dfrac{a}{b}",
        r"\tfrac{a}{b}",
        r"\cfrac{a}{b}",
        r"\dbinom{n}{k}",
        r"\xrightarrow{f}",
        r"\smash{x} y",
        r"\substack{a \\ b}",
        r"\textbf{ab} \textit{c}",
        r"\big( x \big)",
        r"\Big| x \Big|",
        r"\pmod{n}",
        r"\tag{1} x",
        r"\begin{smallmatrix} a & b \\ c & d \end{smallmatrix}",
        r"\textstyle \sum_{i} i",
        r"\langle\psi|\phi\rangle",
        r"\braket{x}",
        r"\set{x}",
        r"\phantom{x} y",
        r"a \; b \quad c \! d",
        r"\color{blue}{x} + y",
        r"\textcolor[rgb]{1,0,0}{x}",
        r"\colorbox{yellow}{x}",
        r"a \smash{x} b",
        r"\color{blue}{x+y} = \frac{a}{b} + 1",
        r"\sum_{\substack{i<n \\ j<m}} a_{ij}",
        r"\text{pro každé } x \in A",
        r"\begin{array}{cc} a & b \\ c & d \end{array}",
        r"\begin{array}{c|c} a & b \\ \hline c & d \end{array}",
        r"\mathring{A}",
        r"\hspace{1cm} x",
        // Prostředí a předpis sloupců `array`.
        r"\sum_{\begin{subarray}{l} i<n \\ j<m \end{subarray}} a_{ij}",
        r"\begin{array}{c@{}c} a & b \end{array}",
        r"\begin{array}{r@{\,=\,}l} \hline a & b \\ c & d \\ \hline \end{array}",
        r"\begin{array}[t]{|*{2}{c|}p{2cm}!{:}r} a & b & c & d \end{array}",
        r"\begin{pmatrix} a & \vline & b \\ c & \vline & d \end{pmatrix}",
        r"\begin{multline} a \\ b \end{multline}",
        r"\begin{multline*} a + b \\ + c \\ + d \end{multline*}",
        r"\begin{eqnarray} a &=& b \end{eqnarray}",
        r"\begin{eqnarray*} a &=& b \\ &=& c \end{eqnarray*}",
        r"\begin{flalign} a &= b \end{flalign}",
        r"\begin{align} a &= b \\ \intertext{protože} c &= d \end{align}",
        // Mezery a posuny.
        r"a \hspace*{1cm} b",
        r"a \vspace{1cm} b",
        r"a \raisebox{2pt}{b} c",
        r"\hphantom{abc} x",
        r"\vphantom{\frac{a}{b}} x",
        r"\sum_{\mathclap{1 \le i \le n}} x_i",
        // Třídy symbolů.
        r"a \mathbin{X} b \mathrel{X} c \mathop{X} d \mathord{+} e",
        r"\mathopen{X} a \mathclose{X} b \mathinner{X} c \mathpunct{X} d",
        // Akcenty a škrty.
        r"\sout{abc} \underbar{abc} \overgroup{abc} \undergroup{abc}",
        r"\overleftrightarrow{AB} \underleftrightarrow{AB}",
        r"\varGamma \varDelta \varTheta \varLambda \varXi \varPi \varSigma \varUpsilon \varPhi \varPsi \varOmega",
        // Funkce.
        r"\argmax_x f \argmin_x f \injlim_n A_n \projlim_n A_n",
        r"\varinjlim \varprojlim \varliminf \varlimsup",
        r"\tg x \cotg x \arctg x \arcctg x \arccotg x \sh x \ch x \th x",
        r"\sgn x \rank A \tr A \arsinh x \sech x",
        // Ostatní.
        r"a \atop b",
        r"a \brace b",
        r"a \brack b",
        r"\TeX \LaTeX",
        r"a \nleqslant b \ngeqslant c \nsubseteq d \nRightarrow e \nexists f",
        r"a \dashrightarrow b \dashleftarrow c",
        r"a \xhookrightarrow{f} b \xhookleftarrow{g} c",
        r"\fcolorbox{red}{yellow}{$x^2$}",
        // Vlastní příkazy.
        r"\newcommand{\f}[2][z]{#1+#2} \f{x} \f[a]{x}",
        r"\DeclareMathOperator{\tr}{tr} \tr A",
        r"\DeclareMathOperator*{\esssup}{ess\,sup} \esssup_x f",
    ];

    /// Vzorce, které se zatím nevysází.
    const BROKEN: &[&str] = &[
        r"__\limits",
        // Vložený kód před sloupcem a za ním (`>{…}`, `<{…}`).
        r"\begin{array}{>{\bf}c} a \end{array}",
        // Sloučené buňky a čára přes část řádku.
        r"\begin{array}{cc} \multicolumn{2}{c}{ab} \end{array}",
        r"\begin{array}{cc} a & b \\ \cline{1-1} c & d \end{array}",
        // Čára spolu s jiným obsahem buňky a mimo tabulku.
        r"\begin{matrix} a \vline b \end{matrix}",
        r"a \vline b",
        // Míchání barev z `xcolor`.
        r"\textcolor{red!50}{x}",
    ];

    #[test]
    fn common_formulas_render() {
        let failed: Vec<_> = WORKING
            .iter()
            .filter_map(|latex| Some((latex, outcome(latex).err()?)))
            .collect();
        assert!(failed.is_empty(), "nevysází se: {failed:#?}");
    }

    #[test]
    fn known_gaps_are_still_gaps() {
        // Vzorec, který se začal sázet, patří do `WORKING`.
        let fixed: Vec<_> = BROKEN.iter().filter(|l| outcome(l).is_ok()).collect();
        assert!(fixed.is_empty(), "už se vysází: {fixed:#?}");
    }

    /// Všechny soubory `.md` ve složce i podsložkách.
    fn notes(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("složka vaultu") {
            let path = entry.expect("položka vaultu").path();
            if path.is_dir() {
                notes(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                out.push(path);
            }
        }
    }

    #[test]
    fn renders_every_formula_from_the_fixture_vault() {
        use pulldown_cmark::{Event, Options, Parser};

        let vault = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
        let mut files = Vec::new();
        notes(&vault, &mut files);
        let mut count = 0;
        for file in files {
            let text = std::fs::read_to_string(&file).expect("poznámka");
            for event in Parser::new_ext(&text, Options::ENABLE_MATH) {
                let (Event::InlineMath(latex) | Event::DisplayMath(latex)) = event else {
                    continue;
                };
                count += 1;
                if let Err(error) = outcome(&latex) {
                    panic!("{}: {latex}: {error}", file.display());
                }
            }
        }
        assert!(count >= 5, "ve vaultu je jen {count} vzorců");
    }

    #[test]
    fn pixels_use_the_requested_color_and_transparent_background() {
        let image = render_math("x", STYLE, 4.0).expect("vzorec");
        assert_eq!(image.rgba[3], 0, "roh je průhledný");
        let strongest = image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .max_by_key(|px| px[3])
            .expect("pixely");
        assert!(strongest[3] > 200, "písmo je dost husté");
        let [r, g, b] = [strongest[0], strongest[1], strongest[2]];
        assert!(r < 20 && b < 20 && g > 150, "barva písma: {r} {g} {b}");
    }

    #[test]
    fn inline_fraction_is_not_cut_off_below_the_baseline() {
        let style = MathStyle {
            display: false,
            ..STYLE
        };
        let image = render_math("\\frac{a}{b}", style, 2.0).unwrap();
        let width = image.width as usize;
        let alpha = |row: usize| {
            (0..width)
                .map(|x| image.rgba[(row * width + x) * 4 + 3])
                .max()
        };
        let height = image.height as usize;
        // Okraj 2 pt (4 px) dole zůstane prázdný, jmenovatel do něj nesahá.
        assert_eq!(alpha(height - 1), Some(0));
        assert_eq!(alpha(height - 2), Some(0));
        assert!((0..height).any(|row| alpha(row).unwrap_or(0) > 0));
    }

    #[test]
    fn larger_scale_gives_a_larger_image_and_display_is_taller_than_inline() {
        let small = render_math(r"\frac{a}{b}", STYLE, 1.0).expect("vzorec");
        let big = render_math(r"\frac{a}{b}", STYLE, 3.0).expect("vzorec");
        assert!(big.width > small.width && big.height > small.height);
        let inline = render_math(
            r"\frac{a}{b}",
            MathStyle {
                display: false,
                ..STYLE
            },
            1.0,
        )
        .expect("vzorec");
        assert!(inline.height < small.height);
    }

    #[test]
    fn measure_matches_the_rendered_size_and_is_cached() {
        let (w, h) = measure(r"\frac{a}{b}", STYLE).expect("rozměr");
        let image = render_math(r"\frac{a}{b}", STYLE, 1.0).expect("vzorec");
        assert!((w - image.width as f32).abs() <= 1.0 && (h - image.height as f32).abs() <= 1.0);
        assert_eq!(measure(r"\frac{a}{b}", STYLE), Some((w, h)));
    }

    /// Rozložený vzorec v řádku (míry v em).
    fn layout(latex: &str) -> DisplayList {
        let style = MathStyle {
            display: false,
            ..STYLE
        };
        display_list(latex, style).unwrap_or_else(|error| panic!("{latex}: {error}"))
    }

    /// Znaky vzorce, jak je napsal uživatel, a jejich vodorovná poloha.
    fn glyphs(latex: &str) -> Vec<(char, f64)> {
        let glyph = |item: &DisplayItem| match item {
            DisplayItem::GlyphPath { x, char_code, .. } => {
                Some((fonts::original(char::from_u32(*char_code)?), *x))
            }
            _ => None,
        };
        layout(latex).items.iter().filter_map(glyph).collect()
    }

    fn image(latex: &str) -> MathImage {
        render_math(latex, STYLE, 2.0).unwrap_or_else(|error| panic!("{latex}: {error}"))
    }

    fn assert_same_image(latex: &str, expected: &str) {
        assert!(image(latex) == image(expected), "{latex} ≠ {expected}");
    }

    /// Je v obrázku sytý pixel, který vyhovuje podmínce na barvu?
    fn has_color(image: &MathImage, test: impl Fn(u8, u8, u8) -> bool) -> bool {
        let pixels = image.rgba.as_chunks::<4>().0;
        pixels
            .iter()
            .any(|px| px[3] > 250 && test(px[0], px[1], px[2]))
    }

    #[test]
    fn explicit_colors_are_kept_and_the_rest_has_the_theme_color() {
        let red = |r: u8, g: u8, b: u8| r > 230 && g < 20 && b < 20;
        let yellow = |r: u8, g: u8, b: u8| r > 230 && g > 230 && b < 20;
        let theme = |r: u8, g: u8, b: u8| r < 20 && (150..190).contains(&g) && b < 20;
        for latex in [
            r"\color{red} x",
            r"\textcolor{red}{x}",
            r"\color{#ff0000} x",
            r"\textcolor[rgb]{1,0,0}{x}",
        ] {
            let image = image(latex);
            assert!(has_color(&image, red), "{latex}");
            assert!(!has_color(&image, theme), "{latex}");
        }
        let mixed = image(r"\textcolor{red}{x} + y");
        assert!(has_color(&mixed, red) && has_color(&mixed, theme));
        let boxed = image(r"\colorbox{yellow}{x} + y");
        assert!(has_color(&boxed, yellow) && has_color(&boxed, theme));
    }

    #[test]
    fn formulas_without_colors_use_only_the_theme_color() {
        // RaTeX má výchozí barvu černou, na tmavém tématu by nebyla vidět.
        for latex in WORKING.iter().filter(|latex| !latex.contains("color")) {
            let image = image(latex);
            assert!(!has_color(&image, |_, g, _| g < 150), "{latex}");
        }
    }

    #[test]
    fn color_keeps_the_layout_of_the_formula() {
        let plain = measure(r"x + \frac{a}{b}", STYLE);
        for latex in [
            r"\color{red} x + \frac{a}{b}",
            r"\textcolor{red}{x + \frac{a}{b}}",
        ] {
            assert_eq!(measure(latex, STYLE), plain, "{latex}");
        }
    }

    #[test]
    fn labels_tags_and_equation_numbers_are_left_out() {
        assert_same_image(r"\label{eq:1} x = y", "x = y");
        assert_same_image(r"x = y \label{eq:\{1}", "x = y");
        assert_same_image(r"\tag{1} x", "x");
        assert_same_image(r"x \tag*{A{1}}", "x");
        assert_same_image(r"\alpha\label{a}b", r"\alpha b");
        for name in ["equation", "gather"] {
            assert_same_image(
                &format!(r"\begin{{{name}}} a = b \label{{x}} \end{{{name}}}"),
                &format!(r"\begin{{{name}*}} a = b \end{{{name}*}}"),
            );
        }
        assert_same_image(
            r"\begin{align} a &= b \tag{1} \\ c &= d \nonumber \end{align}",
            r"\begin{align*} a &= b \\ c &= d \end{align*}",
        );
        assert_same_image(
            r"\begin{alignat}{2} a &= b \\ c &= d \end{alignat}",
            r"\begin{alignat*}{2} a &= b \\ c &= d \end{alignat*}",
        );
    }

    #[test]
    fn definitions_of_the_user_win() {
        for definition in [
            r"\newcommand{\R}{XY}",
            r"\newcommand*{\R}{XY}",
            r"\newcommand\R{XY}",
            r"\renewcommand{\R}{XY}",
            r"\def\R{XY}",
        ] {
            assert_same_image(&format!(r"{definition} \R"), "XY");
        }
        assert_same_image(r"\renewcommand{\neznamy}[1]{#1Y} \neznamy{X}", "XY");
        // Vlastní jméno má přednost i před příkazy, které upravuje `source`.
        assert_same_image(r"\newcommand{\tag}[1]{X#1} \tag{Y}", "XY");
        assert_same_image(r"\def\lcm{X} \lcm Y", "XY");
    }

    #[test]
    fn commands_unknown_to_ratex_are_translated() {
        for (latex, expected) in [
            (r"\big{(} x \bigr{\}}", r"\big( x \bigr\}"),
            (r"90\textdegree", r"90\text{\textdegree}"),
            (r"x_\textdagger", r"x_{\text{\textdagger}}"),
            (r"5\textperthousand", "5‰"),
            (r"\lcm(a, b)", r"\operatorname{lcm}(a, b)"),
            (r"\ref{eq:a_b}", r"\text{eq:a\_b}"),
            (r"\eqref{1}", r"\text{(1)}"),
        ] {
            assert_same_image(latex, expected);
        }
    }

    #[test]
    fn fraction_has_no_extra_space_after_a_digit_or_a_letter() {
        // RaTeX 0.1.16 dával 1,257 em (upstream #212), opravuje kopie ve `vendor/`.
        let width = layout(r"2\frac{1}{3}").width;
        assert!((width - 1.090).abs() < 0.001, "{width}");
        assert_eq!(width, layout(r"2{\frac{1}{3}}").width);
        assert_eq!(
            layout(r"x\frac{1}{2}y").width,
            layout(r"x{\frac{1}{2}}y").width
        );
    }

    #[test]
    fn cancel_does_not_move_its_content() {
        // Upstream #211, opravuje kopie ve `vendor/`.
        assert_eq!(glyphs(r"3\cancel{xy}z"), glyphs(r"3{xy}z"));
        assert_eq!(glyphs(r"\cancel{\frac{a}{b}}c"), glyphs(r"{\frac{a}{b}}c"));
        assert_eq!(glyphs(r"\xcancel{abc}d"), glyphs(r"{abc}d"));
    }

    /// Nejvyšší a nejnižší bod každé cesty vzorce.
    fn path_extents(latex: &str) -> Vec<(f64, f64)> {
        let extent = |item: &DisplayItem| {
            let DisplayItem::Path { y, commands, .. } = item else {
                return None;
            };
            let points = commands.iter().filter_map(|command| match command {
                PathCommand::MoveTo { y, .. }
                | PathCommand::LineTo { y, .. }
                | PathCommand::QuadTo { y, .. }
                | PathCommand::CubicTo { y, .. } => Some(*y),
                PathCommand::Close => None,
            });
            let (top, bottom) = points.fold((f64::MAX, f64::MIN), |(top, bottom), y| {
                (top.min(y), bottom.max(y))
            });
            Some((y + top, y + bottom))
        };
        layout(latex).items.iter().filter_map(extent).collect()
    }

    #[test]
    fn tall_delimiters_are_symmetric() {
        for (left, right) in [
            ("[", "]"),
            ("(", ")"),
            (r"\lfloor", r"\rfloor"),
            (r"\lceil", r"\rceil"),
        ] {
            let latex = format!(
                r"\left{left} \begin{{matrix}} a \\ b \\ c \\ d \\ e \end{{matrix}} \right{right}"
            );
            let extents = path_extents(&latex);
            let [left, right] = extents[..] else {
                panic!("{latex}: {extents:?}");
            };
            assert!(
                (left.0 - right.0).abs() < 0.002 && (left.1 - right.1).abs() < 0.002,
                "{latex}: {left:?} {right:?}"
            );
        }
    }

    #[test]
    fn czech_letters_come_whole_from_the_fallback_font() {
        let text = "PříližžluťoučkýkůňúpělďábelskéódyĎŤ";
        let drawn: String = glyphs(&format!(r"\text{{{text}}}"))
            .iter()
            .map(|(ch, _)| ch)
            .collect();
        assert_eq!(drawn, text, "žádné písmeno se nerozloží na akcent");
        // Rozložený zápis (macOS) dává totéž.
        assert_same_image("\\text{d\u{30c}t\u{30c}}", r"\text{ďť}");
        // Háček u `ď` a `ť` je vedle písmene: písmeno není vyšší než `d`, ale přesahuje doprava.
        let height = |ch| fonts::fallback(ch).expect("glyf").metrics().height;
        assert!(height('ď') < height('d') + 0.05 && height('č') > height('c') + 0.15);
        for (plain, caron) in [("d", "ď"), ("t", "ť")] {
            let width = |ch| measure(&format!(r"\text{{{ch}}}"), STYLE).expect(ch).0;
            assert!(width(caron) > width(plain), "{caron}");
        }
    }

    #[test]
    fn bold_and_italic_apply_to_letters_with_diacritics() {
        let same = |a: &str, b: &str| image(a) == image(b);
        assert!(!same(r"\textbf{š}", r"\text{š}"));
        assert!(!same(r"\textit{š}", r"\text{š}"));
        assert!(!same(r"\textbf{š}", r"\textit{š}"));
        assert!(same(r"{\bf š}", r"\textbf{š}"));
        assert!(same(r"\textbf{\text{š}}", r"\text{š}"));
        assert!(same(r"\textbf{a}š", r"\textbf{a}\text{š}"));
    }

    #[test]
    fn characters_outside_katex_fonts_are_drawn() {
        for latex in [
            r"\text{„uvozovky“ ‚a‘ »b« … – — € § ° №}",
            r"\text{25 m², 10 000 Kč}",
            "𝟙_A + 𝔸 + 𝐀 + 𝒜",
            "č + \\mathrm{š}",
            "∑ ≤ ∞ ≠ ✓",
            r"\text{Жук}",
            "x\u{200b}y",
        ] {
            if let Err(error) = outcome(latex) {
                panic!("{latex}: {error}");
            }
        }
    }

    #[test]
    fn character_without_a_glyph_is_an_error() {
        for (latex, code) in [
            (r"\text{漢}", "„漢“ (U+6F22)"),
            ("x + 😀", "„😀“ (U+1F600)"),
            (r"\textbf{漢}", "U+6F22"),
            ("\u{f0041}", "U+F0041"),
            ("x\u{20d7}", "U+20D7"),
        ] {
            let error = render_math(latex, STYLE, 1.0).expect_err(latex);
            assert!(error.0.contains(code), "{error}");
            assert_eq!(measure(latex, STYLE), None);
        }
    }

    #[test]
    fn too_long_or_too_big_formula_is_an_error() {
        let error = render_math(&"x".repeat(MAX_LENGTH + 1), STYLE, 1.0).expect_err("délka");
        assert!(error.0.contains("delší"), "{error}");
        assert!(render_math(&"x+".repeat(MAX_LENGTH / 2), STYLE, 1.0).is_ok());
        for latex in [
            r"\rule{100000em}{100000em}",
            r"\hspace{9999999999999999999999999cm} x",
            // Čárkované čáry přes obří šířku: odmítne se dřív, než vzniknou jejich obrysy.
            r"\begin{array}{c} \hspace{100000em} \\ \hdashline a \\ \hdashline b \end{array}",
        ] {
            assert!(render_math(latex, STYLE, 1.0).is_err(), "{latex}");
            assert_eq!(measure(latex, STYLE), None);
        }
    }

    #[test]
    fn dashed_line_in_an_array_is_drawn() {
        let latex = r"\begin{array}{c} a \\ \hdashline b \end{array}";
        assert!(render_math(latex, STYLE, 1.0).is_ok());
    }

    /// Znaky vzorce s písmem, kterým se kreslí.
    fn fonts_of(latex: &str) -> Vec<(char, String)> {
        let glyph = |item: DisplayItem| match item {
            DisplayItem::GlyphPath {
                font, char_code, ..
            } => Some((char::from_u32(char_code)?, font)),
            _ => None,
        };
        layout(latex).items.into_iter().filter_map(glyph).collect()
    }

    /// Svislé čáry `\vline`: x, horní okraj, šířka, výška.
    fn lines(latex: &str) -> Vec<(f64, f64, f64, f64)> {
        let line = |item: &DisplayItem| match *item {
            DisplayItem::Line {
                x,
                y,
                width,
                thickness,
                ..
            } if thickness > width => Some((x, y - thickness / 2.0, width, thickness)),
            _ => None,
        };
        layout(latex).items.iter().filter_map(line).collect()
    }

    /// Poloha znaku ve vzorci.
    fn x_of(latex: &str, wanted: char) -> f64 {
        let found = glyphs(latex).into_iter().find(|(ch, _)| *ch == wanted);
        found.unwrap_or_else(|| panic!("{latex}: chybí {wanted}")).1
    }

    #[track_caller]
    fn assert_close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 0.001, "{actual} ≠ {expected}");
    }

    #[test]
    fn symbol_classes_set_the_spacing() {
        let plain = layout("a{X}b").width;
        // Mezery z TeXbooku v osmnáctinách em, součet před symbolem a za ním.
        for (class, mu) in [
            ("mathord", 0.0),
            ("mathop", 6.0),
            ("mathbin", 8.0),
            ("mathrel", 10.0),
            ("mathopen", 0.0),
            ("mathclose", 0.0),
            ("mathinner", 6.0),
            ("mathpunct", 3.0),
        ] {
            let width = layout(&format!(r"a\{class}{{X}}b")).width;
            assert!((width - plain - mu / 18.0).abs() < 0.001, "{class}");
        }
        assert_close(
            layout(r"a\mathrel{+}b").width,
            layout("a+b").width + 2.0 / 18.0,
        );
    }

    #[test]
    fn color_does_not_change_the_spacing_around_it() {
        for (colored, plain) in [
            (r"a\textcolor{red}{=}b", "a=b"),
            (r"a\textcolor{red}{+}b", "a+b"),
            (r"a\textcolor{red}{b+}c", "ab+c"),
            (r"a \color{red} + b", "a + b"),
            (r"\sin\textcolor{red}{x}", r"\sin x"),
            (r"a\textcolor{red}{\textcolor{blue}{=}b}", "a=b"),
        ] {
            assert_eq!(glyphs(colored), glyphs(plain), "{colored}");
        }
        // Barva končí i s argumentem.
        let red = |latex: &str| {
            let items = layout(latex).items;
            let colors = items.iter().filter_map(|item| match item {
                DisplayItem::GlyphPath { color, .. } => Some(color.r > 0.9),
                _ => None,
            });
            colors.collect::<Vec<_>>()
        };
        assert_eq!(
            red(r"a\textcolor{red}{b\textcolor{blue}{c}d}e"),
            [false, true, false, true, false]
        );
        assert_eq!(red(r"{a\color{red}b}c"), [false, true, false]);
    }

    #[test]
    fn color_names_and_models_of_xcolor_are_known() {
        for (latex, expected) in [
            (r"\textcolor{violet}{x}", r"\textcolor{#800080}{x}"),
            (r"\color{ForestGreen} x", r"\color{#009B55} x"),
            (r"\colorbox[HTML]{FFCC00}{x}", r"\colorbox{#FFCC00}{x}"),
            (r"\colorbox[rgb]{1,0.8,0}{x}", r"\colorbox{#FFCC00}{x}"),
            (
                r"\fcolorbox{violet}{lightgray}{x}",
                r"\fcolorbox{#800080}{#BFBFBF}{x}",
            ),
            // V těle příkazu nesmí vzniknout `#8` jako argument.
            (
                r"\newcommand{\v}[1]{\textcolor{violet}{#1}} \v{x}",
                r"\textcolor{#800080}{x}",
            ),
        ] {
            assert_same_image(latex, expected);
        }
        assert!(image(r"\textcolor{violet}{x}") != image("x"));
    }

    #[test]
    fn text_on_a_colored_background_is_readable() {
        // Písmo tmavého a světlého tématu.
        let (light, dark) = ([220, 220, 220], [20, 20, 20]);
        let letters = |latex: &str, color: [u8; 3]| {
            let list = display_list(latex, MathStyle { color, ..STYLE }).expect(latex);
            let color = |item: &DisplayItem| match item {
                DisplayItem::GlyphPath { color, .. } => {
                    Some([color.r, color.g, color.b].map(|c| (c * 255.0).round() as u8))
                }
                _ => None,
            };
            list.items.iter().filter_map(color).collect::<Vec<_>>()
        };
        let (black, white, red) = ([0; 3], [255; 3], [255, 0, 0]);
        assert_eq!(letters(r"\colorbox{yellow}{x}y", light), [black, light]);
        assert_eq!(
            letters(r"\fcolorbox{red}{yellow}{x}y", light),
            [black, light]
        );
        assert_eq!(letters(r"\colorbox{yellow}{x}y", dark), [dark, dark]);
        assert_eq!(letters(r"\colorbox{navy}{x}y", dark), [white, dark]);
        assert_eq!(letters(r"\colorbox{navy}{x}y", light), [light, light]);
        // Vnořený rámeček se řídí svým podkladem.
        let nested = r"\colorbox{yellow}{a\colorbox{navy}{b}c}";
        assert_eq!(letters(nested, light), [black, white, black]);
        // Barvu, kterou určil autor, nic nemění.
        for latex in [
            r"\colorbox{yellow}{\textcolor{red}{x}}",
            r"\textcolor{red}{\colorbox{red}{x}}",
            r"\color{red}\colorbox{red}{x}",
        ] {
            assert_eq!(letters(latex, light), [red], "{latex}");
        }
        assert_eq!(letters(r"\colorbox{transparent}{x}", light), [light]);
    }

    #[test]
    fn mathbf_is_upright_bold_and_keeps_the_spacing() {
        let font = |latex: &str| fonts_of(latex).remove(0).1;
        assert_eq!(font("x"), "Math-Italic");
        assert_eq!(font(r"\mathbf{x}"), "Main-Bold");
        assert_eq!(font(r"\boldsymbol{x}"), "Math-BoldItalic");
        assert_eq!(font(r"\mathbf{\textcolor{red}{x}}"), "Main-Bold");
        assert_close(
            layout(r"\mathbf{a+b}").width,
            layout(r"\mathbf{a}\mathbin{\mathbf{+}}\mathbf{b}").width,
        );
        assert_same_image(r"{\bf x = y}", r"\mathbf{x = y}");
    }

    #[test]
    fn capital_greek_has_an_italic_variant() {
        for name in [
            "Gamma", "Delta", "Theta", "Lambda", "Xi", "Pi", "Sigma", "Upsilon", "Phi", "Psi",
            "Omega",
        ] {
            let (upright, italic) = (
                fonts_of(&format!(r"\{name}")),
                fonts_of(&format!(r"\var{name}")),
            );
            assert_eq!(upright[0].0, italic[0].0, "{name}");
            assert_eq!(upright[0].1, "Main-Regular", "{name}");
            assert_eq!(italic[0].1, "Math-Italic", "{name}");
        }
    }

    #[test]
    fn cases_have_a_quad_between_columns() {
        let latex = r"\begin{cases} x & y \\ 0 & 1 \end{cases}";
        let gap = x_of(latex, 'y') - x_of(latex, 'x') - layout("x").width;
        assert_close(gap, 1.0);
    }

    #[test]
    fn spaces_and_shifts_have_the_requested_size() {
        // 1 em má 10 pt, 1 cm je 28,45 pt.
        assert_close(layout(r"a\hspace{1cm}b").width, layout("ab").width + 2.845);
        assert_same_image(r"a \vspace*{1cm} b", "a b");
        assert_close(layout(r"\hphantom{abc}").width, layout("abc").width);
        assert_eq!(glyphs(r"\hphantom{abc}x").len(), 1);
        let (phantom, fraction) = (layout(r"\vphantom{\frac{a}{b}}"), layout(r"\frac{a}{b}"));
        assert_close(phantom.width, 0.0);
        assert_close(phantom.total_height(), fraction.total_height());
        assert_close(x_of(r"\mathclap{abc}x", 'x'), 0.0);
        assert_close(
            layout(r"\raisebox{5pt}{a}").height,
            layout(r"\text{a}").height + 0.5,
        );
    }

    #[test]
    fn operators_are_upright_and_known_by_name() {
        for (latex, expected) in [
            (r"\argmax_x f", r"\operatorname*{arg\,max}_x f"),
            (r"\injlim_x f", r"\operatorname*{inj\,lim}_x f"),
            (r"\arctg x", r"\operatorname{arctg} x"),
            (r"\cotg x", r"\operatorname{cotg} x"),
            (r"\arccotg x", r"\operatorname{arccotg} x"),
            (r"\sgn x", r"\operatorname{sgn} x"),
            (
                r"\DeclareMathOperator{\tr}{Tr} \tr A",
                r"\operatorname{Tr} A",
            ),
            (
                r"\DeclareMathOperator*\sgn{ess\,sup} \sgn_x f",
                r"\operatorname*{ess\,sup}_x f",
            ),
        ] {
            assert_same_image(latex, expected);
        }
    }

    #[test]
    fn optional_argument_of_a_user_command_has_a_default() {
        for (latex, expected) in [
            (r"\newcommand{\f}[2][a]{#1+#2} \f{b}", "a+b"),
            (r"\newcommand{\f}[2][a]{#1+#2} \f[c]{b}", "c+b"),
            (r"\newcommand\f[1][a]{#1} \f + \f[{[x]}]", "a + [x]"),
            // Příkaz v těle jiného příkazu a v jeho výchozí hodnotě.
            (
                r"\newcommand{\f}[1][a]{#1}\newcommand{\g}[1][\f]{\f[b]#1} \g",
                "ba",
            ),
            (
                r"\newcommand{\f}[1][a]{#1}\renewcommand{\f}{x} \f[b]",
                "x[b]",
            ),
        ] {
            assert_same_image(latex, expected);
        }
        // Vnořené výchozí hodnoty nesmí narůst bez omezení.
        let mut bomb = r"\newcommand{\a}[1][x]{#1}".to_owned();
        for (new, old) in [("b", "a"), ("c", "b"), ("d", "c"), ("e", "d")] {
            let default = format!(r"\{old}").repeat(50);
            bomb += &format!(r"\newcommand{{\{new}}}[1][{default}]{{#1}}");
        }
        let error = render_math(&(bomb + r"\e"), STYLE, 1.0).expect_err("růst");
        assert!(error.0.contains("příliš dlouhý"), "{error}");
    }

    #[test]
    fn column_specification_changes_the_gaps() {
        let array = |spec: &str| layout(&format!(r"\begin{{array}}{{{spec}}} a & b \end{{array}}"));
        let plain = array("cc").width;
        assert_close(array("c@{}c").width, plain - 1.0);
        assert_close(array("@{}cc@{}").width, plain - 1.0);
        assert_close(array(r"c@{\hspace{3em}}c").width, plain + 2.0);
        assert_close(array(r"c!{\hspace{3em}}c").width, plain + 3.0);
        assert_close(array("*{2}{c}").width, plain);
        // Obsah `@{…}` je v každém řádku, i když tabulka začíná čarou.
        let latex = r"\begin{array}{r@{=}l} \hline a & b \\ c & d \end{array}";
        let drawn: String = glyphs(latex).iter().map(|(ch, _)| ch).collect();
        assert_eq!(drawn, "a=bc=d");
        let huge = r"\begin{array}{*{99999999}{*{99999999}{c}}} a \end{array}";
        assert!(render_math(huge, STYLE, 1.0).is_err());
        // Obsah opakovaný v mnoha řádcích narazí na limit výstupu.
        let rows = r"\\".repeat(1_000);
        let many = format!(
            r"\begin{{array}}{{c@{{{}}}c}} a & b {rows} c \end{{array}}",
            "x".repeat(1_000)
        );
        assert!(render_math(&many, STYLE, 1.0).is_err());
    }

    #[test]
    fn vline_fills_the_height_of_the_table() {
        let latex = r"\begin{matrix} a & \vline & b \\ \frac{c}{d} & \vline & e \end{matrix}";
        let list = layout(latex);
        let lines = lines(latex);
        let [first, second] = lines[..] else {
            panic!("{lines:?}");
        };
        assert_close(first.0, second.0);
        assert_close(first.1 + first.3, second.1);
        assert_close(first.3 + second.3, list.total_height());
    }

    #[test]
    fn multline_goes_from_the_left_edge_to_the_right_one() {
        let latex = r"\begin{multline} a \\ b \\ c \end{multline}";
        let list = layout(latex);
        assert_close(x_of(latex, 'a'), 0.0);
        assert_close(x_of(latex, 'c') + layout("c").width, list.width);
        assert_close(x_of(latex, 'b') + layout("b").width / 2.0, list.width / 2.0);
        assert_same_image(
            r"\begin{multline*} a \end{multline*}",
            r"\begin{gather*} a \end{gather*}",
        );
    }

    #[test]
    fn eqnarray_is_aligned_like_align() {
        let (old, new) = (
            r"\begin{eqnarray} a &=& b \\ c+d &=& e \end{eqnarray}",
            r"\begin{align} a &= b \\ c+d &= e \end{align}",
        );
        for ((ch, x), (expected, wanted)) in glyphs(old).into_iter().zip(glyphs(new)) {
            assert_eq!(ch, expected);
            assert_close(x, wanted);
        }
        assert_close(layout(old).total_height(), layout(new).total_height());
    }

    #[test]
    fn intertext_starts_at_the_left_edge_and_keeps_the_alignment() {
        let latex = r"\begin{align} a+b &= c \\ \intertext{Ž} d &= e \end{align}";
        assert_close(x_of(latex, 'Ž'), 0.0);
        let without = r"\begin{align} a+b &= c \\ d &= e \end{align}";
        assert_close(x_of(latex, 'e'), x_of(without, 'e'));
        let long = r"\begin{align} a &= b \\ \intertext{dlouhý text} c &= d \end{align}";
        assert_close(layout(long).width, layout(r"\text{dlouhý text}").width);
    }

    #[test]
    fn every_way_to_typeset_survives_a_panic() {
        let failed = "sazba vzorce selhala";
        assert_eq!(
            render_math(PANIC, STYLE, 1.0).expect_err("obrázek").0,
            failed
        );
        assert_eq!(
            render_math_png(PANIC, STYLE, 1.0).expect_err("PNG").0,
            failed
        );
        assert_eq!(formula(PANIC, STYLE).expect_err("PDF").0, failed);
        assert_eq!(measure(PANIC, STYLE), None);
        // Po panice sazba funguje dál.
        assert!(outcome("x").is_ok() && measure("x", STYLE).is_some());
    }

    #[test]
    fn panic_in_the_library_is_an_error() {
        let result = guarded(|| -> Result<(), MathError> { panic!("zkouška") });
        assert_eq!(result, Err(MathError("sazba vzorce selhala".to_owned())));
    }

    #[test]
    fn broken_formula_reports_an_error_instead_of_panicking() {
        for latex in [
            r"\frac{a",
            r"\badcmd{",
            r"__\limits",
            r"\",
            "}",
            "{",
            r"\label",
            r"\label{",
            r"\tag*",
            r"\begin",
            r"\begin{",
            r"\verb|",
            r"\newcommand",
            r"\left(",
            r"\def\a{\a\a}\a",
        ] {
            assert!(render_math(latex, STYLE, 1.0).is_err(), "{latex}");
        }
        assert!(render_math("", STYLE, 1.0).is_ok());
        assert!(render_math("% jen komentář", STYLE, 1.0).is_ok());
        assert!(measure(r"\!\!", STYLE).is_some_and(|(w, h)| w > 0.0 && h > 0.0));
        // Hluboké vnoření zastaví limit RaTeXu dřív, než dojde zásobník.
        let deep = format!("{}x{}", "{".repeat(2_000), "}".repeat(2_000));
        assert!(render_math(&deep, STYLE, 1.0).is_err());
    }
}
