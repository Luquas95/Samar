//! Režim čtení, osnova a export poznámky (HTML, PDF).
//!
//! Režim čtení (`readingHtml`) i export používají převod z `samar_render::export` jako desktop:
//! vlastní bloky se rozbalí na Markdown výsledku (`toc`, `tasks`, `math`, embedy poznámek),
//! bloky vypnutých modulů zůstanou upozorněním se zdrojem a vypnutý modul Tabulky nechá tabulky
//! textem. Režim čtení navíc dostane čísla řádků úkolů a nadpisů (klikací zaškrtávátka, skok
//! z osnovy) a odkazy, tagy a úkoly jako klikací prvky (viz `samar_render::export::Reading`).

use std::fmt::Write as _;

use samar_core::{Registry, Vault, module_ids};
use samar_md::{Code, Token};
use samar_query::tasks::{Context, TaskQuery, stem_of, task_line};
use samar_render::export::{self, Image, LINE_MARK_END, LINE_MARK_START, Reading, Special};

use crate::dto::{DiagramThemeDto, HeadingDto, ReadingHtmlDto};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};
use crate::text::parse_date;

/// Jak hluboko se rozbalují embedy poznámek v poznámkách (jako na desktopu).
const EMBED_DEPTH: usize = 3;

/// Titulek dokumentu: první nadpis první úrovně mimo frontmatter, jinak název souboru.
pub(crate) fn note_title(text: &str, path: &str) -> String {
    let mut in_frontmatter = text.starts_with("---");
    for (index, line) in text.lines().enumerate() {
        if in_frontmatter {
            if index > 0 && line.trim_end() == "---" {
                in_frontmatter = false;
            }
            continue;
        }
        if let Some(title) = line.strip_prefix("# ") {
            let title = title.trim().trim_end_matches('#').trim();
            if !title.is_empty() {
                return title.to_owned();
            }
        }
    }
    stem_of(path).to_owned()
}

/// Obrázek z vaultu podle cíle odkazu (jako na desktopu, nikdy mimo vault ani z webu).
fn vault_image(vault: &Vault, target: &str) -> Option<Image> {
    if target.contains("://") {
        return None;
    }
    let path = vault.find_file(target)?;
    let extension = export::image_extension(path.to_str()?)?;
    let bytes = std::fs::read(path).ok()?;
    Some(Image { bytes, extension })
}

/// Escapování textu do HTML.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn token_class(token: Token) -> &'static str {
    match token {
        Token::Keyword => "tok-keyword",
        Token::Function => "tok-function",
        Token::Type => "tok-type",
        Token::Constant => "tok-constant",
        Token::Number => "tok-number",
        Token::String => "tok-string",
        Token::Comment => "tok-comment",
        Token::Operator => "tok-operator",
        Token::Property => "tok-property",
        Token::Variable => "tok-variable",
    }
}

/// Zvýraznění bloku kódu stejnými pravidly jako v editoru (`samar_md::Code`); `None` u jazyka,
/// který jádro nezná.
pub(crate) fn highlight_code(language: &str, source: &str) -> Option<String> {
    let mut code = Code::for_info(language)?;
    let mut out = String::with_capacity(source.len() * 2);
    for (index, line) in source.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let (tokens, next) = code.line(line);
        code = next;
        let mut at = 0;
        for (range, token) in tokens {
            let (Some(before), Some(inner)) = (line.get(at..range.start), line.get(range.clone()))
            else {
                continue;
            };
            out.push_str(&escape(before));
            let _ = write!(
                out,
                "<span class=\"{}\">{}</span>",
                token_class(token),
                escape(inner)
            );
            at = range.end;
        }
        out.push_str(&escape(line.get(at..).unwrap_or("")));
    }
    Some(out)
}

/// Značka čísla řádku pro režim čtení.
fn line_mark(line: usize) -> String {
    format!("{LINE_MARK_START}{line}{LINE_MARK_END}")
}

