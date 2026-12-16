//! Přepis cílů odkazů v textu poznámky (při přejmenování nebo přesunu souboru).

use crate::{Link, LinkKind, parse};

/// Projde odkazy v `text` a u těch, pro které `new_target` vrátí nový cíl, přepíše jen cíl.
/// Alias, `#nadpis`, `^blok` i zbytek textu zůstanou beze změny. Vrací `None`, když se nezměnilo nic.
pub fn rewrite_links(
    text: &str,
    mut new_target: impl FnMut(&Link) -> Option<String>,
) -> Option<String> {
    let mut links = parse(text).links;
    links.sort_by_key(|link| link.range.start);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut changed = false;
    for link in &links {
        if link.range.start < last {
            continue;
        }
        let Some(target) = new_target(link) else {
            continue;
        };
        let source = &text[link.range.clone()];
        let Some(rewritten) = rewrite_one(source, link, &target) else {
            continue;
        };
        if rewritten == source {
            continue;
        }
        out.push_str(&text[last..link.range.start]);
        out.push_str(&rewritten);
        last = link.range.end;
        changed = true;
    }
    if !changed {
        return None;
    }
    out.push_str(&text[last..]);
    Some(out)
}

fn rewrite_one(source: &str, link: &Link, target: &str) -> Option<String> {
    if source.starts_with("[[") || source.starts_with("![[") {
        let bang = if source.starts_with('!') { "!" } else { "" };
        let mut s = format!("{bang}[[{target}");
        if let Some(heading) = &link.heading {
            s.push('#');
            s.push_str(heading);
        } else if let Some(block) = &link.block {
            s.push_str("#^");
            s.push_str(block);
        }
        if let Some(alias) = &link.alias {
            // Escapovaná svislice (odkaz v tabulce) zůstane escapovaná.
            s.push_str(if source.contains("\\|") { "\\|" } else { "|" });
            s.push_str(alias);
        }
        s.push_str("]]");
        return Some(s);
    }
    debug_assert!(matches!(link.kind, LinkKind::Markdown | LinkKind::Embed));
    // `[text](cíl "titulek")` / `![alt](<cíl s mezerou>)`: mění se jen cíl.
    let open = source.rfind("](")? + 2;
    let inner = source.strip_suffix(')')?.get(open..)?;
    let (angled, rest) = if let Some(after) = inner.strip_prefix('<') {
        let end = after.find('>')?;
        (true, &after[end + 1..])
    } else {
        let end = inner.find(char::is_whitespace).unwrap_or(inner.len());
        (false, &inner[end..])
    };
    let fragment = link
        .heading
        .as_ref()
        .map(|h| format!("#{h}"))
        .or_else(|| link.block.as_ref().map(|b| format!("#^{b}")))
        .unwrap_or_default();
    let destination = if angled {
        format!("<{target}{fragment}>")
    } else {
        encode(&format!("{target}{fragment}"))
    };
    Some(format!("{}{destination}{rest})", &source[..open]))
}

/// Odkaz na poznámku `path` (cesta od kořene vaultu s `.md`) jako wikilink `[[Název]]`,
/// nebo s `markdown` jako `[Název](cesta%20s%20mezerami.md)`.
pub fn note_link(path: &str, markdown: bool) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let title = name.strip_suffix(".md").unwrap_or(name);
    if markdown {
        format!("[{title}]({})", encode(path))
    } else {
        format!("[[{title}]]")
    }
}

/// Odkaz na poznámku s cílem `target` (cesta s `.md` už ve zvoleném tvaru: název, relativní
/// nebo od kořene): wikilink `[[cíl]]` bez přípony, nebo Markdown `[Název](cíl%20s%20mezerami.md)`.
pub fn note_link_to(target: &str, markdown: bool) -> String {
    let name = target.rsplit('/').next().unwrap_or(target);
    let title = name.strip_suffix(".md").unwrap_or(name);
    if markdown {
        format!("[{title}]({})", encode(target))
    } else {
        format!("[[{}]]", target.strip_suffix(".md").unwrap_or(target))
    }
}

fn encode(dest: &str) -> String {
    let mut out = String::with_capacity(dest.len());
    for c in dest.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn note_links_follow_the_chosen_format() {
        assert_eq!(note_link("Projekty/Nová věc.md", false), "[[Nová věc]]");
        assert_eq!(
            note_link("Projekty/Nová věc.md", true),
            "[Nová věc](Projekty/Nová%20věc.md)"
        );
    }

    use super::*;

    fn retarget(text: &str, from: &str, to: &str) -> Option<String> {
        rewrite_links(text, |l| (l.target == from).then(|| to.to_owned()))
    }

    #[test]
    fn rewrites_wikilinks_keeping_fragment_and_alias() {
        let text = "a [[Staré#Nadpis|ukázka]] b ![[Staré]] c [[Staré#^id]] d [[Jiné]]";
        assert_eq!(
            retarget(text, "Staré", "Složka/Nové").unwrap(),
            "a [[Složka/Nové#Nadpis|ukázka]] b ![[Složka/Nové]] c [[Složka/Nové#^id]] d [[Jiné]]"
        );
    }

    #[test]
    fn escaped_alias_pipe_in_a_table_stays_escaped() {
        let text = "| [[Staré\\|alias]] |";
        let doc = parse(text);
        assert_eq!(doc.links[0].target, "Staré");
        assert_eq!(doc.links[0].alias.as_deref(), Some("alias"));
        assert_eq!(
            retarget(text, "Staré", "Nové").unwrap(),
            "| [[Nové\\|alias]] |"
        );
    }

    #[test]
    fn rewrites_markdown_links_and_images_keeping_title() {
        let text = "[t](Staré%20jméno.md#H \"titulek\") ![o](obr.png) [x](<S mezerou.md>)";
        let out = rewrite_links(text, |l| match l.target.as_str() {
            "Staré jméno.md" => Some("Nové jméno.md".into()),
            "S mezerou.md" => Some("Jinde/S mezerou.md".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(
            out,
            "[t](Nové%20jméno.md#H \"titulek\") ![o](obr.png) [x](<Jinde/S mezerou.md>)"
        );
    }

    #[test]
    fn untouched_text_and_code_give_none() {
        assert_eq!(retarget("[[Jiné]] a `[[Staré]]`", "Staré", "X"), None);
    }
}
