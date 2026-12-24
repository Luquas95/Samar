//! Matematika: vzorec v LaTeXu se převede na typst (`mitex`), vysází (`typst`) a vykreslí do obrázku.
//!
//! Výstup je RGBA s průhledným pozadím, barva písma se předává zvlášť, aby vzorec ladil s tématem.
//! Fonty jsou vestavěné (New Computer Modern Math z `typst-assets`), aplikace tak nepotřebuje
//! žádný systémový font ani síť (ADR 0033).

use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, OnceLock};

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

/// Úvod zdroje: definice pomocných funkcí, které očekává výstup `mitex` (v balíčku `mitex` pro
/// typst jsou, v crate ne). Vychází z `packages/mitex/specs/latex/standard.typ` v repozitáři
/// <https://github.com/mitex-rs/mitex> (Apache-2.0) a proti němu se liší:
///
/// - `\color`, `\textcolor` a `\colorbox` barvu ignorují, vzorec má barvu tématu; `mitexplain`
///   rozbalí tělo, které převodník rozdělí na samostatné rovnice `[$x$$+$$y$]`, jinak by se
///   ztratily mezery kolem operátorů a velikost zlomků,
/// - rámeček `\boxed` a `\fbox` má barvu písma (černý by na tmavém tématu nebyl vidět) a drží se
///   obrysu vzorce, jinak by z něj zlomek nebo popisek šipky přečníval,
/// - `\mathbf` je tučná kurzíva.
///
/// Které vzorce se díky tomu vysází a které ještě ne, drží testy (`WORKING` a `BROKEN`).
pub(crate) const PRELUDE: &str = r#"
#let mitexgreedy(style) = (..args) => style(args.pos().sum(default: none))
#let mitexlimits(style) = body => math.limits(style(body))
#let mitexarrow(arrow) = body => $limits(stretch(#arrow)^#body)$
#let mitexdisplay = mitexgreedy(math.display)
#let mitexinline = mitexgreedy(math.inline)
#let mitexscript = mitexgreedy(math.script)
#let mitexsscript = mitexgreedy(math.sscript)
#let mitexbold = mitexgreedy(body => math.bold(math.upright(body)))
#let mitexupright = mitexgreedy(math.upright)
#let mitexitalic = mitexgreedy(math.italic)
#let mitexsans = mitexgreedy(math.sans)
#let mitexfrak = mitexgreedy(math.frak)
#let mitexmono = mitexgreedy(math.mono)
#let mitexcal = mitexgreedy(math.cal)
#let mitexsqrt(..args) = {
  let a = args.pos()
  if a.len() >= 2 {
    let index = a.at(0)
    if index.has("children") {
      index = index.children.filter(it => it != [\[] and it != [\]]).sum(default: none)
    }
    math.root(index, a.at(1))
  } else { math.sqrt(a.at(0)) }
}
#let mitexoverbrace = mitexlimits(math.overbrace)
#let mitexunderbrace = mitexlimits(math.underbrace)
#let mitexoverbracket = mitexlimits(math.overbracket)
#let mitexunderbracket = mitexlimits(math.underbracket)
#let mitexmathbf(body) = math.bold(body)
#let mitexplain(body) = if body.func() == math.equation {
  body.body
} else if body.has("children") {
  body.children.map(mitexplain).sum(default: none)
} else { body }
#let mitexcolor(model, color, ..args) = mitexplain(args.pos().sum(default: []))
#let colortext(model, color, body) = mitexplain(body)
#let mitexcolorbox(model, color, body) = mitexplain(body)
#let mitexref(body) = body
#let mitexlabel(..args) = none
#let mitexnot(body) = math.cancel(angle: 20deg, body)
#let mathscr(body) = math.scr(body)
#let smash(body) = box(height: 0pt, align(bottom, $body$))
#let lvert = math.class("opening", "|")
#let rvert = math.class("closing", "|")
#let lVert = math.class("opening", math.bar.v.double)
#let rVert = math.class("closing", math.bar.v.double)
#let textmath(body) = body
#let textmd(body) = body
#let textnormal(body) = body
#let textbf(body) = math.bold(body)
#let textit(body) = math.italic(body)
#let textrm(body) = math.upright(body)
#let textup(body) = math.upright(body)
#let textsf(body) = math.sans(body)
#let texttt(body) = math.mono(body)
#let hbox(body) = body
#let mitexframe(inset, body) = context box(
  stroke: 0.5pt + text.fill,
  inset: inset,
  text(top-edge: "bounds", bottom-edge: "bounds", $body$),
)
#let fbox(body) = mitexframe(3pt, body)
#let boxed(body) = mitexframe(6pt, body)
#let operatorname(body) = math.op(math.upright(body))
#let operatornamewithlimits(body) = math.op(limits: true, math.upright(body))
#let dfrac(num, den) = math.display(math.frac(num, den))
#let cfrac(num, den) = math.display(math.frac(num, den))
#let tfrac(num, den) = math.inline(math.frac(num, den))
#let dbinom(n, k) = math.display(math.binom(n, k))
#let tbinom(n, k) = math.inline(math.binom(n, k))
#let overset(sup, base) = $limits(base)^sup$
#let stackrel(sup, base) = $limits(base)^sup$
#let underset(sub, base) = $limits(base)_sub$
#let substack(body) = body
#let xcancel(body) = math.cancel(cross: true, body)
#let bcancel(body) = math.cancel(inverted: true, body)
#let negthinspace = h(-3em / 18)
#let negthinmedspace = h(-3em / 18)
#let negmedspace = h(-4em / 18)
#let negthickspace = h(-5em / 18)
#let enspace = h(0.5em)
#let phantom(body) = hide(body)
#let pmod(body) = $quad (mod thick body)$
#let pod(body) = $quad (body)$
#let mitexset(body) = $\{body\}$
#let Set(body) = $lr(\{body\})$
#let bra(body) = $chevron.l body|$
#let ket(body) = $|body chevron.r$
#let braket(body) = $chevron.l body chevron.r$
#let Bra(body) = $lr(chevron.l body|)$
#let Ket(body) = $lr(|body chevron.r)$
#let Braket(body) = $lr(chevron.l body chevron.r)$
#let big(body) = math.lr(size: 1.2em, body)
#let Big(body) = math.lr(size: 1.8em, body)
#let bigg(body) = math.lr(size: 2.4em, body)
#let Bigg(body) = math.lr(size: 3em, body)
#let middle(body) = math.mid(body)
#let xleftarrow = mitexarrow(math.arrow.l)
#let xrightarrow = mitexarrow(math.arrow.r)
#let xLeftarrow = mitexarrow(math.arrow.l.double)
#let xRightarrow = mitexarrow(math.arrow.r.double)
#let xleftrightarrow = mitexarrow(math.arrow.l.r)
#let xLeftrightarrow = mitexarrow(math.arrow.l.r.double)
#let xmapsto = mitexarrow(math.arrow.r.bar)
#let xlongequal = mitexarrow(math.eq)
#let rcases(..args) = math.cases(reverse: true, ..args)
#let smallmatrix(..args) = math.inline(math.mat(delim: none, ..args))
#let pmatrix(..args) = math.mat(delim: "(", ..args)
#let bmatrix(..args) = math.mat(delim: "[", ..args)
#let Bmatrix(..args) = math.mat(delim: "{", ..args)
#let vmatrix(..args) = math.mat(delim: "|", ..args)
#let Vmatrix(..args) = math.mat(delim: "||", ..args)
#let matrix(..args) = math.mat(delim: none, ..args)
"#;

