//! Taby editoru a historie zpět/vpřed. Čistý model bez UI a bez souborů: ví jen cesty poznámek.

/// Nejvýše tolik kroků zpět si taby pamatují.
const HISTORY_LIMIT: usize = 100;

/// Cesta `path` po přesunu `from` → `to`, nebo `None`, když se přesunu netýká.
pub fn moved_path(path: &str, from: &str, to: &str) -> Option<String> {
    if path == from {
        Some(to.to_owned())
    } else {
        path.strip_prefix(&format!("{from}/"))
            .map(|rest| format!("{to}/{rest}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tab {
    path: String,
    /// Dříve zobrazené poznámky v tomto tabu, nejnovější poslední.
    back: Vec<String>,
    /// Poznámky, ze kterých se šlo zpět, nejbližší poslední.
    forward: Vec<String>,
}

impl Tab {
    fn new(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tabs {
    tabs: Vec<Tab>,
    active: usize,
}

impl Tabs {
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_index(&self) -> Option<usize> {
        (!self.tabs.is_empty()).then_some(self.active)
    }

    pub fn active_path(&self) -> Option<&str> {
        self.tabs.get(self.active).map(|tab| tab.path.as_str())
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.tabs.iter().map(|tab| tab.path.as_str())
    }

    pub fn path(&self, index: usize) -> Option<&str> {
        self.tabs.get(index).map(|tab| tab.path.as_str())
    }

    pub fn index_of(&self, path: &str) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.path == path)
    }

    pub fn can_go_back(&self) -> bool {
        self.tabs
            .get(self.active)
            .is_some_and(|t| !t.back.is_empty())
    }

    pub fn can_go_forward(&self) -> bool {
        self.tabs
            .get(self.active)
            .is_some_and(|t| !t.forward.is_empty())
    }

    pub fn activate(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    /// Index tabu o `delta` míst od aktivního, dokola.
    pub fn neighbor(&self, delta: isize) -> Option<usize> {
        let len = isize::try_from(self.tabs.len()).ok()?;
        let active = isize::try_from(self.active).ok()?;
        usize::try_from((active + delta).checked_rem_euclid(len)?).ok()
    }

    /// Zobrazí `path` v aktivním tabu (založí ho, když žádný není); předchozí poznámka jde do
    /// historie zpět a historie vpřed se zahodí.
    pub fn navigate(&mut self, path: &str) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            self.tabs.push(Tab::new(path));
            self.active = 0;
            return;
        };
        if tab.path == path {
            return;
        }
        let previous = std::mem::replace(&mut tab.path, path.to_owned());
        tab.back.push(previous);
        if tab.back.len() > HISTORY_LIMIT {
            tab.back.remove(0);
        }
        tab.forward.clear();
    }

    /// Otevře `path` v novém tabu hned za aktivním a aktivuje ho.
    pub fn open_new(&mut self, path: &str) {
        let at = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.tabs.insert(at, Tab::new(path));
        self.active = at;
    }

    /// Cesta, kam vede krok zpět (stav se nemění, dokud ji nepotvrdí [`Tabs::commit_back`]).
    pub fn back_target(&self) -> Option<&str> {
        self.tabs.get(self.active)?.back.last().map(String::as_str)
    }

    pub fn forward_target(&self) -> Option<&str> {
        self.tabs
            .get(self.active)?
            .forward
            .last()
            .map(String::as_str)
    }

    /// Provede krok zpět v aktivním tabu.
    pub fn commit_back(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active)
            && let Some(path) = tab.back.pop()
        {
            let current = std::mem::replace(&mut tab.path, path);
            tab.forward.push(current);
        }
    }

    pub fn commit_forward(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active)
            && let Some(path) = tab.forward.pop()
        {
            let current = std::mem::replace(&mut tab.path, path);
            tab.back.push(current);
        }
    }

    /// Odebere tab; aktivní se stane sousední (ten, který na jeho místo „doskočil“).
    pub fn close(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if index < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    /// Přenese přejmenování nebo přesun `from` → `to` do tabů i jejich historie.
    pub fn rename(&mut self, from: &str, to: &str) {
        let map = |path: &mut String| {
            if let Some(new) = moved_path(path, from, to) {
                *path = new;
            }
        };
        for tab in &mut self.tabs {
            map(&mut tab.path);
            tab.back.iter_mut().for_each(map);
            tab.forward.iter_mut().for_each(map);
        }
    }

    /// Zavře taby s poznámkami pod `path` (smazaná položka) a vyčistí historii. Vrací, zda byl
    /// zavřen aktivní tab.
    pub fn remove(&mut self, path: &str) -> bool {
        self.drop_under(path, false)
    }

    /// Jako [`Tabs::remove`], ale aktivní tab nechá (poznámka zmizela z disku mimo Samar a
    /// rozhodne o ní uživatel).
    pub fn remove_inactive(&mut self, path: &str) {
        self.drop_under(path, true);
    }

    fn drop_under(&mut self, path: &str, keep_active: bool) -> bool {
        let gone = |p: &str| moved_path(p, path, "").is_some();
        let active = self.active;
        let active_gone = self.tabs.get(active).is_some_and(|tab| gone(&tab.path));
        let mut removed_before_active = 0;
        let mut index = 0;
        self.tabs.retain(|tab| {
            let keep = !gone(&tab.path) || (keep_active && index == active);
            if !keep && index < active {
                removed_before_active += 1;
            }
            index += 1;
            keep
        });
        self.active = active - removed_before_active;
        for tab in &mut self.tabs {
            tab.back.retain(|p| !gone(p));
            tab.forward.retain(|p| !gone(p));
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        }
        active_gone && !keep_active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(paths: &[&str]) -> Tabs {
        let mut tabs = Tabs::default();
        for path in paths {
            tabs.open_new(path);
        }
        tabs
    }

    fn order(tabs: &Tabs) -> Vec<&str> {
        tabs.paths().collect()
    }

    #[test]
    fn navigate_without_tab_creates_one() {
        let mut t = Tabs::default();
        t.navigate("a.md");
        assert_eq!(order(&t), ["a.md"]);
        assert_eq!(t.active_path(), Some("a.md"));
        assert!(!t.can_go_back());
    }

    #[test]
    fn new_tab_opens_after_active_and_becomes_active() {
        let mut t = tabs(&["a.md", "b.md"]);
        t.activate(0);
        t.open_new("c.md");
        assert_eq!(order(&t), ["a.md", "c.md", "b.md"]);
        assert_eq!(t.active_index(), Some(1));
    }

    #[test]
    fn navigate_replaces_active_and_records_history() {
        let mut t = tabs(&["a.md"]);
        t.navigate("b.md");
        t.navigate("c.md");
        assert_eq!(order(&t), ["c.md"]);
        assert_eq!(t.back_target(), Some("b.md"));

        t.commit_back();
        assert_eq!(t.active_path(), Some("b.md"));
        assert_eq!(t.forward_target(), Some("c.md"));
        t.commit_back();
        assert_eq!(t.active_path(), Some("a.md"));
        assert!(!t.can_go_back());

        t.commit_forward();
        t.commit_forward();
        assert_eq!(t.active_path(), Some("c.md"));
        assert!(!t.can_go_forward());
    }

    #[test]
    fn navigating_after_back_drops_forward_history() {
        let mut t = tabs(&["a.md"]);
        t.navigate("b.md");
        t.commit_back();
        t.navigate("c.md");
        assert!(!t.can_go_forward());
        assert_eq!(t.back_target(), Some("a.md"));
    }

    #[test]
    fn navigating_to_same_note_keeps_history() {
        let mut t = tabs(&["a.md"]);
        t.navigate("a.md");
        assert!(!t.can_go_back());
    }

    #[test]
    fn history_is_per_tab_and_limited() {
        let mut t = tabs(&["a.md"]);
        for i in 0..HISTORY_LIMIT + 20 {
            t.navigate(&format!("n{i}.md"));
        }
        assert_eq!(t.tabs[0].back.len(), HISTORY_LIMIT);
        t.open_new("x.md");
        assert!(!t.can_go_back());
    }

    #[test]
    fn neighbor_wraps_around() {
        let mut t = tabs(&["a.md", "b.md", "c.md"]);
        t.activate(2);
        assert_eq!(t.neighbor(1), Some(0));
        t.activate(0);
        assert_eq!(t.neighbor(-1), Some(2));
        assert_eq!(Tabs::default().neighbor(1), None);
    }

    #[test]
    fn close_picks_neighbor() {
        let mut t = tabs(&["a.md", "b.md", "c.md"]);
        t.activate(1);
        t.close(1);
        assert_eq!(t.active_path(), Some("c.md"));
        t.close(1);
        assert_eq!(t.active_path(), Some("a.md"));
        t.close(0);
        assert!(t.is_empty());
        assert_eq!(t.active_index(), None);
    }

    #[test]
    fn closing_tab_before_active_keeps_active_note() {
        let mut t = tabs(&["a.md", "b.md", "c.md"]);
        t.activate(2);
        t.close(0);
        assert_eq!(t.active_path(), Some("c.md"));
    }

    #[test]
    fn rename_updates_paths_and_history() {
        let mut t = tabs(&["dir/a.md"]);
        t.navigate("dir/b.md");
        t.open_new("other.md");
        t.rename("dir", "moved");
        assert_eq!(order(&t), ["moved/b.md", "other.md"]);
        t.activate(0);
        assert_eq!(t.back_target(), Some("moved/a.md"));
    }

    #[test]
    fn remove_closes_tabs_and_cleans_history() {
        let mut t = tabs(&["a.md", "dir/b.md", "c.md"]);
        t.activate(1);
        t.navigate("dir/d.md");
        t.activate(2);
        assert!(!t.remove("dir"));
        assert_eq!(order(&t), ["a.md", "c.md"]);
        assert_eq!(t.active_path(), Some("c.md"));

        let mut t = tabs(&["a.md", "b.md", "c.md"]);
        t.activate(1);
        assert!(t.remove("b.md"));
        assert_eq!(t.active_path(), Some("c.md"));
        assert!(t.remove("c.md"));
        assert_eq!(t.active_path(), Some("a.md"));
    }

    #[test]
    fn remove_inactive_keeps_active_tab() {
        let mut t = tabs(&["dir/a.md", "dir/b.md", "c.md"]);
        t.activate(1);
        t.remove_inactive("dir");
        assert_eq!(order(&t), ["dir/b.md", "c.md"]);
        assert_eq!(t.active_path(), Some("dir/b.md"));
    }
}
