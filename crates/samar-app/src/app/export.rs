//! Export aktivní poznámky do PDF a HTML, kopírování jako HTML a tisk (modul `export`, ADR 0046).

use std::path::PathBuf;

use iced::Task;
use samar_core::Vault;
use samar_query::tasks::{Context, TaskQuery, stem_of, task_line};
use samar_render::export::{self, Image, Special};
use samar_script::{Card, Inline, Node};

use super::diagram::{default_name, with_single_extension};
use super::{Message, Samar};
use crate::editor_view::{CYCLE_WARNING, ChainLink, EmbedKey, is_cycle};

/// Co s poznámkou udělat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteExport {
    Pdf,
    Html,
    /// HTML do schránky (vložení do e-mailu nebo dokumentu).
    CopyHtml,
    /// PDF do dočasné složky a otevření v prohlížeči PDF, odkud jde vytisknout.
    Print,
}

/// Titulek dokumentu: první nadpis první úrovně, jinak název souboru.
pub(crate) fn note_title(text: &str, stem: &str) -> String {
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
    stem.to_owned()
}

/// Obrázek z vaultu podle cíle odkazu (stejné hledání jako v editoru, `Vault::find_file`).
fn vault_image(vault: &Vault, target: &str) -> Option<Image> {
    if target.contains("://") {
        return None;
    }
    let path = vault.find_file(target)?;
    let extension = export::image_extension(path.to_str()?)?;
    let bytes = std::fs::read(path).ok()?;
    Some(Image { bytes, extension })
}

/// Vysází poznámku podle druhu exportu (blokuje, volá se mimo hlavní vlákno). `page` = HTML
/// v barvách tématu, jinak papírově.
fn render(
    kind: NoteExport,
    text: &str,
    title: &str,
    vault: &Vault,
    page: Option<&export::Page>,
) -> Result<Vec<u8>, String> {
    let images = |target: &str| vault_image(vault, target);
    match kind {
        NoteExport::Pdf | NoteExport::Print => export::to_pdf(text, title, &images)
            .map_err(|e| format!("PDF se nepodařilo vysázet: {e}")),
        NoteExport::Html => Ok(export::to_html_page(text, title, &images, page).into_bytes()),
        NoteExport::CopyHtml => Ok(export::to_html_fragment(text, &images).into_bytes()),
    }
}

/// Výsledek exportu pro oznámení.
#[derive(Debug, Clone)]
pub(crate) enum Exported {
    Saved(PathBuf),
    Copied,
    Printing(PathBuf),
    Cancelled,
}

/// Uloží PDF k tisku do nového souboru jen pro uživatele: ve složce běhu (`XDG_RUNTIME_DIR`,
/// práva 0700), jinak v dočasné složce. Soubor vzniká výhradně (`O_EXCL`, práva 0600), takže
/// cizí soubor ani symbolický odkaz se stejným názvem nic nepřepíše.
fn print_file(name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let stem = std::path::Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("poznamka");
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{stem}-tisk-"))
        .suffix(".pdf")
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    let (_, path) = file.keep().map_err(|e| e.error)?;
    Ok(path)
}

async fn run(
    kind: NoteExport,
    text: String,
    title: String,
    vault: Vault,
    name: String,
    page: Option<export::Page>,
) -> Result<Exported, String> {
    let bytes = render(kind, &text, &title, &vault, page.as_ref())?;
    // Android nemá, čím PDF k tisku otevřít: tisk tam uloží PDF stejně jako export.
    let kind = if cfg!(target_os = "android") && kind == NoteExport::Print {
        NoteExport::Pdf
    } else {
        kind
    };
    match kind {
        NoteExport::Pdf | NoteExport::Html => {
            let extension = if kind == NoteExport::Pdf {
                "pdf"
            } else {
                "html"
            };
            let Some(path) =
                crate::dialogs::save_file("Exportovat poznámku", &name, extension).await
            else {
                return Ok(Exported::Cancelled);
            };
            let path = with_single_extension(path, extension);
            std::fs::write(&path, bytes).map_err(|e| {
                format!(
                    "Export se nepodařilo uložit: {}",
                    samar_core::io_message(&e)
                )
            })?;
            Ok(Exported::Saved(path))
        }
        NoteExport::CopyHtml => {
            let html = String::from_utf8_lossy(&bytes);
            crate::system::copy_html(&html)?;
            Ok(Exported::Copied)
        }
        NoteExport::Print => {
            let path = print_file(&name, &bytes)
                .map_err(|e| format!("Tisk: {}", samar_core::io_message(&e)))?;
            crate::system::open_generated(&path)?;
            Ok(Exported::Printing(path))
        }
    }
}

