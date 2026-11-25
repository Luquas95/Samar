//! EPUB: kniha jako seznam kapitol z textových bloků (nadpisy, odstavce, položky seznamů…).
//!
//! Čte se jen text; obrázky a styly se vynechávají. Pořadí kapitol určuje `spine` v OPF.

use roxmltree::{Document, Node};

use crate::ReaderError;
use crate::zip::Zip;

/// Druh textového bloku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// Nadpis úrovně 1–6.
    Heading(u8),
    Paragraph,
    ListItem,
    Quote,
    /// Předformátovaný text (kód).
    Code,
}

/// Blok textu kapitoly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub text: String,
}

/// Kapitola knihy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
}

/// Přečtená kniha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Epub {
    pub title: String,
    pub author: String,
    pub chapters: Vec<Chapter>,
}

const MAX_CHAPTERS: usize = 2000;
/// Nejvíc položek `spine`, které se zpracují (i těch bez textu).
const MAX_ITEMREFS: usize = 5000;
/// Nejvíc rozbalených bajtů všech kapitol dohromady.
const MAX_INFLATED: usize = 64 * 1024 * 1024;

fn local_name<'a>(node: Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

fn xml(text: &str) -> Result<Document<'_>, roxmltree::Error> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    Document::parse_with_options(text, options)
}

/// Pojmenované entity HTML, které XML nezná, nahradí číselnými.
fn numeric_entities(html: &str) -> String {
    let mut out = html.to_owned();
    for (name, code) in [
        ("nbsp", 160),
        ("copy", 169),
        ("hellip", 8230),
        ("mdash", 8212),
        ("ndash", 8211),
        ("laquo", 171),
        ("raquo", 187),
        ("lsquo", 8216),
        ("rsquo", 8217),
        ("ldquo", 8220),
        ("rdquo", 8221),
        ("bdquo", 8222),
        ("times", 215),
        ("middot", 183),
        ("shy", 173),
    ] {
        out = out.replace(&format!("&{name};"), &format!("&#{code};"));
    }
    out
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(Ok(byte)) = text.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16))
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Spojí složku souboru s relativní cestou (`../x`, `./y`).
fn resolve(base_dir: &str, href: &str) -> String {
    let href = percent_decode(href.split('#').next().unwrap_or(href));
    let mut parts: Vec<&str> = base_dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_skipped(name: &str) -> bool {
    matches!(
        name,
        "head" | "script" | "style" | "nav" | "svg" | "audio" | "video"
    )
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "section"
            | "article"
            | "aside"
            | "header"
            | "footer"
            | "main"
            | "ul"
            | "ol"
            | "li"
            | "dl"
            | "dt"
            | "dd"
            | "table"
            | "thead"
            | "tbody"
            | "tr"
            | "td"
            | "th"
            | "blockquote"
            | "pre"
            | "figure"
            | "figcaption"
            | "hr"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "body"
            | "html"
            | "center"
            | "address"
    )
}

/// Text uzlu včetně potomků; `<br>` je nový řádek (mezery řeší `clean`).
fn inline_text(node: Node<'_, '_>, out: &mut String) {
    for child in node.children() {
        if child.is_text() {
            out.push_str(child.text().unwrap_or_default());
        } else if child.is_element() {
            let name = local_name(child);
            if is_skipped(name) {
                continue;
            }
            if name == "br" {
                out.push('\n');
            } else {
                inline_text(child, out);
            }
        }
    }
}

fn clean(text: &str, keep_space: bool) -> String {
    if keep_space {
        return text.trim_matches('\n').to_owned();
    }
    text.split('\n')
        .map(collapse)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn has_block_child(node: Node<'_, '_>) -> bool {
    node.children()
        .any(|c| c.is_element() && is_block(local_name(c)))
}

fn push(out: &mut Vec<Block>, kind: BlockKind, text: String) {
    if !text.is_empty() {
        out.push(Block { kind, text });
    }
}

fn walk(node: Node<'_, '_>, out: &mut Vec<Block>) {
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut Vec<Block>| {
        push(out, BlockKind::Paragraph, clean(run, false));
        run.clear();
    };
    for child in node.children() {
        if child.is_text() {
            run.push_str(child.text().unwrap_or_default());
            continue;
        }
        if !child.is_element() {
            continue;
        }
        let name = local_name(child);
        if is_skipped(name) {
            continue;
        }
        if !is_block(name) {
            if name == "br" {
                run.push('\n');
            } else {
                inline_text(child, &mut run);
            }
            continue;
        }
        flush(&mut run, out);
        let mut text = String::new();
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                inline_text(child, &mut text);
                let level = name.as_bytes()[1] - b'0';
                push(out, BlockKind::Heading(level), clean(&text, false));
            }
            "pre" => {
                inline_text(child, &mut text);
                push(out, BlockKind::Code, clean(&text, true));
            }
            "p" | "dt" | "dd" | "figcaption" | "td" | "th" if !has_block_child(child) => {
                inline_text(child, &mut text);
                push(out, BlockKind::Paragraph, clean(&text, false));
            }
            "li" if !has_block_child(child) => {
                inline_text(child, &mut text);
                push(out, BlockKind::ListItem, clean(&text, false));
            }
            "blockquote" if !has_block_child(child) => {
                inline_text(child, &mut text);
                push(out, BlockKind::Quote, clean(&text, false));
            }
            "hr" => {}
            _ => walk(child, out),
        }
    }
    flush(&mut run, out);
}

