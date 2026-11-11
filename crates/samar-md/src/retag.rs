//! Přejmenování a sloučení tagů (Tag Wrangler): přepis tagu v textu poznámky i ve vlastnosti
//! `tags` frontmatteru. Vnořené tagy se přejmenují s rodičem (`#projekt/a` → `#práce/a`).
//! Velikost písmen se při hledání nerozlišuje, stejně jako u tagů v Obsidianu.

use crate::properties::{PropertyValue, property_entries, set_property};
use crate::{TextEdit, parse};

/// Nový název tagu `name`, když je to `old` nebo jeho podtag, jinak `None`.
pub fn renamed_tag(name: &str, old: &str, new: &str) -> Option<String> {
    let old = old.trim_start_matches('#');
    let new = new.trim_start_matches('#');
    let lower = name.to_lowercase();
    let old_lower = old.to_lowercase();
    if lower == old_lower {
        return Some(new.to_owned());
    }
    let rest = lower.strip_prefix(&old_lower)?.strip_prefix('/')?;
    // Zbytek názvu v původní velikosti písmen.
    let tail = &name[name.len() - rest.len()..];
    Some(format!("{new}/{tail}"))
}

/// Přepíše tag `old` (a jeho podtagy) na `new` v textu i ve frontmatteru. Vrací nový text,
/// nebo `None`, když se nic nezměnilo.
pub fn rename_tag(text: &str, old: &str, new: &str) -> Option<String> {
    let doc = parse(text);
    let mut edits: Vec<TextEdit> = doc
        .tags
        .iter()
        .filter_map(|tag| {
            let range = tag.range.clone()?;
            let renamed = renamed_tag(&tag.name, old, new)?;
            Some(TextEdit {
                range,
                text: format!("#{renamed}"),
                selection: 0..0,
            })
        })
        .collect();
    // Vlastnost `tags` (nebo `tag`) se zapíše znovu jako seznam, jen když se změnila.
    if let Some(entries) = property_entries(text) {
        for entry in entries.iter().filter(|e| e.key == "tags" || e.key == "tag") {
            let items: Vec<String> = match &entry.value {
                PropertyValue::List(items) => items.clone(),
                other => other
                    .as_text()
                    .split([',', ' '])
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_owned)
                    .collect(),
            };
            let mut changed = false;
            let mut renamed: Vec<String> = Vec::new();
            for item in items {
                let hash = item.starts_with('#');
                let name = item.trim_start_matches('#');
                let new_item = match renamed_tag(name, old, new) {
                    Some(new_name) => {
                        changed = true;
                        if hash {
                            format!("#{new_name}")
                        } else {
                            new_name
                        }
                    }
                    None => item.clone(),
                };
                // Sloučení: stejný tag se v seznamu neopakuje.
                if !renamed
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&new_item))
                {
                    renamed.push(new_item);
                }
            }
            if changed {
                edits.push(set_property(
                    text,
                    &entry.key,
                    &PropertyValue::List(renamed),
                ));
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    let mut out = text.to_owned();
    for edit in edits {
        out.replace_range(edit.range, &edit.text);
    }
    (out != text).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_nested_tags_in_text_and_frontmatter() {
        let text = "---\ntags: [projekt, jiný, Projekt/a]\n---\n#projekt a #Projekt/samar/x a #projektX\n`#projekt` v kódu\n";
        let out = rename_tag(text, "projekt", "práce").expect("změna");
        assert_eq!(
            out,
            "---\ntags:\n  - práce\n  - jiný\n  - práce/a\n---\n#práce a #práce/samar/x a #projektX\n`#projekt` v kódu\n"
        );
    }

    #[test]
    fn merging_into_an_existing_tag_drops_duplicates() {
        let text = "---\ntags:\n  - a\n  - b\n---\n";
        let out = rename_tag(text, "b", "a").expect("změna");
        assert_eq!(out, "---\ntags:\n  - a\n---\n");
    }

    #[test]
    fn nothing_to_rename() {
        assert_eq!(rename_tag("#jiný text", "tag", "nový"), None);
        assert_eq!(renamed_tag("tagy", "tag", "x"), None);
        assert_eq!(renamed_tag("Tag/Pod", "tag", "x").as_deref(), Some("x/Pod"));
    }
}
