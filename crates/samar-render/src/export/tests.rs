use super::*;

/// 1×1 PNG.
fn png() -> Vec<u8> {
    resvg::tiny_skia::Pixmap::new(1, 1)
        .and_then(|pixmap| pixmap.encode_png().ok())
        .expect("PNG")
}

fn images(target: &str) -> Option<Image> {
    (target == "obr.png").then(|| Image {
        bytes: png(),
        extension: "png".to_owned(),
    })
}

fn no_images(_: &str) -> Option<Image> {
    None
}

const NOTE: &str = "---\ntags: [a]\n---\n# Nadpis\n\nText s **tučným**, ==zvýrazněním== a [[Odkaz|aliasem]].\n\
%% skrytý komentář %%\n\n> [!tip] Rada\n> Obsah calloutu\n\n- [ ] úkol\n- [x] hotovo\n\n\
| A | B |\n|:-|-:|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n\nVzorec $x^2$ a pozn.[^1]\n\n\
![[obr.png|50]]\n\n[^1]: Poznámka pod čarou.\n";

#[test]
fn comments_disappear_and_callout_headers_are_marked() {
    let prepared =
        prepare("a %% x %% b\n%%\nskryto\n%%\n> [!Note]- Titul\n> tělo\n```\n%% kód %%\n```\n");
    assert!(prepared.starts_with("a  b\n"));
    assert!(!prepared.contains("skryto"));
    assert!(prepared.contains(&format!("> {CALLOUT}note{CALLOUT_END}Titul\n>\n> tělo")));
    assert!(prepared.contains("%% kód %%"), "kód zůstane");
}

#[test]
fn html_has_every_part_of_the_note() {
    let html = to_html_fragment(NOTE, &images);
    assert!(!html.contains("tags:"), "frontmatter");
    assert!(html.contains("<h1>Nadpis</h1>"));
    assert!(html.contains("<strong>tučným</strong>"));
    assert!(html.contains("<mark class=\"samar-mark\">zvýrazněním</mark>"));
    assert!(html.contains("<span class=\"internal-link\">aliasem</span>"));
    assert!(!html.contains("komentář"));
    assert!(html.contains("class=\"callout\" data-callout=\"tip\""));
    assert!(html.contains("<div class=\"callout-title\">Rada</div>"));
    assert!(html.contains("Obsah calloutu"));
    assert!(html.contains("type=\"checkbox\""));
    assert!(html.contains("<table>") && html.contains("style=\"text-align: right\""));
    assert!(html.contains("<code class=\"language-rust\">fn main() {}"));
    assert!(html.contains("class=\"math\" src=\"data:image/png;base64,"));
    assert!(html.contains("<img src=\"data:image/png;base64,iVBOR"));
    assert!(html.contains("width=\"50\""));
    assert!(html.contains("Poznámka pod čarou."));
}

#[test]
fn html_document_has_a_title_and_style() {
    let doc = to_html_document("# A", "Plán <1>", &no_images);
    assert!(doc.starts_with("<!DOCTYPE html>"));
    assert!(doc.contains("<title>Plán &lt;1&gt;</title>"));
    assert!(doc.contains("<style>"));
    // Chybějící obrázek se ukáže jako název.
    let missing = to_html_fragment("![[chybi.png]]", &no_images);
    assert!(missing.contains("chybi.png") && !missing.contains("<img"));
}

#[test]
fn mermaid_becomes_inline_svg() {
    let html = to_html_fragment("```mermaid\ngraph TD\nA-->B\n```\n", &no_images);
    assert!(html.contains("<figure class=\"mermaid\"><svg"), "{html}");
    let (source, files) = to_typst("```mermaid\ngraph TD\nA-->B\n```\n", "x", &no_images);
    assert!(source.contains("#image(\"samar-diagram-0.svg\""));
    assert_eq!(files.len(), 1);
}

#[test]
fn typst_source_keeps_note_text_inside_string_literals() {
    let (source, _) = to_typst(
        "# #set page(width: 1cm) \"x\" \\\n\nText ] [ $ * _ # <mark>a</mark>",
        "T",
        &no_images,
    );
    assert!(source.contains("#heading(level: 1)[#\"#set page(width: 1cm) \\\"x\\\" \\\\\"]"));
    // Cizí `<mark>` se do PDF nepřenese a nezavře žádnou závorku.
    assert!(source.contains("#\"Text ] [ $ * _ # a\""), "{source}");
}

#[test]
fn whole_note_compiles_to_pdf() {
    let pdf = to_pdf(NOTE, "Nadpis", &images).expect("PDF");
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() > 1000);
}