impl Samar {
    /// Spustí export aktivní poznámky na pozadí.
    pub(super) fn export_note(&mut self, kind: NoteExport) -> Task<Message> {
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let Some(note) = workspace.note().map(|n| n.relative().to_owned()) else {
            self.notice = Some("Export: není otevřená žádná poznámka.".into());
            return Task::none();
        };
        let vault = workspace.vault().clone();
        let text = self.editor.editor().text();
        let stem = std::path::Path::new(&note)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("poznamka")
            .to_owned();
        let title = note_title(&text, &stem);
        let text = self.export_text(&note, &text);
        let extension = if kind == NoteExport::Html {
            "html"
        } else {
            "pdf"
        };
        let name = default_name(Some(&note), extension);
        self.inform(match kind {
            NoteExport::Print => "Připravuji tisk…",
            NoteExport::CopyHtml => "Kopíruji jako HTML…",
            _ => "Exportuji poznámku…",
        });
        let page =
            (kind == NoteExport::Html && self.html_in_theme_colors()).then(|| self.export_page());
        Task::perform(
            run(kind, text, title, vault, name, page),
            Message::NoteExported,
        )
    }

    /// Má se HTML exportovat v barvách tématu (`export.html-theme`)?
    fn html_in_theme_colors(&self) -> bool {
        self.workspace.as_ref().is_some_and(|workspace| {
            workspace
                .layers()
                .value(&super::modules::html_theme_setting())
                .0
                == samar_core::settings::Value::Bool(true)
        })
    }

    /// Barvy stránky HTML z aktuálního tématu.
    pub(super) fn export_page(&self) -> export::Page {
        let colors = &self.theme.colors;
        let rgb = |c: samar_theme::Rgba| [c.r, c.g, c.b];
        export::Page {
            background: rgb(colors.bg),
            text: rgb(colors.fg),
            heading: rgb(colors.heading),
            muted: rgb(colors.muted),
            accent: rgb(colors.accent),
            border: rgb(colors.border),
            surface: rgb(colors.surface),
            diagram: self.diagram_theme(),
        }
    }

    /// Oznámení o výsledku exportu.
    pub(super) fn note_exported(&mut self, result: Result<Exported, String>) {
        match result {
            Ok(Exported::Saved(path)) => self.inform(format!("Exportováno do {}", path.display())),
            Ok(Exported::Copied) => self.inform("Poznámka je ve schránce jako HTML."),
            Ok(Exported::Printing(path)) => self.inform(format!(
                // Systém otevření jen převezme (přes portál uspěje, i když prohlížeč PDF
                // chybí); hláška proto neslibuje otevřené okno a říká, kde PDF najít.
                "PDF k tisku předáno prohlížeči PDF; kdyby se neotevřelo, je v {}.",
                path.display()
            )),
            Ok(Exported::Cancelled) => self.info = None,
            Err(error) => {
                self.info = None;
                self.notice = Some(error);
            }
        }
    }
}

/// Kolik úrovní embedů v embedech export rozbalí.
const EMBED_DEPTH: usize = 3;

impl Samar {
    /// Text poznámky `note` pro export: vlastní bloky (`tasks`, `toc`, `query`, `columns`…)
    /// a embedy poznámek nahrazené Markdownem jejich výsledku, jak ho ukazuje Live Preview.
    pub(super) fn export_text(&self, note: &str, text: &str) -> String {
        let root = ChainLink {
            note: ChainLink::note_path(note),
            heading: None,
            block: None,
        };
        self.expand_for_export(note, text, &[root])
    }