/// Bloky textu z XHTML kapitoly.
fn chapter_blocks(html: &str) -> Vec<Block> {
    let prepared = numeric_entities(html);
    let mut blocks = Vec::new();
    match xml(&prepared) {
        Ok(doc) => {
            let root = doc.root_element();
            let body = root
                .children()
                .find(|c| c.is_element() && local_name(*c) == "body")
                .unwrap_or(root);
            walk(body, &mut blocks);
        }
        Err(_) => {
            // Špatně utvořené HTML: aspoň text bez značek.
            let mut text = String::new();
            let mut in_tag = false;
            for c in prepared.chars() {
                match c {
                    '<' => in_tag = true,
                    '>' => {
                        in_tag = false;
                        text.push('\n');
                    }
                    c if !in_tag => text.push(c),
                    _ => {}
                }
            }
            for line in text.lines() {
                push(&mut blocks, BlockKind::Paragraph, collapse(line));
            }
        }
    }
    blocks
}

fn metadata(root: Node<'_, '_>, name: &str) -> String {
    root.descendants()
        .find(|n| n.is_element() && local_name(*n) == name)
        .map(|n| collapse(&n.children().filter_map(|t| t.text()).collect::<String>()))
        .unwrap_or_default()
}

impl Epub {
    pub fn open(bytes: &[u8]) -> Result<Self, ReaderError> {
        let zip = Zip::open(bytes)?;
        let bad_xml = |what: &str| ReaderError(format!("{what} v EPUBu není platné XML."));
        let container = String::from_utf8_lossy(&zip.read("META-INF/container.xml")?).into_owned();
        let container_doc = xml(&container).map_err(|_| bad_xml("META-INF/container.xml"))?;
        let opf_path = container_doc
            .descendants()
            .find(|n| n.is_element() && local_name(*n) == "rootfile")
            .and_then(|n| n.attribute("full-path"))
            .ok_or_else(|| ReaderError("EPUB neuvádí, kde je jeho obsah (OPF).".into()))?
            .to_owned();
        let opf = String::from_utf8_lossy(&zip.read(&opf_path)?).into_owned();
        let opf_doc = xml(&opf).map_err(|_| bad_xml("Soubor OPF"))?;
        let root = opf_doc.root_element();
        let base_dir = opf_path
            .rsplit_once('/')
            .map_or("", |(dir, _)| dir)
            .to_owned();

        let manifest: Vec<(&str, &str)> = root
            .descendants()
            .filter(|n| n.is_element() && local_name(*n) == "item")
            .filter_map(|n| Some((n.attribute("id")?, n.attribute("href")?)))
            .collect();
        let mut chapters = Vec::new();
        let mut inflated = 0;
        let mut seen: Vec<&str> = Vec::new();
        for item in root
            .descendants()
            .filter(|n| n.is_element() && local_name(*n) == "itemref")
            .take(MAX_ITEMREFS)
        {
            if chapters.len() >= MAX_CHAPTERS || inflated > MAX_INFLATED {
                break;
            }
            let Some(idref) = item.attribute("idref") else {
                continue;
            };
            // Každá položka se čte jednou, i když se v `spine` opakuje.
            if seen.contains(&idref) {
                continue;
            }
            seen.push(idref);
            let Some(href) = manifest
                .iter()
                .find(|(id, _)| *id == idref)
                .map(|(_, href)| *href)
            else {
                continue;
            };
            let Ok(data) = zip.read(&resolve(&base_dir, href)) else {
                continue;
            };
            // Rozpočet se počítá z rozbalených dat, ať kapitola dá text, nebo ne.
            inflated += data.len();
            let html = String::from_utf8_lossy(&data).into_owned();
            let blocks = chapter_blocks(&html);
            if blocks.is_empty() {
                continue;
            }
            let title = blocks
                .iter()
                .find_map(|b| matches!(b.kind, BlockKind::Heading(_)).then(|| b.text.clone()))
                .unwrap_or_else(|| format!("Kapitola {}", chapters.len() + 1));
            chapters.push(Chapter { title, blocks });
        }
        if chapters.is_empty() {
            return Err(ReaderError("EPUB neobsahuje žádný čitelný text.".into()));
        }
        Ok(Self {
            title: metadata(root, "title"),
            author: metadata(root, "creator"),
            chapters,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::build;

    const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    const OPF: &str = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Rust &amp; já</dc:title><dc:creator>Jan Novák</dc:creator></metadata><manifest><item id="c1" href="text/kap%201.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="text/kap2.xhtml" media-type="application/xhtml+xml"/><item id="cover" href="cover.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="cover"/><itemref idref="c1"/><itemref idref="c2"/><itemref idref="missing"/></spine></package>"#;
    const CHAPTER1: &str = r#"<?xml version="1.0"?><!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml"><head><title>x</title><style>p{}</style></head><body><h1>První &nbsp;kapitola</h1><p>Ahoj,   <em>světe</em>!<br/>Druhý řádek.</p><ul><li>jedna</li><li>dvě</li></ul><blockquote>Citát</blockquote><pre>fn main() {
    println!();
}</pre><div>Text přímo v divu.<p>A odstavec uvnitř.</p></div></body></html>"#;
    const CHAPTER2: &str = r#"<html><body><h2>Druhá</h2><p>Špatně <b>utvořené<p>HTML"#;

    fn book() -> Vec<u8> {
        build(
            &[
                ("mimetype", b"application/epub+zip"),
                ("META-INF/container.xml", CONTAINER.as_bytes()),
                ("OEBPS/content.opf", OPF.as_bytes()),
                ("OEBPS/text/kap 1.xhtml", CHAPTER1.as_bytes()),
                ("OEBPS/text/kap2.xhtml", CHAPTER2.as_bytes()),
                (
                    "OEBPS/cover.xhtml",
                    b"<html><body><img src=\"c.jpg\"/></body></html>",
                ),
            ],
            true,
        )
    }

    #[test]
    fn reads_metadata_and_chapters_in_spine_order() {
        let epub = Epub::open(&book()).expect("platný");
        assert_eq!(epub.title, "Rust & já");
        assert_eq!(epub.author, "Jan Novák");
        // Obálka bez textu a odkaz na chybějící položku se přeskočí.
        assert_eq!(epub.chapters.len(), 2);
        assert_eq!(epub.chapters[0].title, "První kapitola");
    }

    #[test]
    fn converts_xhtml_into_blocks() {
        let epub = Epub::open(&book()).expect("platný");
        let blocks = &epub.chapters[0].blocks;
        let kinds: Vec<BlockKind> = blocks.iter().map(|b| b.kind).collect();
        assert_eq!(
            kinds,
            [
                BlockKind::Heading(1),
                BlockKind::Paragraph,
                BlockKind::ListItem,
                BlockKind::ListItem,
                BlockKind::Quote,
                BlockKind::Code,
                BlockKind::Paragraph,
                BlockKind::Paragraph,
            ]
        );
        assert_eq!(blocks[1].text, "Ahoj, světe!\nDruhý řádek.");
        assert_eq!(blocks[2].text, "jedna");
        assert!(blocks[5].text.contains("    println!();"));
        assert_eq!(blocks[6].text, "Text přímo v divu.");
        assert_eq!(blocks[7].text, "A odstavec uvnitř.");
    }

    #[test]
    fn broken_html_falls_back_to_plain_text() {
        let epub = Epub::open(&book()).expect("platný");
        let text: Vec<&str> = epub.chapters[1]
            .blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect();
        assert!(text.contains(&"Druhá"));
        assert!(text.iter().any(|t| t.contains("utvořené")));
        assert_eq!(epub.chapters[1].title, "Kapitola 2");
    }

    #[test]
    fn rejects_files_that_are_not_epub() {
        assert!(Epub::open(b"nic").is_err());
        let no_container = build(&[("a.txt", b"x")], false);
        assert!(Epub::open(&no_container).is_err());
        let empty = build(
            &[
                ("META-INF/container.xml", CONTAINER.as_bytes()),
                (
                    "OEBPS/content.opf",
                    br#"<package><manifest/><spine/></package>"#,
                ),
            ],
            false,
        );
        assert!(Epub::open(&empty).is_err());
    }

    #[test]
    fn repeated_and_empty_spine_items_do_not_burn_the_budget() {
        let mut spine = String::new();
        for _ in 0..MAX_ITEMREFS + 100 {
            spine.push_str("<itemref idref=\"c1\"/>");
        }
        let opf = format!(
            r#"<package><manifest><item id="c1" href="a.xhtml"/></manifest><spine>{spine}</spine></package>"#
        );
        let data = build(
            &[
                (
                    "META-INF/container.xml",
                    CONTAINER.replace("OEBPS/content.opf", "o.opf").as_bytes(),
                ),
                ("o.opf", opf.as_bytes()),
                ("a.xhtml", b"<html><body><p>Jednou</p></body></html>"),
            ],
            true,
        );
        let epub = Epub::open(&data).expect("platný");
        assert_eq!(epub.chapters.len(), 1);
    }

    #[test]
    fn resolves_relative_paths() {
        assert_eq!(resolve("OEBPS", "text/a.xhtml#x"), "OEBPS/text/a.xhtml");
        assert_eq!(
            resolve("OEBPS/text", "../img/b%20c.png"),
            "OEBPS/img/b c.png"
        );
        assert_eq!(resolve("", "./a.html"), "a.html");
    }
}
