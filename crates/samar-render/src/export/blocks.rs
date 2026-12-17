//! Vlastní bloky (` ```tasks `, ` ```toc `, ` ```columns `…) a embedy poznámek (`![[Poznámka]]`)
//! v exportu.
//!
//! Export je sám nevyhodnotí: výsledek dotazu, skriptu nebo obsah jiné poznámky zná jen
//! aplikace. Ta před exportem zavolá [`expand_blocks`] s funkcí, která pro blok nebo embed vrátí
//! Markdown výsledku. Co aplikace nedodá, se v exportu ukáže jako upozornění a zdroj bloku, ne
//! jako syrový kód bez vysvětlení.

/// Jazyky bloků, jejichž výsledek kreslí Samar (ne zvýrazněný kód). `mermaid` mezi nimi není,
/// diagram export vykreslí sám.
pub const CUSTOM_BLOCKS: [&str; 16] = [
    "tasks",
    "toc",
    "query",
    "base",
    "dataview",
    "dataviewjs",
    "samar-js",
    "progress",
    "heatmap",
    "button",
    "columns",
    "timeline",
    "statblock",
    "map",
    "jira",
    "math",
];

/// Co má volající vyhodnotit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special<'s> {
    /// Vlastní blok: jazyk (malými písmeny) a text mezi ohradami.
    Block { language: &'s str, source: &'s str },
    /// Embed poznámky na samostatném řádku: cíl bez `|popisku` (`Poznámka#Nadpis`).
    Embed { target: &'s str },
}

/// Vrátí Markdown výsledku, nebo `None`, když ho nezná.
pub type Expand<'a> = &'a mut (dyn for<'s> FnMut(Special<'s>) -> Option<String> + 'a);

/// Je jazyk bloku vlastní blok Samaru, nebo rozšíření, které zná volající (`extra`)?
fn is_custom(language: &str, extra: &[&str]) -> bool {
    CUSTOM_BLOCKS.contains(&language) || extra.contains(&language)
}

/// Embed poznámky na samostatném řádku (`![[Poznámka]]`, `![[Poznámka#Nadpis|popisek]]`); obrázky
/// a přílohy s příponou se nechají exportu.
fn note_embed(line: &str) -> Option<&str> {
    let inner = line.trim_end().strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains("]]") || inner.contains("[[") {
        return None;
    }
    let target = inner.split('|').next().unwrap_or(inner).trim();
    let file = target.split('#').next().unwrap_or(target);
    let name = file.rsplit('/').next().unwrap_or(file);
    let attachment = name
        .rsplit_once('.')
        .is_some_and(|(_, ext)| !ext.eq_ignore_ascii_case("md") && !ext.contains(' '));
    (!target.is_empty() && !attachment).then_some(target)
}

/// Upozornění na blok, který se v exportu nevyhodnotí, a jeho zdroj jako kód.
fn notice(language: &str, source: &str, fence: &str) -> String {
    format!(
        "> **Blok `{language}`:** výsledek se v exportu nevykreslil, níže je zdroj bloku.\n\n\
         {fence}{language}\n{source}{fence}\n"
    )
}

/// Nahradí vlastní bloky a embedy poznámek na nejvyšší úrovni (mimo citace a seznamy) Markdownem
/// od `expand`. `extra` jsou další jazyky bloků (rozšíření), které volající umí vyhodnotit.
pub fn expand_blocks(text: &str, extra: &[&str], expand: Expand<'_>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n');
    // Ohrada obyčejného bloku kódu: uvnitř se nic nenahrazuje.
    let mut code: Option<String> = None;
    while let Some(line) = lines.next() {
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some(open) = &code {
            if is_closing(body, open) {
                code = None;
            }
            out.push_str(line);
            continue;
        }
        let Some(marker) = fence_marker(body) else {
            match note_embed(body).and_then(|target| expand(Special::Embed { target })) {
                Some(markdown) => push_block(&mut out, &markdown),
                None => out.push_str(line),
            }
            continue;
        };
        let language = body.trim_start()[marker.len()..]
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_lowercase();
        if body.starts_with([' ', '\t']) || !is_custom(&language, extra) {
            code = Some(marker);
            out.push_str(line);
            continue;
        }
        // Zdroj vlastního bloku až po závěrečnou ohradu (nebo konec poznámky).
        let mut source = String::new();
        for inner in lines.by_ref() {
            if is_closing(inner, &marker) {
                break;
            }
            source.push_str(inner);
        }
        if !source.is_empty() && !source.ends_with('\n') {
            source.push('\n');
        }
        let block = Special::Block {
            language: &language,
            source: &source,
        };
        match expand(block) {
            Some(markdown) => push_block(&mut out, &markdown),
            None => push_block(&mut out, &notice(&language, &source, &marker)),
        }
    }
    out
}