/// Vloží značky čísel řádků na začátek textu úkolů (za `[ ] `) a nadpisů (za `# `), aby je
/// režim čtení mohl udělat klikací a najít.
pub(crate) fn mark_lines(text: &str) -> String {
    let raw_lines: Vec<&str> = text.split('\n').collect();
    let lines: Vec<&str> = raw_lines
        .iter()
        .map(|raw| raw.strip_suffix('\r').unwrap_or(raw))
        .collect();
    let marks = crate::api::editor::document_marks(&lines);
    let mut out = String::with_capacity(text.len() + 16 * marks.len());
    for (number, raw) in raw_lines.iter().enumerate() {
        if number > 0 {
            out.push('\n');
        }
        let line = lines.get(number).copied().unwrap_or("");
        let ending = &raw[line.len()..];
        let info = marks.get(number).and_then(Option::as_ref);
        let insert = info.and_then(|marks| {
            if let Some(task) = &marks.task {
                let end = task.range.end;
                return Some(match line.get(end..) {
                    Some(rest) if rest.starts_with(' ') => (end + 1, line_mark(number)),
                    _ => (end, format!(" {}", line_mark(number))),
                });
            }
            marks.heading?;
            // Za odsazením a značkami citace, u ATX ještě za `#` a mezerami.
            let quoted = line.len() - line.trim_start_matches(['>', ' ', '\t']).len();
            let rest = &line[quoted..];
            let hashes = rest.len() - rest.trim_start_matches('#').len();
            let after = &rest[hashes..];
            let spaces = if hashes > 0 {
                after.len() - after.trim_start_matches([' ', '\t']).len()
            } else {
                0
            };
            Some((quoted + hashes + spaces, line_mark(number)))
        });
        match insert {
            Some((at, mark)) if line.is_char_boundary(at) => {
                out.push_str(&line[..at]);
                out.push_str(&mark);
                out.push_str(&line[at..]);
            }
            _ => out.push_str(line),
        }
        out.push_str(ending);
    }
    out
}

/// Co se z nastavení vaultu potřebuje k rozbalení bloků.
struct Expansion<'s> {
    state: &'s VaultState,
    registry: Registry,
    /// Dnešek pro bloky `tasks` (`None` = bloky `tasks` se nevyhodnotí).
    today: Option<jiff::civil::Date>,
}

