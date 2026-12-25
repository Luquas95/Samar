//! Vzorce v PDF: převod LaTeXu na typst (`mitex`) a definice, které převedený zdroj potřebuje.
//!
//! Slouží jen exportu do PDF, který ještě sází typst. Na obrazovku a do HTML sází vzorce
//! [`crate::math`] bez něj.

use crate::math::MathError;

/// Úvod zdroje: definice pomocných funkcí, které očekává výstup `mitex` (v balíčku `mitex` pro
/// typst jsou, v crate ne). Vychází z `packages/mitex/specs/latex/standard.typ` v repozitáři
/// <https://github.com/mitex-rs/mitex> (Apache-2.0) a proti němu se liší:
///
/// - `\color`, `\textcolor` a `\colorbox` barvu ignorují, vzorec má barvu tématu; `mitexplain`
///   rozbalí tělo, které převodník rozdělí na samostatné rovnice `[$x$$+$$y$]`, jinak by se
///   ztratily mezery kolem operátorů a velikost zlomků,
/// - rámeček `\boxed` a `\fbox` má barvu písma (černý by na tmavém tématu nebyl vidět) a drží se
///   obrysu vzorce, jinak by z něj zlomek nebo popisek šipky přečníval,
/// - `\mathbf` je tučná kurzíva,
/// - `array` sází `math.mat` se svislými čarami, zarovnání celé tabulky určuje první sloupec
///   a `\hline` zahodí už převodník.
///
/// Které vzorce se díky tomu vysází a které ještě ne, drží testy.
pub(super) const PRELUDE: &str = r#"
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
#let mitextext(body) = if body.has("text") {
  body.text
} else if body.has("children") {
  body.children.map(mitextext).sum(default: "")
} else if body.has("body") { mitextext(body.body) } else { "" }
#let mitexarray(arg0: [], ..args) = {
  let columns = mitextext(arg0).clusters()
  let letters = columns.filter(it => it in ("l", "c", "r"))
  let lines = ()
  let count = 0
  for it in columns {
    if it in ("l", "c", "r") { count += 1 }
    if it == "|" and count > 0 and count < letters.len() { lines.push(count) }
  }
  math.mat(
    delim: none,
    align: (l: left, c: center, r: right).at(letters.at(0, default: "c")),
    augment: (vline: lines),
    ..args,
  )
}
#let mathring(body) = math.circle(body)
#let hspace(body) = {
  let length = mitextext(body).replace("−", "-")
  let parts = length.match(regex("^(-?(?:\d+\.?\d*|\.\d+))(em|ex|mu|pt|mm|cm|in)$"))
  if parts != none {
    let units = (em: 1em, ex: 0.43em, mu: 1em / 18, pt: 1pt, mm: 1mm, cm: 1cm, "in": 1in)
    let (number, unit) = parts.captures
    h(float(number) * units.at(unit))
  }
}
"#;

/// Převede LaTeX na zdroj typstu.
pub(super) fn latex_to_typst(latex: &str) -> Result<String, MathError> {
    mitex::convert_math(latex, None).map_err(MathError)
}

/// `aligned(…)` z `mitex` není funkce typstu: zarovnání `&` a zalomení `\` řeší až rovnice,
/// proto se obal odstraní (závorky se hledají s ohledem na vnoření a escapované `\(`).
pub(super) fn unwrap_aligned(typst: &str) -> String {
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

#[cfg(test)]
mod tests {
    use typst_layout::PagedDocument;

    use super::super::pdf::ExportWorld;
    use super::*;
    use crate::math::tests::WORKING;

    #[test]
    fn common_formulas_render_in_pdf() {
        // Jediný vadný vzorec shodí celý dokument.
        let note: String = WORKING
            .iter()
            .map(|latex| format!("$$\n{latex}\n$$\n\n"))
            .collect();
        let pdf = crate::export::to_pdf(&note, "Vzorce", &|_| None).expect("PDF");
        assert!(pdf.starts_with(b"%PDF"));
    }

    #[test]
    fn root_index_has_no_brackets() {
        let body = latex_to_typst(r"\sqrt[3]{x}").expect("převod");
        let world = ExportWorld::new(format!("{PRELUDE}\n$ {body} $"), Vec::new()).expect("svět");
        let doc = typst::compile::<PagedDocument>(&world)
            .output
            .unwrap_or_else(|errors| panic!("{errors:?}"));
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
        let world = ExportWorld::new(source, Vec::new()).expect("svět");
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
        let world = ExportWorld::new(broken.to_owned(), Vec::new()).expect("svět");
        assert!(
            typst::compile::<PagedDocument>(&world).output.is_err(),
            "poškozené XML stylu je chyba"
        );
    }
}