#[test]
fn every_fixture_note_compiles_to_pdf_and_html() {
    fn notes(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("fixtures").flatten() {
            let path = entry.path();
            if path.is_dir() {
                notes(&path, out);
            } else if path.extension().is_some_and(|e| e == "md") {
                out.push(path);
            }
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let mut paths = Vec::new();
    notes(&dir, &mut paths);
    assert!(paths.len() > 20);
    for path in paths {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(&path).expect("poznámka");
        let pdf = to_pdf(&text, &name, &no_images);
        assert!(
            pdf.is_ok(),
            "{name}: {pdf:?}\n{}",
            to_typst(&text, &name, &no_images).0
        );
        assert!(to_html_document(&text, &name, &no_images).contains("<article>"));
    }
}

#[test]
fn base64_matches_rfc_4648() {
    assert_eq!(html::base64(b""), "");
    assert_eq!(html::base64(b"f"), "Zg==");
    assert_eq!(html::base64(b"fo"), "Zm8=");
    assert_eq!(html::base64(b"foo"), "Zm9v");
    assert_eq!(html::base64(b"foobar"), "Zm9vYmFy");
}

#[test]
fn task_lists_have_checkboxes_instead_of_bullets() {
    let (source, _) = to_typst(
        "- [x] a\n- [ ] b\n\n* c\n\n- [ ] d\n\n  volný\n",
        "T",
        &no_images,
    );
    assert_eq!(source.matches("#list(marker: [], ").count(), 2, "{source}");
    assert_eq!(source.matches("#list(").count(), 3, "{source}");
}

#[test]
fn html_from_the_note_and_unsafe_links_never_become_markup() {
    let note = "<script>alert(1)</script>\n\nText <img src=x onerror=alert(1)> a<br>b\n\n\
                [zlo](javascript:alert(1)) [web](https://example.com) [kotva](#a) \
                [data](data:text/html,x)\n\n```mermaid\ngraph LR\n  A[\"<script>x</script>\"] --> B\n```\n";
    let html = to_html_fragment(note, &no_images);
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("<img src=x"), "{html}");
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{html}"
    );
    assert!(html.contains("a<br>b"), "{html}");
    assert!(
        !html.contains("href=\"javascript:") && !html.contains("href=\"data:"),
        "{html}"
    );
    assert!(html.contains("href=\"https://example.com\"") && html.contains("href=\"#a\""));
    let (source, _) = to_typst(note, "T", &no_images);
    assert!(
        !source.contains("#link(\"javascript:")
            && source.contains("#link(\"https://example.com\")")
    );
}

#[test]
fn only_safe_link_schemes_pass() {
    for ok in [
        "https://a.cz",
        "mailto:a@b.cz",
        "#kotva",
        "Složka/a.md",
        "a.md?x=1:2",
    ] {
        assert!(safe_link(ok), "{ok}");
    }
    for bad in [
        "javascript:alert(1)",
        " JavaScript:x",
        "data:text/html,x",
        "file:///etc/passwd",
        "vbscript:x",
        "obsidian://open",
    ] {
        assert!(!safe_link(bad), "{bad}");
    }
}

#[test]
fn custom_blocks_and_note_embeds_are_replaced_by_the_callers_markdown() {
    let text = "# A\n\n```toc\nminLevel: 2\n```\n\n```rust\n```tasks\n```\n\n![[Jiná#Část|x]]\n\
![[obr.png]]\n\n```query\nnic\n```\n";
    let mut seen = Vec::new();
    let mut expand = |special: Special<'_>| {
        seen.push(format!("{special:?}"));
        match special {
            Special::Block {
                language: "toc", ..
            } => Some("- A".to_owned()),
            Special::Embed { target } => Some(quoted(target, "obsah")),
            _ => None,
        }
    };
    let out = expand_blocks(text, &[], &mut expand);
    assert_eq!(
        seen,
        [
            "Block { language: \"toc\", source: \"minLevel: 2\\n\" }",
            "Embed { target: \"Jiná#Část\" }",
            "Block { language: \"query\", source: \"nic\\n\" }",
        ],
        "kód v bloku rust a obrázek zůstanou"
    );
    assert!(out.contains("\n- A\n"), "{out}");
    assert!(out.contains("```rust\n```tasks\n```\n"), "{out}");
    assert!(out.contains("> **Jiná#Část**\n>\n> obsah\n"), "{out}");
    assert!(out.contains("![[obr.png]]"), "{out}");
    // Co volající nedodá, má upozornění a zdroj.
    assert!(out.contains("**Blok `query`:**"), "{out}");
    assert!(out.contains("```query\nnic\n```\n"), "{out}");
    let html = to_html_fragment(&out, &no_images);
    assert!(html.contains("<blockquote>"), "{html}");
}

#[test]
fn tables_stay_text_when_the_tables_module_is_off() {
    let text = "Úvod\n\n| A | B |\n|:-|-:|\n| 1 | 2 |\n\nDál\n\n> | C |\n> | --- |\n\n\
```\n| x |\n| - |\n```\n";
    let out = tables_as_text(text);
    assert_eq!(
        out,
        "Úvod\n\n| A | B |\\\n\\|:-\\|-:\\|\\\n| 1 | 2 |\n\nDál\n\n> | C |\\\n> \\| --- \\|\n\n\
```\n| x |\n| - |\n```\n",
        "kód zůstane beze změny"
    );
    let html = to_html_fragment(&out, &no_images);
    assert!(!html.contains("<table"), "{html}");
    assert!(html.contains("| A | B |<br />"), "{html}");
    // Se zapnutým modulem (bez převodu) je to tabulka.
    assert!(to_html_fragment(text, &no_images).contains("<table"));
}