impl Expansion<'_> {
    fn on(&self, id: &str) -> bool {
        self.registry.is_enabled(id)
    }

    /// Text s rozbalenými bloky a embedy (a tabulkami jako textem bez modulu Tabulky).
    fn expand(&self, note: &str, text: &str, depth: usize) -> String {
        let mut expand = |special: Special<'_>| match special {
            Special::Block { language, source } => self.block(note, text, language, source),
            Special::Embed { target } if depth < EMBED_DEPTH => {
                self.embed(note, text, target, depth)
            }
            Special::Embed { .. } => None,
        };
        if self.on(module_ids::TABLES) {
            export::expand_blocks(text, &[], &mut expand)
        } else {
            export::expand_blocks(&export::tables_as_text(text), &[], &mut expand)
        }
    }

    fn block(&self, note: &str, text: &str, language: &str, source: &str) -> Option<String> {
        match language {
            "math" if self.on(module_ids::MATH) => Some(format!("$$\n{}\n$$", source.trim())),
            "toc" if self.on(module_ids::TOC) => Some(toc_markdown(text, source)),
            "tasks" if self.on(module_ids::TASKS) => self.tasks_markdown(note, source),
            _ => None,
        }
    }

    /// Výsledek bloku `tasks` jako seznam úkolů se skupinami (jako export na desktopu).
    fn tasks_markdown(&self, note: &str, source: &str) -> Option<String> {
        let today = self.today?;
        let (options, mut warnings) = lock(&self.state.config).config.task_options();
        let statuses = crate::api::tasks::statuses_of(&options, &mut warnings);
        let tasks = lock(&self.state.index).tasks(false).ok()?;
        let context = Context {
            today,
            file: Some(note),
            statuses: &statuses,
        };
        let query = TaskQuery::parse(source, &context);
        let mut out = String::new();
        for error in &query.errors {
            let _ = write!(out, "> **Chyba dotazu:** {error}\n\n");
        }
        let result = query.run(&tasks, &context);
        let mut previous: Vec<String> = Vec::new();
        for group in &result.groups {
            let common = previous
                .iter()
                .zip(group.names.iter())
                .take_while(|(a, b)| a == b)
                .count();
            for (level, name) in group.names.iter().enumerate().skip(common) {
                let marks = "#".repeat((level + 4).min(6));
                let _ = write!(out, "\n{marks} {name}\n\n");
            }
            previous.clone_from(&group.names);
            for index in &group.tasks {
                let Some(task) = tasks.get(*index) else {
                    continue;
                };
                let _ = write!(out, "- [{}] {}", task.status, task_line(task, &query));
                if !query.hide_backlink {
                    let name = stem_of(&task.path);
                    match &task.heading {
                        Some(heading) => {
                            let _ = write!(out, " ({name} › {heading})");
                        }
                        None => {
                            let _ = write!(out, " ({name})");
                        }
                    }
                }
                out.push('\n');
            }
        }
        if !query.hide_count {
            let total = result.total;
            let noun = match total {
                1 => "úkol",
                2..=4 => "úkoly",
                _ => "úkolů",
            };
            let _ = write!(out, "\n*{total} {noun}*\n");
        }
        Some(out)
    }

    /// Obsah embedu `![[cíl#nadpis]]` jako citace s titulkem; `None`, když poznámka chybí.
    fn embed(&self, note: &str, text: &str, target: &str, depth: usize) -> Option<String> {
        let (file, fragment) = match target.split_once('#') {
            Some((file, fragment)) => (file.trim(), Some(fragment.trim())),
            None => (target.trim(), None),
        };
        let vault = &self.state.vault;
        let (path, source) = if file.is_empty() {
            (note.to_owned(), text.to_owned())
        } else {
            let found = vault
                .find_file(file)
                .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
                .or_else(|| vault.find_file(&format!("{file}.md")))?;
            let relative = vault.relative(&found)?;
            let raw = std::fs::read_to_string(&found).ok()?;
            (relative, samar_core::TextFormat::decode(&raw).0)
        };
        let doc = samar_md::parse(&source);
        let body_start = doc.frontmatter.as_ref().map_or(0, |f| f.range.end);
        let range = fragment
            .and_then(|fragment| match fragment.strip_prefix('^') {
                Some(block) => samar_md::block_range(&doc, &source, block),
                None => samar_md::section_range(&doc, &source, fragment),
            })
            .unwrap_or(body_start..source.len());
        let excerpt = source.get(range)?.trim();
        let inner = self.expand(&path, excerpt, depth + 1);
        let title = match fragment {
            Some(fragment) => format!("{} › {fragment}", stem_of(&path)),
            None => stem_of(&path).to_owned(),
        };
        Some(export::quoted(&title, &inner))
    }
}

/// Obsah bloku `toc` jako seznam nadpisů poznámky.
fn toc_markdown(text: &str, source: &str) -> String {
    let options = samar_md::TocOptions::parse(source.lines());
    let headings: Vec<(usize, u8, String)> = samar_md::parse(text)
        .headings
        .into_iter()
        .map(|h| (text[..h.range.start].matches('\n').count(), h.level, h.text))
        .collect();
    let items = samar_md::toc_items(&headings, &options);
    let mut out = String::new();
    if let Some(title) = &options.title {
        let _ = write!(out, "**{title}**\n\n");
    }
    if items.is_empty() {
        out.push_str("*Poznámka nemá nadpisy.*\n");
    }
    for item in items {
        let text = item
            .text
            .replacen(". ", "\\. ", usize::from(options.ordered));
        let _ = writeln!(out, "{}- {text}", "  ".repeat(item.depth));
    }
    out
}

