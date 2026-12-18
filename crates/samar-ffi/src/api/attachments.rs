//! Přílohy ze systému (výběr souboru v Androidu) a nepropojené zmínky.

use std::path::Path;

use samar_core::attachments;

use crate::dto::{MentionDto, StoredAttachmentDto};
use crate::error::{FfiError, FfiResult};
use crate::handle::{VaultState, lock};

/// Jméno souboru bez složek a znaků, které v názvu souboru nesmí být.
fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_owned();
    if cleaned.is_empty() {
        "příloha".to_owned()
    } else {
        cleaned
    }
}

/// `importAttachment()`: zkopíruje soubor `source` (dočasná kopie aplikace) do složky příloh
/// poznámky `note` pod jménem `name` (obsazené = „jméno 1.png“) a vrátí cestu a text embedu
/// podle nastavení odkazů vaultu (jako vložení přílohy na desktopu).
pub fn import_attachment(
    state: &VaultState,
    note: &str,
    source: &str,
    name: &str,
) -> FfiResult<StoredAttachmentDto> {
    let source = Path::new(source);
    if !source.is_file() {
        return Err(FfiError::invalid(format!(
            "Soubor k vložení „{}“ neexistuje.",
            source.display()
        )));
    }
    let (folder, style) = {
        let loaded = lock(&state.config);
        (
            loaded.config.attachment_folder(&state.vault, Some(note)),
            loaded.config.link_style(&state.vault),
        )
    };
    // `copy_into` pojmenuje kopii podle zdroje: dočasná kopie se nejdřív přejmenuje na `name`.
    let wanted = clean_name(name);
    let renamed;
    let from = if source.file_name().and_then(|n| n.to_str()) == Some(wanted.as_str()) {
        source
    } else {
        let parent = source.parent().unwrap_or_else(|| Path::new("."));
        renamed = parent.join(&wanted);
        std::fs::rename(source, &renamed)?;
        renamed.as_path()
    };
    let copied = attachments::copy_into(&state.vault, &folder, from);
    if from != source {
        // Dočasná kopie se vrátí pod původní jméno, aby ji aplikace mohla smazat.
        let _ = std::fs::rename(from, source);
    }
    let path = copied?;
    let embed = attachments::embed(&state.vault, &path, Some(note), style);
    Ok(StoredAttachmentDto { path, embed })
}

/// Řádek (od 0) zmínky: index drží text bez frontmatteru a úryvek může být zkrácený, takže se
/// zmínka hledá znovu v souboru, nejdřív úryvkem, pak názvem poznámky (bez ohledu na velikost
/// písmen). Nenajde-li se, řádek 0.
fn mention_line(text: &str, snippet: &str, name: &str) -> usize {
    let core = snippet.trim_matches(|c: char| c == '…' || c.is_whitespace());
    if !core.is_empty()
        && let Some(at) = text.find(core)
    {
        return text[..at].matches('\n').count();
    }
    let name = name.to_lowercase();
    if name.is_empty() {
        return 0;
    }
    text.lines()
        .position(|line| line.to_lowercase().contains(&name))
        .unwrap_or(0)
}

/// `unlinkedMentions()`: poznámky, které název poznámky `path` (nebo její alias) zmiňují bez
/// odkazu.
pub fn unlinked_mentions(
    state: &VaultState,
    path: &str,
    limit: usize,
) -> FfiResult<Vec<MentionDto>> {
    let mentions = lock(&state.index).unlinked_mentions(path, limit)?;
    let name = samar_query::tasks::stem_of(path).to_owned();
    Ok(mentions
        .into_iter()
        .map(|mention| {
            let text = std::fs::read_to_string(state.vault.root().join(&mention.path))
                .map(|raw| samar_core::TextFormat::decode(&raw).0)
                .unwrap_or_default();
            MentionDto {
                line: mention_line(&text, &mention.snippet, &name),
                path: mention.path,
                snippet: mention.snippet,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn imported_files_land_in_the_attachment_folder_with_an_embed() {
        let vault = TestVault::new(&[("Deník/den.md", "")]);
        vault.configure("[attachments]\nfolder = \"Přílohy\"\n");
        let temp = tempfile::tempdir().expect("dočasná složka");
        let source = temp.path().join("import-123");
        std::fs::write(&source, b"PNG").expect("zdroj");
        let stored = import_attachment(
            &vault.state,
            "Deník/den.md",
            &source.to_string_lossy(),
            "../fotka.png",
        )
        .expect("příloha");
        assert_eq!(stored.path, "Přílohy/fotka.png");
        assert_eq!(stored.embed, "![[fotka.png]]");
        assert!(vault.path("Přílohy/fotka.png").is_file());
        assert!(
            source.is_file(),
            "dočasná kopie zůstane pod původním jménem"
        );

        let again = temp.path().join("fotka.png");
        std::fs::write(&again, b"PNG").expect("zdroj");
        let second = import_attachment(
            &vault.state,
            "Deník/den.md",
            &again.to_string_lossy(),
            "fotka.png",
        )
        .expect("příloha");
        assert_eq!(second.path, "Přílohy/fotka 1.png");
        assert!(import_attachment(&vault.state, "Deník/den.md", "/neexistuje", "x.png").is_err());
    }

    #[test]
    fn unlinked_mentions_report_the_line_in_the_file() {
        let vault = TestVault::new(&[
            ("Plán.md", "# Plán\n"),
            (
                "b.md",
                "---\na: 1\n---\núvod\n\nTady se mluví o plán bez odkazu.\n",
            ),
            ("c.md", "Odkaz na [[Plán]].\n"),
        ]);
        crate::api::vault::sync_index(&vault.state, true).expect("index");
        let mentions = unlinked_mentions(&vault.state, "Plán.md", 10).expect("zmínky");
        assert_eq!(mentions.len(), 1, "{mentions:?}");
        assert_eq!(mentions[0].path, "b.md");
        assert_eq!(mentions[0].line, 5);
    }

    #[test]
    fn names_lose_folders_and_forbidden_characters() {
        assert_eq!(clean_name("a/b\\c:d.png"), "c_d.png");
        assert_eq!(clean_name("  "), "příloha");
        assert_eq!(clean_name(".skrytý"), "skrytý");
    }
}
