//! Plán synchronizace: pro každou cestu rozhodne podle hashe místního souboru, etagu vzdáleného a
//! stavu po minulé synchronizaci („základ“), co se má stát. Čistá funkce bez vstupu a výstupu.

use std::collections::{BTreeMap, BTreeSet};

/// Místní soubor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFile {
    pub hash: String,
}

/// Vzdálený soubor; `etag` se změní s každou změnou obsahu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFile {
    pub etag: String,
}

/// Stav souboru po poslední úspěšné synchronizaci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub hash: String,
    pub etag: String,
}

/// Co udělat s cestou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Upload(String),
    Download(String),
    DeleteLocal(String),
    DeleteRemote(String),
    /// Změnilo se na obou stranách: sloučit, jinak uchovat obě verze.
    Merge(String),
    /// Soubor je na obou stranách a nic o něm nevíme: porovnat obsah.
    Compare(String),
    /// Zmizel na obou stranách: zapomenout stav.
    Forget(String),
}

impl Action {
    pub fn path(&self) -> &str {
        match self {
            Action::Upload(p)
            | Action::Download(p)
            | Action::DeleteLocal(p)
            | Action::DeleteRemote(p)
            | Action::Merge(p)
            | Action::Compare(p)
            | Action::Forget(p) => p,
        }
    }
}

/// Sestaví plán (seřazený podle cesty). Beze změny nevzniká žádná akce.
pub fn plan(
    local: &BTreeMap<String, LocalFile>,
    remote: &BTreeMap<String, RemoteFile>,
    base: &BTreeMap<String, Base>,
) -> Vec<Action> {
    let paths: BTreeSet<&String> = local
        .keys()
        .chain(remote.keys())
        .chain(base.keys())
        .collect();
    let mut actions = Vec::new();
    for path in paths {
        let p = path.clone();
        match (local.get(path), remote.get(path), base.get(path)) {
            (Some(l), Some(r), Some(b)) => match (l.hash != b.hash, r.etag != b.etag) {
                (false, false) => {}
                (true, false) => actions.push(Action::Upload(p)),
                (false, true) => actions.push(Action::Download(p)),
                (true, true) => actions.push(Action::Merge(p)),
            },
            (Some(_), Some(_), None) => actions.push(Action::Compare(p)),
            // Vzdálený soubor zmizel: když se místní nezměnil, smaže se i místně; jinak vyhrává úprava.
            (Some(l), None, Some(b)) => {
                actions.push(if l.hash == b.hash {
                    Action::DeleteLocal(p)
                } else {
                    Action::Upload(p)
                });
            }
            (Some(_), None, None) => actions.push(Action::Upload(p)),
            // Místní soubor zmizel: když se vzdálený nezměnil, smaže se i tam; jinak se stáhne.
            (None, Some(r), Some(b)) => {
                actions.push(if r.etag == b.etag {
                    Action::DeleteRemote(p)
                } else {
                    Action::Download(p)
                });
            }
            (None, Some(_), None) => actions.push(Action::Download(p)),
            (None, None, Some(_)) => actions.push(Action::Forget(p)),
            (None, None, None) => {}
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(hash: &str) -> LocalFile {
        LocalFile { hash: hash.into() }
    }
    fn r(etag: &str) -> RemoteFile {
        RemoteFile { etag: etag.into() }
    }
    fn b(hash: &str, etag: &str) -> Base {
        Base {
            hash: hash.into(),
            etag: etag.into(),
        }
    }
    fn own<T: Clone>(items: &[(&str, T)]) -> BTreeMap<String, T> {
        items
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    }

    fn run(
        local: &[(&str, LocalFile)],
        remote: &[(&str, RemoteFile)],
        base: &[(&str, Base)],
    ) -> Vec<Action> {
        plan(&own(local), &own(remote), &own(base))
    }

    #[test]
    fn nothing_changed_means_no_actions() {
        assert!(run(&[("a", l("1"))], &[("a", r("e1"))], &[("a", b("1", "e1"))]).is_empty());
    }

    #[test]
    fn one_sided_changes_move_in_that_direction() {
        let base = [("a", b("1", "e1"))];
        assert_eq!(
            run(&[("a", l("2"))], &[("a", r("e1"))], &base),
            [Action::Upload("a".into())]
        );
        assert_eq!(
            run(&[("a", l("1"))], &[("a", r("e2"))], &base),
            [Action::Download("a".into())]
        );
        assert_eq!(
            run(&[("a", l("2"))], &[("a", r("e2"))], &base),
            [Action::Merge("a".into())]
        );
    }

    #[test]
    fn new_files_are_uploaded_downloaded_or_compared() {
        assert_eq!(
            run(&[("n", l("1"))], &[], &[]),
            [Action::Upload("n".into())]
        );
        assert_eq!(
            run(&[], &[("n", r("e"))], &[]),
            [Action::Download("n".into())]
        );
        assert_eq!(
            run(&[("n", l("1"))], &[("n", r("e"))], &[]),
            [Action::Compare("n".into())]
        );
    }

    #[test]
    fn deletions_propagate_only_when_the_other_side_is_unchanged() {
        let base = [("a", b("1", "e1"))];
        assert_eq!(
            run(&[("a", l("1"))], &[], &base),
            [Action::DeleteLocal("a".into())]
        );
        assert_eq!(
            run(&[("a", l("2"))], &[], &base),
            [Action::Upload("a".into())]
        );
        assert_eq!(
            run(&[], &[("a", r("e1"))], &base),
            [Action::DeleteRemote("a".into())]
        );
        assert_eq!(
            run(&[], &[("a", r("e2"))], &base),
            [Action::Download("a".into())]
        );
        assert_eq!(run(&[], &[], &base), [Action::Forget("a".into())]);
    }

    #[test]
    fn actions_are_sorted_by_path() {
        let actions = run(&[("b", l("1")), ("a", l("1"))], &[], &[]);
        assert_eq!(
            actions.iter().map(Action::path).collect::<Vec<_>>(),
            ["a", "b"]
        );
    }
}