fn expansion(state: &VaultState, today: Option<jiff::civil::Date>) -> Expansion<'_> {
    let registry = crate::api::modules::configured(&lock(&state.config).config);
    Expansion {
        state,
        registry,
        today,
    }
}

/// `readingHtml()`: poznámka jako fragment HTML pro režim čtení. `theme` = barvy tématu aplikace
/// (diagramy), `color` = ARGB barvy textu (vzorce), `today` = `YYYY-MM-DD` pro bloky `tasks`.
pub fn reading_html(
    state: &VaultState,
    path: &str,
    text: &str,
    theme: &DiagramThemeDto,
    color: i32,
    today: &str,
) -> FfiResult<ReadingHtmlDto> {
    let today = parse_date(today)?;
    let expansion = expansion(state, Some(today));
    let marked = mark_lines(text);
    let expanded = expansion.expand(path, &marked, 0);
    let [_, r, g, b] = color.to_be_bytes();
    let images = |target: &str| vault_image(&state.vault, target);
    let highlight = |language: &str, source: &str| highlight_code(language, source);
    let reading = Reading {
        images: &images,
        dark: theme.dark,
        diagram_theme: Some(crate::api::render::theme_of(theme)),
        text_color: [r, g, b],
        mermaid: expansion.on(module_ids::MERMAID),
        math: expansion.on(module_ids::MATH),
        code: Some(&highlight),
    };
    Ok(ReadingHtmlDto {
        html: export::to_reading_html(&expanded, &reading),
    })
}

/// `headings()`: nadpisy poznámky pro osnovu (řádek od 0, úroveň, text bez značek).
pub fn headings(text: &str) -> Vec<HeadingDto> {
    samar_md::parse(text)
        .headings
        .into_iter()
        .map(|heading| HeadingDto {
            line: text[..heading.range.start.min(text.len())]
                .matches('\n')
                .count(),
            level: heading.level,
            text: heading.text,
        })
        .collect()
}

/// `exportHtml()`: samostatný dokument HTML (světlý, obrázky vložené) se stejným rozbalením
/// bloků jako export na desktopu. Bloky `tasks` se v exportu vyhodnotí s dneškem `today`.
pub fn export_html(state: &VaultState, path: &str, text: &str, today: &str) -> FfiResult<String> {
    let today = parse_date(today)?;
    let expanded = expansion(state, Some(today)).expand(path, text, 0);
    let images = |target: &str| vault_image(&state.vault, target);
    Ok(export::to_html_document(
        &expanded,
        &note_title(text, path),
        &images,
    ))
}