/// Chyba sazby vzorce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathError(pub String);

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

struct MathWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    id: FileId,
    source: Source,
}

impl MathWorld {
    fn new(text: String) -> Result<Self, MathError> {
        let fonts = shared_fonts();
        let path = VirtualPath::new("math.typ").map_err(|e| MathError(e.to_string()))?;
        let id = RootedPath::new(VirtualRoot::Project, path).intern();
        Ok(Self {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(fonts.iter())),
            fonts: fonts.to_vec(),
            id,
            source: Source::new(id, text),
        })
    }
}

impl World for MathWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.id
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.id {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotFound(id.vpath().get_without_slash().into()))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(id.vpath().get_without_slash().into()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// Vestavěné fonty, načtené jednou za běh.
fn shared_fonts() -> &'static [Font] {
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    FONTS.get_or_init(|| {
        typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect()
    })
}

/// Převede LaTeX na zdroj typstu.
pub fn latex_to_typst(latex: &str) -> Result<String, MathError> {
    mitex::convert_math(latex, None).map_err(MathError)
}

/// `aligned(…)` z `mitex` není funkce typstu: zarovnání `&` a zalomení `\` řeší až rovnice,
/// proto se obal odstraní (závorky se hledají s ohledem na vnoření a escapované `\(`).
pub(crate) fn unwrap_aligned(typst: &str) -> String {
    let trimmed = typst.trim();
    let Some(rest) = trimmed.strip_prefix("aligned(") else {
        return typst.to_owned();
    };
    let mut depth = 1usize;
    let mut escaped = false;
    for (i, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return format!("{}{}", &rest[..i], &rest[i + 1..]);
                }
            }
            _ => {}
        }
    }
    typst.to_owned()
}