/// Tabulky poznámky jako prostý text, jak je ukazuje editor s vypnutým modulem Tabulky:
/// svislice v oddělovacím řádku (`| --- | :-: |`) dostanou zpětné lomítko, takže z řádků tabulka
/// nevznikne, a řádky bývalé tabulky se zalomí každý zvlášť (tvrdé zalomení). Bloky kódu
/// a vlastní bloky zůstanou beze změny; tabulky ve výstupu vlastních bloků (`expand_blocks`)
/// se tím nemění.
pub fn tables_as_text(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut plain = vec![false; lines.len()];
    let mut code: Option<String> = None;
    for (index, line) in lines.iter().enumerate() {
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some(open) = &code {
            if is_closing(body, open) {
                code = None;
            }
            continue;
        }
        if let Some(marker) = fence_marker(body) {
            code = Some(marker);
            continue;
        }
        let Some(header) = index.checked_sub(1).and_then(|i| lines.get(i)) else {
            continue;
        };
        if plain[index] || !is_delimiter_row(body) || !is_table_row(header) {
            continue;
        }
        plain[index - 1] = true;
        plain[index] = true;
        for (next, row) in lines.iter().enumerate().skip(index + 1) {
            let row_body = row.trim_end_matches(['\n', '\r']);
            if !is_table_row(row_body) || fence_marker(row_body).is_some() {
                break;
            }
            plain[next] = true;
        }
    }
    let mut out = String::with_capacity(text.len() + 16);
    for (index, line) in lines.iter().enumerate() {
        if !plain[index] {
            out.push_str(line);
            continue;
        }
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = &line[body.len()..];
        if is_delimiter_row(body) {
            out.push_str(&body.replace('|', "\\|"));
        } else {
            out.push_str(body);
        }
        // Další řádek téže bývalé tabulky začne na novém řádku i v exportu.
        if plain.get(index + 1) == Some(&true) && !body.ends_with('\\') {
            out.push('\\');
        }
        out.push_str(ending);
    }
    out
}

/// Řádek, který může patřit tabulce: neprázdný a se svislicí.
fn is_table_row(line: &str) -> bool {
    !line.trim().is_empty() && line.contains('|')
}

/// Oddělovací řádek tabulky (`| --- | :-: |`), i v citaci nebo calloutu (`> |---|`).
fn is_delimiter_row(line: &str) -> bool {
    let cells = line
        .trim_start()
        .trim_start_matches(['>', ' ', '\t'])
        .trim_end();
    cells.contains('|')
        && cells.contains('-')
        && cells
            .chars()
            .all(|c| matches!(c, '|' | ':' | '-' | ' ' | '\t'))
}

/// Ohrada bloku kódu na začátku řádku (```` ``` ```` nebo `~~~`, i delší); `None` jinde.
fn fence_marker(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let first = trimmed.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let marker: String = trimmed.chars().take_while(|c| *c == first).collect();
    (marker.len() >= 3).then_some(marker)
}

/// Zavírá řádek blok s ohradou `marker`? Jen stejné znaky ohrady, aspoň stejně dlouhé.
fn is_closing(line: &str, marker: &str) -> bool {
    let close = line.trim();
    let first = marker.chars().next().unwrap_or('`');
    close.len() >= marker.len() && close.chars().all(|c| c == first)
}

/// Vloží Markdown bloku jako samostatný blok (prázdné řádky okolo).
fn push_block(out: &mut String, markdown: &str) {
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(markdown.trim_end());
    out.push_str("\n\n");
}

/// Markdown jako citace (embed poznámky): `> ` před každým řádkem, nahoře tučný titulek.
pub fn quoted(title: &str, markdown: &str) -> String {
    let mut out = format!("> **{}**\n>\n", title.trim());
    for line in markdown.trim_end().lines() {
        if line.is_empty() {
            out.push_str(">\n");
        } else {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}