/// `exportPdf()`: PDF poznámky (sazba typst), bloky rozbalené jako u [`export_html`].
pub fn export_pdf(state: &VaultState, path: &str, text: &str, today: &str) -> FfiResult<Vec<u8>> {
    let today = parse_date(today)?;
    let expanded = expansion(state, Some(today)).expand(path, text, 0);
    let images = |target: &str| vault_image(&state.vault, target);
    export::to_pdf(&expanded, &note_title(text, path), &images).map_err(|error| {
        FfiError::new(
            ErrorCode::Render,
            format!("PDF se nepodařilo vysázet: {}", error.0),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    const AMOLED: DiagramThemeDto = DiagramThemeDto {
        dark: true,
        background: 0xFF00_0000_u32 as i32,
        text: 0xFF00_AA00_u32 as i32,
        muted: 0xFF00_7700_u32 as i32,
        accent: 0xFF00_FF00_u32 as i32,
    };

    const LIGHT: DiagramThemeDto = DiagramThemeDto {
        dark: false,
        background: 0xFFFB_F7F0_u32 as i32,
        text: 0xFF4A_4038_u32 as i32,
        muted: 0xFF8F_8272_u32 as i32,
        accent: 0xFFC2_552D_u32 as i32,
    };

    fn m(line: usize) -> String {
        line_mark(line)
    }

    #[test]
    fn task_and_heading_lines_get_line_marks() {
        // Nadpis v citaci jádro jako nadpis nehlásí: značku nedostane (skok z osnovy pak vede
        // na nejbližší předchozí značku).
        let text = "# Nadpis\n\n- [ ] úkol\n- [x]\n> ## V citaci\nText\n===\n```\n- [ ] kód\n```\n";
        let marked = mark_lines(text);
        let expected = format!(
            "# {}Nadpis\n\n- [ ] {}úkol\n- [x] {}\n> ## V citaci\n{}Text\n===\n```\n- [ ] kód\n```\n",
            m(0),
            m(2),
            m(3),
            m(5)
        );
        assert_eq!(marked, expected);
        assert_eq!(
            mark_lines("a\r\n- [ ] b\r\n"),
            format!("a\r\n- [ ] {}b\r\n", m(1))
        );
    }

    #[test]
    fn reading_html_has_interactive_tasks_headings_and_expanded_blocks() {
        let vault = TestVault::new(&[
            ("Jiná.md", "# Jiná\n\nObsah jiné poznámky.\n"),
            ("a.md", ""),
        ]);
        let text = "# Úvod\n\n- [ ] úkol #práce\n\n```toc\n```\n\n![[Jiná]]\n\n```rust\nfn main() {}\n```\n";
        let html = reading_html(
            &vault.state,
            "a.md",
            text,
            &AMOLED,
            0xFF00_AA00_u32 as i32,
            "2026-12-18",
        )
        .expect("čtení")
        .html;
        assert!(html.contains("<h1 data-line=\"0\">Úvod</h1>"), "{html}");
        assert!(html.contains("class=\"task\" data-line=\"2\""), "{html}");
        assert!(html.contains("href=\"samar-tag:pr%C3%A1ce\""), "{html}");
        assert!(html.contains("Obsah jiné poznámky."), "{html}");
        assert!(
            html.contains("<span class=\"tok-keyword\">fn</span>"),
            "{html}"
        );
        assert!(!html.contains(LINE_MARK_START), "{html}");
    }

    #[test]
    fn disabled_modules_leave_blocks_as_source_in_reading_mode() {
        let vault = TestVault::new(&[("a.md", "")]);
        vault.configure("[modules]\ntoc = false\nmermaid = false\n");
        let text = "```toc\n```\n\n```mermaid\ngraph TD\n  A-->B\n```\n";
        let html = reading_html(&vault.state, "a.md", text, &LIGHT, 0, "2026-12-18")
            .expect("čtení")
            .html;
        assert!(html.contains("Blok <code>toc</code>"), "{html}");
        assert!(!html.contains("<figure"), "{html}");
    }

    #[test]
    fn headings_have_lines_levels_and_plain_text() {
        let list = headings("---\na: 1\n---\n# Jedna\n\ntext\n## **Dvě**\nTři\n---\n");
        let summary: Vec<(usize, u8, &str)> = list
            .iter()
            .map(|h| (h.line, h.level, h.text.as_str()))
            .collect();
        assert_eq!(summary[..2], [(3, 1, "Jedna"), (6, 2, "Dvě")]);
    }

    #[test]
    fn export_produces_a_titled_document_and_a_pdf() {
        let vault = TestVault::new(&[("a.md", "")]);
        let html = export_html(
            &vault.state,
            "složka/Plán.md",
            "Text bez nadpisu\n",
            "2026-12-18",
        )
        .expect("html");
        assert!(html.contains("<title>Plán</title>"), "{html}");
        let pdf = export_pdf(&vault.state, "a.md", "# A\n\nText\n", "2026-12-18").expect("pdf");
        assert!(pdf.starts_with(b"%PDF"));
    }
}