/// Celý zdroj dokumentu pro jeden vzorec.
fn document(typst: &str, style: MathStyle) -> String {
    let [r, g, b] = style.color;
    let body = unwrap_aligned(typst);
    // Řádkový vzorec sedí v řádku textu, jehož okraje jsou jinak výška verzálek a účaří:
    // jmenovatel zlomku nebo dolní index by pod účařím strana uřízla. Okraje podle obrysu.
    let equation = if style.display {
        format!("$ {body} $")
    } else {
        format!("#set text(top-edge: \"bounds\", bottom-edge: \"bounds\")\n${body}$")
    };
    format!(
        "{PRELUDE}\n#set page(width: auto, height: auto, margin: 2pt, fill: none)\n\
         #set text(size: {size}pt, fill: rgb({r}, {g}, {b}), font: \"New Computer Modern Math\")\n\
         #set math.equation(numbering: none)\n{equation}\n",
        size = style.size,
    )
}

/// Vysází vzorec do jednostránkového dokumentu typstu.
fn compile(latex: &str, style: MathStyle) -> Result<PagedDocument, MathError> {
    let typst = latex_to_typst(latex)?;
    let world = MathWorld::new(document(&typst, style))?;
    let compiled = typst::compile::<PagedDocument>(&world);
    compiled.output.map_err(|errors| {
        MathError(
            errors
                .iter()
                .map(|e| e.message.to_string())
                .collect::<Vec<_>>()
                .join("; "),
        )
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
    let size = compile(latex, style).ok().and_then(|doc| {
        let page = doc.pages().first()?;
        let size = page.frame.size();
        Some((size.x.to_pt() as f32, size.y.to_pt() as f32))
    });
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
    let doc = compile(latex, style)?;
    let page = doc
        .pages()
        .first()
        .ok_or_else(|| MathError("prázdný dokument".to_owned()))?;
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(f64::from(scale.max(0.5))),
        ..Default::default()
    };
    let pixmap = typst_render::render(page, &options);
    Ok(MathImage {
        width: pixmap.width(),
        height: pixmap.height(),
        rgba: unpremultiply(pixmap.data()),
    })
}

/// Vysází vzorec a vrátí PNG s rozměry v bodech (pro export do HTML).
pub fn render_math_png(
    latex: &str,
    style: MathStyle,
    scale: f32,
) -> Result<(Vec<u8>, f32, f32), MathError> {
    let doc = compile(latex, style)?;
    let page = doc
        .pages()
        .first()
        .ok_or_else(|| MathError("prázdný dokument".to_owned()))?;
    let scale = scale.max(0.5);
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(f64::from(scale)),
        ..Default::default()
    };
    let pixmap = typst_render::render(page, &options);
    let png = pixmap
        .encode_png()
        .map_err(|error| MathError(error.to_string()))?;
    let size = page.frame.size();
    Ok((png, size.x.to_pt() as f32, size.y.to_pt() as f32))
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
mod tests {
    use super::*;

    const STYLE: MathStyle = MathStyle {
        display: true,
        size: 16.0,
        color: [0, 170, 0],
    };

    fn has_ink(image: &MathImage) -> bool {
        image.rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0)
    }

    /// Vysází vzorec stejnou cestou jako aplikace: převod, sazba typstem, vykreslení.
    fn outcome(latex: &str) -> Result<(), String> {
        let image = std::panic::catch_unwind(|| render_math(latex, STYLE, 1.0))
            .map_err(|_| "panika".to_owned())?
            .map_err(|error| error.0)?;
        has_ink(&image)
            .then_some(())
            .ok_or_else(|| "prázdný obrázek".to_owned())
    }

    /// Vzorce, které se musí vysázet.
    const WORKING: &[&str] = &[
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
        // S mitexem 0.2.4 z crates.io a kratším úvodem se nevysázely.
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
    ];

    /// Vzorce, které se zatím nevysází: výčet mezer převodu a úvodu [`PRELUDE`].
    const BROKEN: &[&str] = &[
        r"__\limits",
        r"\begin{array}{cc} a & b \\ c & d \end{array}",
        r"\begin{array}{c|c} a & b \\ \hline c & d \end{array}",
        r"\mathring{A}",
        r"\hspace{1cm} x",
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
    fn common_formulas_render_in_pdf() {
        // Úvod sdílí i export do PDF, kde by jediný vadný vzorec shodil celý dokument.
        let note: String = WORKING
            .iter()
            .map(|latex| format!("$$\n{latex}\n$$\n\n"))
            .collect();
        let pdf = crate::export::to_pdf(&note, "Vzorce", &|_| None).expect("PDF");
        assert!(pdf.starts_with(b"%PDF"));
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

    #[test]
    fn color_keeps_the_layout_of_the_formula() {
        let plain = render_math(r"x + \frac{a}{b}", STYLE, 2.0).expect("vzorec");
        for latex in [
            r"\color{red} x + \frac{a}{b}",
            r"\textcolor{red}{x + \frac{a}{b}}",
        ] {
            assert!(
                render_math(latex, STYLE, 2.0).expect(latex) == plain,
                "{latex}"
            );
        }
    }

    #[test]
    fn root_index_has_no_brackets() {
        let doc = compile(r"\sqrt[3]{x}", STYLE).expect("vzorec");
        let mut text = String::new();
        frame_text(&doc.pages()[0].frame, &mut text);
        assert!(text.contains('3') && !text.contains(['[', ']']), "{text}");
    }

    #[test]
    fn latex_converts_to_the_same_typst_as_upstream_mitex() {
        // Očekávané výstupy dal nezměněný mitex z téhož commitu; s kopiemi mitex-spec
        // a mitex-spec-gen ve `vendor/` musí převádět stejně, tedy načíst stejnou specifikaci.
        let cases = [
            (r"E = mc^2", "E  =  m c ^(2 )"),
            (r"\frac{a}{b}", "frac(a ,b )"),
            (
                r"\sqrt[3]{x} + \sqrt{y}",
                r"mitexsqrt(\[3 \],x ) +  mitexsqrt(y )",
            ),
            (
                r"\sum_{i=1}^{n} \alpha_i \leq \hat{x}",
                "sum _(i = 1 )^(n ) alpha _(i ) <=  hat(x )",
            ),
            (
                "\\begin{pmatrix}\na & b \\\\\nc & d\n\\end{pmatrix}",
                "pmatrix(\na  zws , b  zws ;\nc  zws , d \n)",
            ),
            (
                r"\left( \mathbb{R} \right) \to \infty",
                r"lr(\(  bb(R ) \) ) ->  oo ",
            ),
            (
                r"\frac{\partial f}{\partial x} \not= \hbar",
                "frac(partial  f ,partial  x ) mitexnot(= ) planck ",
            ),
            (r"\lVert x \rVert", "lVert  x  rVert "),
            (r"\text{je-li} \mathscr{L}", "#textmath[je-li]; mathscr(L )"),
            (r"\color{red} x", "#mitexcolor(none, [red])[$ $$x $]"),
        ];
        for (latex, expected) in cases {
            assert_eq!(latex_to_typst(latex).expect(latex), expected, "{latex}");
        }
    }

    fn frame_text(frame: &typst::layout::Frame, out: &mut String) {
        for (_, item) in frame.items() {
            match item {
                typst::layout::FrameItem::Group(group) => frame_text(&group.frame, out),
                typst::layout::FrameItem::Text(text) => out.push_str(&text.text),
                _ => {}
            }
        }
    }

    #[test]
    fn typst_reads_a_csl_style_and_cites_from_it() {
        // Vlastní styl CSL čte citationberg (kopie ve `vendor/`) přes quick-xml.
        let csl = r#"<?xml version="1.0" encoding="utf-8"?>
<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0" default-locale="en-US">
  <info><title>Test</title><id>test</id><updated>2024-01-01T00:00:00+00:00</updated></info>
  <citation><layout prefix="[" suffix="]"><text value="CIT-"/><text variable="title"/></layout></citation>
  <bibliography><layout><text value="BIB-"/><text variable="title"/></layout></bibliography>
</style>"#;
        let yaml = "kniha:\n  type: Book\n  title: Zaklad\n  author: Autor, Adam\n  date: 2020\n";
        let source = format!(
            "#set page(width: 300pt, height: auto)\nText @kniha\n#bibliography(bytes({yaml:?}), style: bytes({csl:?}))\n"
        );
        let world = MathWorld::new(source).expect("svět");
        let doc = typst::compile::<PagedDocument>(&world)
            .output
            .unwrap_or_else(|errors| panic!("{errors:?}"));
        let mut text = String::new();
        for page in doc.pages() {
            frame_text(&page.frame, &mut text);
        }
        assert!(text.contains("CIT-Zaklad"), "{text}");
        assert!(text.contains("BIB-Zaklad"), "{text}");

        let broken = "#bibliography(bytes(\"a:\\n  type: Book\\n  title: X\\n\"), style: bytes(\"<style><nope\"))\n";
        let world = MathWorld::new(broken.to_owned()).expect("svět");
        assert!(
            typst::compile::<PagedDocument>(&world).output.is_err(),
            "poškozené XML stylu je chyba"
        );
    }

    #[test]
    fn broken_formula_reports_an_error_instead_of_panicking() {
        // Nesmí spadnout; výsledek (chyba, nebo shovívavě vysázený text) je věcí převodníku.
        let _ = render_math(r"\frac{a", STYLE, 1.0);
        let _ = render_math(r"\badcmd{", STYLE, 1.0);
        // Tady panikařil mitex 0.2.4.
        assert!(render_math(r"__\limits", STYLE, 1.0).is_err());
        assert!(render_math("", STYLE, 1.0).is_ok() || render_math("", STYLE, 1.0).is_err());
    }
}
