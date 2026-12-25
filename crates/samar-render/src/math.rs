//! Matematika: vzorec v LaTeXu rozebere a rozloží RaTeX (míry a písma KaTeXu), obrysy vykreslí
//! `tiny-skia` do obrázku.
//!
//! Výstup je RGBA s průhledným pozadím. Barva písma se předává zvlášť, aby vzorec ladil s tématem;
//! barvy zadané ve vzorci (`\color`, `\textcolor`, `\colorbox`) mají přednost. Písma jsou
//! vestavěná, aplikace nepotřebuje žádné systémové písmo ani síť (ADR 0033).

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
    ];

    /// Vzorce, které se zatím nevysází.
    const BROKEN: &[&str] = &[
        r"__\limits",
        // Nepovinný argument vlastního příkazu.
        r"\newcommand{\f}[2][z]{#1+#2} \f{x}",
        r"\newcommand{\f}[2][z]{#1+#2} \f{x}{y}",
        r"\DeclareMathOperator{\tr}{tr} \tr A",
        r"\begin{array}{c@{}c} a & b \end{array}",
        r"\begin{pmatrix} a & \vline & b \end{pmatrix}",
        r"\begin{multline} a \\ b \end{multline}",
        r"\begin{eqnarray} a &=& b \end{eqnarray}",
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