    /// `chain`: řetěz embedů od exportované poznámky po `note` (jako v Live Preview); podle něj
    /// se pozná cyklus a hloubka.
    fn expand_for_export(&self, note: &str, text: &str, chain: &[ChainLink]) -> String {
        // Stejná kontrola jako v editoru (`Env::blocks` a `Env::extensions`): blok se vyhodnotí,
        // jen když ho vykresluje zapnutý modul. Vypnutý modul je pojistka uživatele (třeba proti
        // skriptům z cizího vaultu), takže blok zůstane jako upozornění a zdroj.
        let blocks = self.modules.blocks();
        let extensions_on = self.module_on(super::modules::EXTENSIONS);
        let extra: Vec<&str> = self
            .extensions
            .languages
            .iter()
            .filter(|_| extensions_on)
            .map(String::as_str)
            .collect();
        let mut expand = |special: Special<'_>| match special {
            Special::Block { language, source } => {
                if blocks.contains(language) || extra.contains(&language) {
                    self.export_block(note, text, language, source)
                } else {
                    None
                }
            }
            Special::Embed { target } if chain.len() <= EMBED_DEPTH => {
                self.export_embed(note, text, target, chain)
            }
            Special::Embed { .. } => None,
        };
        // Vypnutý modul Tabulky nechá tabulky poznámky textem jako v editoru; tabulky ve výstupu
        // bloků (skripty, Dataview) kreslí bloky samy, ty zůstanou.
        if self.module_on(super::modules::TABLES) {
            export::expand_blocks(text, &extra, &mut expand)
        } else {
            export::expand_blocks(&export::tables_as_text(text), &extra, &mut expand)
        }
    }

    /// Markdown výsledku vlastního bloku, jehož modul je zapnutý (ověří `expand_for_export`);
    /// `None` = export ukáže upozornění a zdroj.
    fn export_block(&self, note: &str, text: &str, language: &str, source: &str) -> Option<String> {
        match language {
            "math" => Some(format!("$$\n{}\n$$", source.trim())),
            "toc" => Some(toc_markdown(text, source)),
            "tasks" => Some(self.tasks_markdown(note, source)),
            _ if samar_script::STATIC_BLOCKS.contains(&language) => {
                let markdown = match samar_script::static_nodes(language, source) {
                    Ok(nodes) => nodes_markdown(&nodes),
                    Err(error) => format!("> **Chyba bloku `{language}`:** {error}"),
                };
                Some(markdown)
            }
            _ => {
                // Klíč jako v editoru (`script_key`): jazyk, konec řádku, řádky bloku.
                let lines = source.strip_suffix('\n').unwrap_or(source);
                let key = format!("{language}\n{lines}");
                let view = self.script_output(note, &key);
                if view == crate::editor_view::ScriptView::pending() {
                    return None;
                }
                let mut out = nodes_markdown(&view.nodes);
                if let Some(note) = view.note.as_ref().filter(|_| view.nodes.is_empty()) {
                    out.push_str(&format!("*{note}*\n"));
                }
                if let Some(error) = &view.error {
                    // Víc řádků chyby by ukončilo citaci.
                    let error = error.replace('\n', " ");
                    out.push_str(&format!("\n> **Chyba bloku `{language}`:** {error}\n"));
                }
                (!out.trim().is_empty()).then_some(out)
            }
        }
    }

    /// Výsledek bloku `tasks` jako seznam úkolů se skupinami (jako v Live Preview).
    fn tasks_markdown(&self, note: &str, source: &str) -> String {
        let settings = self.editor.tasks();
        let context = Context {
            today: settings.today,
            file: Some(note),
            statuses: &settings.statuses,
        };
        let query = TaskQuery::parse(source, &context);
        let mut out = String::new();
        for error in &query.errors {
            out.push_str(&format!("> **Chyba dotazu:** {error}\n\n"));
        }
        let tasks = &settings.all;
        let result = query.run(tasks, &context);
        let mut previous: Vec<String> = Vec::new();
        for group in &result.groups {
            let common = previous
                .iter()
                .zip(group.names.iter())
                .take_while(|(a, b)| a == b)
                .count();
            for (level, name) in group.names.iter().enumerate().skip(common) {
                let marks = "#".repeat((level + 4).min(6));
                out.push_str(&format!("\n{marks} {name}\n\n"));
            }
            previous.clone_from(&group.names);
            for index in &group.tasks {
                let Some(task) = tasks.get(*index) else {
                    continue;
                };
                out.push_str(&format!("- [{}] {}", task.status, task_line(task, &query)));
                if !query.hide_backlink {
                    let name = stem_of(&task.path);
                    match &task.heading {
                        Some(heading) => out.push_str(&format!(" ({name} › {heading})")),
                        None => out.push_str(&format!(" ({name})")),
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
            out.push_str(&format!("\n*{total} {noun}*\n"));
        }
        out
    }

    /// Obsah embedu `![[cíl#nadpis]]` jako citace s titulkem; `None`, když poznámka chybí.
    /// Embed, který vede zpátky do poznámky nebo sekce v řetězu (A → B → A), ukáže místo
    /// obsahu stejné varování jako panel v Live Preview (`embeds::is_cycle`, #281).
    fn export_embed(
        &self,
        note: &str,
        text: &str,
        target: &str,
        chain: &[ChainLink],
    ) -> Option<String> {
        let workspace = self.workspace.as_ref()?;
        let (file, fragment) = match target.split_once('#') {
            Some((file, fragment)) => (file.trim(), Some(fragment.trim())),
            None => (target.trim(), None),
        };
        let (path, source) = if file.is_empty() {
            (note.to_owned(), text.to_owned())
        } else {
            let vault = workspace.vault();
            let found = vault
                .find_file(file)
                .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
                .or_else(|| vault.find_file(&format!("{file}.md")))?;
            let relative = vault.relative(&found)?;
            let raw = std::fs::read_to_string(&found).ok()?;
            (relative, samar_core::TextFormat::decode(&raw).0)
        };
        let key = EmbedKey {
            target: file.to_owned(),
            heading: fragment.filter(|f| !f.starts_with('^')).map(str::to_owned),
            block: fragment
                .and_then(|f| f.strip_prefix('^'))
                .map(str::to_owned),
        };
        let link = ChainLink::at(&path, &key);
        if is_cycle(chain, &link) {
            let name = match fragment {
                Some(fragment) => format!("{} › {fragment}", stem_of(&path)),
                None => stem_of(&path).to_owned(),
            };
            return Some(export::quoted(&name, &format!("*{CYCLE_WARNING}*")));
        }
        let doc = samar_md::parse(&source);
        let body_start = doc.frontmatter.as_ref().map_or(0, |f| f.range.end);
        let range = fragment
            .and_then(|fragment| match fragment.strip_prefix('^') {
                Some(block) => samar_md::block_range(&doc, &source, block),
                None => samar_md::section_range(&doc, &source, fragment),
            })
            .unwrap_or(body_start..source.len());
        let excerpt = source.get(range)?.trim();
        let mut inner_chain = chain.to_vec();
        inner_chain.push(link);
        let inner = self.expand_for_export(&path, excerpt, &inner_chain);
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
        out.push_str(&format!("**{title}**\n\n"));
    }
    if items.is_empty() {
        out.push_str("*Poznámka nemá nadpisy.*\n");
    }
    for item in items {
        // Číslo z `nestedOrderedList` je součást textu, ne číslovaný seznam Markdownu.
        let text = item
            .text
            .replacen(". ", "\\. ", usize::from(options.ordered));
        out.push_str(&format!("{}- {text}\n", "  ".repeat(item.depth)));
    }
    out
}

/// Kus textu jako Markdown: odkaz na poznámku jako wikilink.
fn inline_markdown(parts: &[Inline]) -> String {
    parts
        .iter()
        .map(|part| match part {
            Inline::Text(text) => text.clone(),
            Inline::Link { target, label } if label.is_empty() || label == target => {
                format!("[[{target}]]")
            }
            Inline::Link { target, label } => format!("[[{target}|{label}]]"),
        })
        .collect()
}

fn card_markdown(card: &Card, out: &mut String) {
    if !card.title.is_empty() {
        out.push_str(&format!("**{}**\n\n", inline_markdown(&card.title)));
    }
    for line in &card.body {
        out.push_str(&format!("{}\n\n", inline_markdown(line)));
    }
}

/// Buňka tabulky: bez svislých čar a zalomení, které by tabulku rozbily.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Výstup bloku (uzly skriptu, `columns`, `timeline`, `statblock`) jako Markdown. Co se do
/// statického dokumentu nedá převést (mapa, pole, tlačítko), zůstane popsané textem.
fn nodes_markdown(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            Node::Text { parts } => out.push_str(&format!("{}\n\n", inline_markdown(parts))),
            Node::Header { level, text } => {
                let marks = "#".repeat(usize::from((*level).clamp(1, 6)));
                out.push_str(&format!("{marks} {text}\n\n"));
            }
            Node::List { items, ordered } => {
                for (index, item) in items.iter().enumerate() {
                    let bullet = if *ordered {
                        format!("{}.", index + 1)
                    } else {
                        "-".to_owned()
                    };
                    out.push_str(&format!("{bullet} {}\n", inline_markdown(item)));
                }
                out.push('\n');
            }
            Node::Table { headers, rows } => {
                let columns = headers
                    .len()
                    .max(rows.iter().map(Vec::len).max().unwrap_or(0))
                    .max(1);
                let mut head: Vec<String> = headers.iter().map(|h| cell(h.as_str())).collect();
                head.resize(columns, String::new());
                out.push_str(&format!("| {} |\n", head.join(" | ")));
                out.push_str(&format!("|{}\n", " --- |".repeat(columns)));
                for row in rows {
                    let mut cells: Vec<String> =
                        row.iter().map(|c| cell(&inline_markdown(c))).collect();
                    cells.resize(columns, String::new());
                    out.push_str(&format!("| {} |\n", cells.join(" | ")));
                }
                out.push('\n');
            }
            Node::Card(card) => card_markdown(card, &mut out),
            Node::Grid { cards, .. } => {
                for card in cards {
                    card_markdown(card, &mut out);
                }
            }
            Node::Progress { value, label, .. } => {
                let percent = (value.clamp(0.0, 1.0) * 100.0).round();
                out.push_str(&format!("{label}: {percent} %\n\n"));
            }
            Node::Heatmap { days, label, .. } => {
                let total: f64 = days.iter().map(|(_, value)| value).sum();
                out.push_str(&format!("{label}: {} dní, celkem {total}\n\n", days.len()));
            }
            Node::Chart {
                title,
                labels,
                series,
                ..
            } => {
                if !title.is_empty() {
                    out.push_str(&format!("**{title}**\n\n"));
                }
                let names: Vec<String> = series.iter().map(|s| cell(&s.name)).collect();
                out.push_str(&format!("| | {} |\n", names.join(" | ")));
                out.push_str(&format!("|---|{}\n", " --- |".repeat(series.len())));
                for (index, label) in labels.iter().enumerate() {
                    let values: Vec<String> = series
                        .iter()
                        .map(|s| s.values.get(index).map(f64::to_string).unwrap_or_default())
                        .collect();
                    out.push_str(&format!("| {} | {} |\n", cell(label), values.join(" | ")));
                }
                out.push('\n');
            }
            Node::Math { latex, display } => {
                if *display {
                    out.push_str(&format!("$$\n{latex}\n$$\n\n"));
                } else {
                    out.push_str(&format!("${latex}$\n\n"));
                }
            }
            Node::Mermaid { source, .. } => {
                out.push_str(&format!("```mermaid\n{}\n```\n\n", source.trim_end()));
            }
            Node::Columns { columns } => {
                for (index, column) in columns.iter().enumerate() {
                    if index > 0 {
                        out.push_str("---\n\n");
                    }
                    out.push_str(&nodes_markdown(column));
                }
            }
            Node::Timeline { events } => {
                for event in events {
                    let text = inline_markdown(&event.text);
                    out.push_str(&format!("- **{}** {text}\n", event.date));
                }
                out.push('\n');
            }
            Node::Map { markers, .. } => {
                out.push_str("*Mapa se v exportu nevykreslí.*\n\n");
                for marker in markers.iter().filter(|m| !m.label.is_empty()) {
                    out.push_str(&format!("- {}\n", marker.label));
                }
            }
            Node::Input { label, value, .. } => {
                out.push_str(&format!("{label}: {value}\n\n"));
            }
            Node::Button { label, .. } => out.push_str(&format!("*[{label}]*\n\n")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_is_the_first_top_level_heading_outside_frontmatter() {
        assert_eq!(note_title("---\n# ne\n---\n## B\n# Plán #\n", "x"), "Plán");
        assert_eq!(note_title("text bez nadpisu", "Poznámka"), "Poznámka");
    }

    #[test]
    fn images_come_from_the_vault_and_never_from_outside() {
        let outer = tempfile::tempdir().unwrap();
        let dir = outer.path().join("vault");
        std::fs::create_dir_all(dir.join("Přílohy")).unwrap();
        std::fs::write(dir.join("Přílohy/obr.png"), b"png").unwrap();
        std::fs::write(outer.path().join("venku.png"), b"tajne").unwrap();
        let vault = Vault::open(&dir).unwrap();
        let found = vault_image(&vault, "obr.png").expect("podle jména");
        assert_eq!(found.extension, "png");
        assert_eq!(found.bytes, b"png");
        assert!(vault_image(&vault, "../venku.png").is_none());
        assert!(vault_image(&vault, "/etc/hostname").is_none());
        assert!(vault_image(&vault, "https://example.com/a.png").is_none());
        assert!(vault_image(&vault, "Přílohy/chybi.png").is_none());
    }

    #[test]
    fn print_files_are_new_private_files() {
        let first = print_file("Plán.pdf", b"%PDF-1").unwrap();
        let second = print_file("Plán.pdf", b"%PDF-2").unwrap();
        assert_ne!(first, second, "každý tisk má vlastní soubor");
        assert_eq!(std::fs::read(&first).unwrap(), b"%PDF-1");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&first).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "jen pro vlastníka");
        }
        assert!(
            first
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("Plán-tisk-")
        );
        let _ = std::fs::remove_file(first);
        let _ = std::fs::remove_file(second);
    }

    #[test]
    fn custom_blocks_and_embeds_are_exported_as_their_result() {
        let dir = crate::app::tests::vault_dir(&[(
            "Jiná.md",
            "---\ntags: [x]\n---\n# Jiná\n\n## Část\n\nObsah části.\n\n## Další\n\nnic\n",
        )]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let text = "# A\n\n## B\n\n```toc\nminLevel: 2\n```\n\n\
```timeline\n- [2024-01-02] Start\n```\n\n![[Jiná#Část]]\n\n```neznámý\nx\n```\n\n\
```math\nx^2\n```\n";
        let out = app.export_text("A.md", text);
        assert!(out.contains("\n- B\n"), "obsah: {out}");
        assert!(!out.contains("minLevel"), "{out}");
        assert!(out.contains("**2024-01-02** Start"), "osa: {out}");
        assert!(
            out.contains("> **Jiná › Část**\n>\n> ## Část\n>\n> Obsah části."),
            "{out}"
        );
        assert!(!out.contains("nic"), "jen sekce: {out}");
        assert!(
            out.contains("```neznámý\nx\n```"),
            "jiný kód zůstane: {out}"
        );
        assert!(out.contains("$$\nx^2\n$$"), "{out}");
        let html = export::to_html_fragment(&out, &|_: &str| -> Option<Image> { None });
        assert!(
            html.contains("<blockquote>") && html.contains("Obsah části."),
            "{html}"
        );
    }

    #[test]
    fn embed_cycle_stops_in_export_with_the_live_preview_warning() {
        // `Embedy.md` vkládá `Embed cyklus.md` a ten zase `Embedy.md` (#281).
        let embedy = include_str!("../../../../fixtures/vault/Embedy.md");
        let cycle = include_str!("../../../../fixtures/vault/Embed cyklus.md");
        let dir = crate::app::tests::vault_dir(&[
            ("Embedy.md", embedy),
            ("Embed cyklus.md", cycle),
            ("Tabulky.md", "# Tabulky\n\nobsah tabulek\n"),
        ]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let out = app.export_text("Embedy.md", embedy);
        // Embed cyklus se vloží jednou, Embedy v něm už ne: místo obsahu je varování.
        assert_eq!(out.matches("> **Embed cyklus**").count(), 1, "{out}");
        assert!(
            out.contains(&format!("> > **Embedy**\n> >\n> > *{CYCLE_WARNING}*")),
            "{out}"
        );
        assert_eq!(
            out.matches("Panel embedu ukazuje obsah").count(),
            1,
            "{out}"
        );
        // Sekce a blok téže poznámky cyklus nejsou, vloží se.
        assert!(out.contains("> **Embedy › Ukázka sazby**"), "{out}");
        assert!(out.contains("> **Embedy › ^ukazka-bloku**"), "{out}");
        assert!(out.contains("obsah tabulek"), "{out}");
        // Ani export samotné vložené poznámky nevloží sebe sama.
        let out = app.export_text("Embed cyklus.md", cycle);
        assert_eq!(out.matches(CYCLE_WARNING).count(), 1, "{out}");
        assert_eq!(out.matches("Tato poznámka vkládá").count(), 1, "{out}");
    }

    #[test]
    fn disabled_tables_module_leaves_note_tables_as_text_in_export() {
        use crate::app::modules::{ModuleToggle, TABLES};
        let dir = crate::app::tests::vault_dir(&[("A.md", "# A\n")]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let text = "| a | b |\n| --- | --- |\n| 1 | 2 |\n\n\
```timeline\n- [2024-01-02] Start\n```\n";
        let no_images = |_: &str| -> Option<Image> { None };
        let html = |out: &str| export::to_html_fragment(out, &no_images);
        assert!(html(&app.export_text("A.md", text)).contains("<table"));
        let _ = app.update(Message::ToggleModule(ModuleToggle {
            id: TABLES,
            enable: false,
        }));
        assert!(app.prompt.is_none(), "na tabulkách nic nezávisí");
        let out = app.export_text("A.md", text);
        assert!(!html(&out).contains("<table"), "{out}");
        assert!(out.contains("| a | b |"), "{out}");
        // Bloky se vyhodnotí dál.
        assert!(out.contains("**2024-01-02** Start"), "{out}");
    }

    /// Vypnutý modul je pojistka: export jeho bloky nevyhodnotí (ani v embedu), skript se
    /// vůbec nespustí a v exportu zůstane zdroj s upozorněním.
    #[test]
    fn blocks_of_disabled_modules_are_not_evaluated_in_export() {
        use crate::app::modules::{ModuleToggle, SCRIPTS, TASKS};
        let dir = crate::app::tests::vault_dir(&[
            ("A.md", "# A\n"),
            ("B.md", "```samar-js\nui.text('vnořený')\n```\n"),
        ]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let text = "# A\n\n```samar-js\nui.text('běží')\n```\n\n\
```dataviewjs\ndv.paragraph('dv')\n```\n\n![[B]]\n\n```tasks\nnot done\n```\n";

        // Zapnuté moduly: bloky se vyhodnotí jako dřív.
        app.scripts.runs.set(0);
        let out = app.export_text("A.md", text);
        assert!(app.scripts.runs.get() > 0, "skripty běžely");
        assert!(out.contains("\nběží\n"), "výstup skriptu: {out}");
        assert!(out.contains("> vnořený"), "skript v embedu: {out}");
        assert!(out.contains("úkol"), "počet úkolů: {out}");
        assert!(!out.contains("Blok `samar-js`"), "{out}");
        assert!(!out.contains("Blok `tasks`"), "{out}");

        // Vypnuté Skripty (a s nimi závislé Deklarativní bloky): nic se nespustí.
        let _ = app.update(Message::ToggleModule(ModuleToggle {
            id: SCRIPTS,
            enable: false,
        }));
        // Na skriptech závisí další moduly: vypnutí se potvrzuje.
        assert!(
            matches!(
                app.prompt,
                Some(crate::app::Prompt::ConfirmModuleOff { .. })
            ),
            "vypnutí čeká na potvrzení"
        );
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none(), "vypnutí potvrzeno");
        app.scripts.runs.set(0);
        let out = app.export_text("A.md", text);
        assert_eq!(app.scripts.runs.get(), 0, "žádný běh skriptu: {out}");
        assert!(
            !out.contains("\nběží\n") && !out.contains("> vnořený"),
            "{out}"
        );
        assert!(
            out.contains("> **Blok `samar-js`:** výsledek se v exportu nevykreslil"),
            "upozornění: {out}"
        );
        assert!(
            out.contains("```samar-js\nui.text('běží')\n```"),
            "zdroj: {out}"
        );
        assert!(
            out.contains("```dataviewjs\ndv.paragraph('dv')\n```"),
            "zdroj: {out}"
        );
        assert!(out.contains("> ```samar-js"), "zdroj v embedu: {out}");
        assert!(out.contains("úkol"), "úkoly mají vlastní modul: {out}");

        // Vypnuté Úkoly: blok `tasks` zůstane jako zdroj s upozorněním.
        let _ = app.update(Message::ToggleModule(ModuleToggle {
            id: TASKS,
            enable: false,
        }));
        // Na úkolech také závisí další moduly: vypnutí se potvrzuje.
        assert!(
            matches!(
                app.prompt,
                Some(crate::app::Prompt::ConfirmModuleOff { .. })
            ),
            "vypnutí úkolů čeká na potvrzení"
        );
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none(), "vypnutí úkolů potvrzeno");
        let out = app.export_text("A.md", text);
        assert!(out.contains("> **Blok `tasks`:**"), "upozornění: {out}");
        assert!(out.contains("```tasks\nnot done\n```"), "zdroj: {out}");
        assert!(!out.contains("úkol"), "dotaz neproběhl: {out}");
        assert_eq!(app.scripts.runs.get(), 0);
    }

    #[test]
    fn script_nodes_become_markdown() {
        let nodes = [
            Node::Header {
                level: 2,
                text: "Stav".into(),
            },
            Node::Table {
                headers: vec!["A".into(), "B".into()],
                rows: vec![vec![vec![Inline::Text("1|2".into())]]],
            },
            Node::Progress {
                value: 0.5,
                label: "Hotovo".into(),
                color: None,
            },
        ];
        let out = nodes_markdown(&nodes);
        assert!(out.contains("## Stav\n"), "{out}");
        assert!(
            out.contains("| A | B |\n| --- | --- |\n| 1\\|2 |  |\n"),
            "{out}"
        );
        assert!(out.contains("Hotovo: 50 %"), "{out}");
    }

    #[test]
    fn exports_render_html_and_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let html = render(NoteExport::Html, "# A\n\ntext", "A", &vault, None).unwrap();
        assert!(
            String::from_utf8(html)
                .unwrap()
                .contains("<title>A</title>")
        );
        let pdf = render(NoteExport::Pdf, "# A\n\ntext", "A", &vault, None).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn html_follows_the_theme_only_when_the_setting_is_on() {
        let dir = crate::app::tests::vault_dir(&[("a.md", "# A")]);
        let mut app = crate::app::tests::app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(!app.html_in_theme_colors());
        std::fs::create_dir_all(dir.path().join(".samar")).unwrap();
        std::fs::write(
            dir.path().join(".samar/config.toml"),
            "[export]\nhtml-theme = true\n",
        )
        .unwrap();
        app.reload_config();
        assert!(app.html_in_theme_colors());
        app.theme = samar_theme::Theme::preset("ufo").unwrap();
        let page = app.export_page();
        assert_eq!(page.background, [0x07, 0x06, 0x0F]);
        let vault = Vault::open(dir.path()).unwrap();
        let html = render(NoteExport::Html, "# A", "A", &vault, Some(&page)).unwrap();
        assert!(String::from_utf8(html).unwrap().contains("#07060f"));
        // PDF zůstává papírové i se zapnutou volbou.
        let pdf = render(NoteExport::Pdf, "# A", "A", &vault, Some(&page)).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}
