//! Odkazy, backlinky, tagy a našeptávání (`[[…` a `#…`).

use std::collections::HashMap;

use samar_md::LinkKind;

use crate::dto::{BacklinkDto, LinkSuggestion, LinkTarget, OutgoingLinkDto, TagCountDto};
use crate::error::FfiResult;
use crate::handle::{VaultState, lock};
use crate::text::{byte_at, line_of, line_range, utf16_at};

fn kind_name(kind: &LinkKind) -> &'static str {
    match kind {
        LinkKind::Wiki => "wiki",
        LinkKind::Embed => "embed",
        LinkKind::Markdown => "markdown",
    }
}

/// `suggestLinks()`: cíle pro `[[dotaz` (poznámky a aliasy), nejlepší první.
pub fn suggest_links(
    state: &VaultState,
    query: &str,
    limit: usize,
) -> FfiResult<Vec<LinkSuggestion>> {
    let found = lock(&state.index).suggest_notes(query, limit)?;
    Ok(found
        .into_iter()
        .map(|s| LinkSuggestion {
            path: s.path,
            title: s.title,
            link: s.link,
            alias: s.alias,
        })
        .collect())
}

/// `suggestTags()`: tagy pro `#dotaz` (fuzzy); prázdný dotaz = nejpoužívanější.
pub fn suggest_tags(state: &VaultState, query: &str, limit: usize) -> FfiResult<Vec<TagCountDto>> {
    let mut tags = lock(&state.index).tags()?;
    let query = query.trim().trim_start_matches('#');
    if query.is_empty() {
        tags.sort_by(|a, b| b.files.cmp(&a.files).then_with(|| a.name.cmp(&b.name)));
        tags.truncate(limit);
        return Ok(tags.into_iter().map(tag_dto).collect());
    }
    Ok(
        samar_core::rank(query, tags, |tag| tag.name.as_str(), limit)
            .into_iter()
            .map(|(tag, _)| tag_dto(tag))
            .collect(),
    )
}

fn tag_dto(tag: samar_index::TagCount) -> TagCountDto {
    TagCountDto {
        name: tag.name,
        files: tag.files,
    }
}

/// `tags()`: všechny tagy s počtem poznámek, abecedně.
pub fn tags(state: &VaultState) -> FfiResult<Vec<TagCountDto>> {
    Ok(lock(&state.index)
        .tags()?
        .into_iter()
        .map(tag_dto)
        .collect())
}

/// `notesWithTag()`: poznámky s tagem nebo jeho podtagem.
pub fn notes_with_tag(state: &VaultState, tag: &str) -> FfiResult<Vec<String>> {
    Ok(lock(&state.index).files_with_tag_tree(tag)?)
}

/// `backlinks()`: odkazy na poznámku z jiných poznámek, s řádkem a úryvkem.
pub fn backlinks(state: &VaultState, path: &str) -> FfiResult<Vec<BacklinkDto>> {
    let found = lock(&state.index).backlinks(path)?;
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut out = Vec::with_capacity(found.len());
    for link in found {
        let text = texts.entry(link.path.clone()).or_insert_with(|| {
            state
                .vault
                .resolve(&link.path)
                .ok()
                .and_then(|file| std::fs::read_to_string(file).ok())
                .unwrap_or_default()
        });
        let line = line_of(text, link.pos);
        let snippet = line_range(text, line)
            .map(|range| text[range].trim().to_owned())
            .unwrap_or_default();
        out.push(BacklinkDto {
            path: link.path,
            kind: link.kind,
            line,
            snippet,
            heading: link.heading,
            block: link.block,
        });
    }
    Ok(out)
}

/// `outgoingLinks()`: odkazy a embedy z poznámky, v pořadí v textu.
pub fn outgoing(state: &VaultState, path: &str) -> FfiResult<Vec<OutgoingLinkDto>> {
    let found = lock(&state.index).outgoing(path)?;
    Ok(found
        .into_iter()
        .map(|link| OutgoingLinkDto {
            kind: link.kind,
            target: link.target,
            heading: link.heading,
            block: link.block,
            alias: link.alias,
            resolved: link.resolved,
            attachment: link.attachment,
        })
        .collect())
}

/// Příloha (cíl s jinou příponou než `.md`) jako soubor ve vaultu, stejně jako v
/// `Index::outgoing`: index zná jen poznámky.
fn attachment_path(state: &VaultState, target: &str) -> Option<String> {
    let extension = std::path::Path::new(target)
        .extension()
        .and_then(|ext| ext.to_str())?;
    if extension.eq_ignore_ascii_case("md") {
        return None;
    }
    let found = state.vault.find_file(target)?;
    state.vault.relative(&found)
}

/// `linkAt()`: odkaz pod kurzorem (`cursor` v UTF-16) v textu poznámky `path` a kam vede.
pub fn link_at(
    state: &VaultState,
    path: &str,
    text: &str,
    cursor: usize,
) -> FfiResult<Option<LinkTarget>> {
    let document = samar_md::parse(text);
    let Some(link) = samar_md::link_at(&document, byte_at(text, cursor)) else {
        return Ok(None);
    };
    let external = samar_md::is_external(&link.target);
    let resolved = if external {
        None
    } else if link.target.is_empty() {
        Some(path.to_owned())
    } else {
        match lock(&state.index).resolve_link_from(path, &link.target)? {
            Some(note) => Some(note),
            None => attachment_path(state, &link.target),
        }
    };
    Ok(Some(LinkTarget {
        kind: kind_name(&link.kind).to_owned(),
        target: link.target.clone(),
        heading: link.heading.clone(),
        block: link.block.clone(),
        alias: link.alias.clone(),
        start: utf16_at(text, link.range.start),
        end: utf16_at(text, link.range.end),
        resolved,
        external,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn backlinks_and_links_resolve_through_the_index() {
        let vault = TestVault::new(&[("a.md", "# A\n#projekt"), ("b.md", "úvod\nviz [[a]]")]);
        crate::api::vault::sync_index(&vault.state, false).expect("index");
        let back = backlinks(&vault.state, "a.md").expect("backlinky");
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].path, "b.md");
        assert_eq!(back[0].line, 1);
        assert_eq!(back[0].snippet, "viz [[a]]");

        let text = "úvod\nviz [[a]]";
        let target = link_at(&vault.state, "b.md", text, 12)
            .expect("odkaz")
            .expect("pod kurzorem");
        assert_eq!(target.resolved.as_deref(), Some("a.md"));
        assert_eq!((target.start, target.end), (9, 14));
        assert!(
            link_at(&vault.state, "b.md", text, 1)
                .expect("bez odkazu")
                .is_none()
        );

        let tags = suggest_tags(&vault.state, "proj", 5).expect("tagy");
        assert_eq!(tags[0].name, "projekt");
        assert_eq!(
            notes_with_tag(&vault.state, "projekt").expect("poznámky"),
            ["a.md"]
        );
    }

    #[test]
    fn an_embedded_attachment_resolves_to_the_file_in_the_vault() {
        let vault = TestVault::new(&[
            ("Přílohy/ukazka.png", "png"),
            (
                "Poznámka.md",
                "obrázek ![[ukazka.png]] a ![[chybí.png]] a [[Nová]]",
            ),
        ]);
        crate::api::vault::sync_index(&vault.state, false).expect("index");
        let text = "obrázek ![[ukazka.png]] a ![[chybí.png]] a [[Nová]]";
        let at = |needle: &str| {
            text.encode_utf16().count()
                - text[text.find(needle).expect("text")..]
                    .encode_utf16()
                    .count()
                + 1
        };
        let image = link_at(&vault.state, "Poznámka.md", text, at("ukazka"))
            .expect("odkaz")
            .expect("pod kurzorem");
        assert_eq!(image.resolved.as_deref(), Some("Přílohy/ukazka.png"));
        let missing = link_at(&vault.state, "Poznámka.md", text, at("chybí"))
            .expect("odkaz")
            .expect("pod kurzorem");
        assert_eq!(missing.resolved, None);
        let note = link_at(&vault.state, "Poznámka.md", text, at("Nová"))
            .expect("odkaz")
            .expect("pod kurzorem");
        assert_eq!(note.resolved, None);
    }
}
