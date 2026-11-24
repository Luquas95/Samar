//! Model grafu poznámek a jeho zúžení (filtry, lokální graf, skupiny).

use std::collections::{BTreeMap, HashMap, VecDeque};

/// Poznámka jako uzel grafu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteNode {
    /// Cesta od kořene vaultu (`Projekty/Web.md`).
    pub path: String,
    pub title: String,
    pub tags: Vec<String>,
}

impl NoteNode {
    /// Složka poznámky (`""` = kořen).
    pub fn folder(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(folder, _)| folder)
    }
}

/// Podle čeho se uzly barví.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupBy {
    #[default]
    None,
    /// První tag poznámky.
    Tag,
    /// Složka poznámky (první úroveň).
    Folder,
}

/// Filtr globálního grafu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    /// Jen poznámky ve složce (`""` = všechny).
    pub folder: String,
    /// Jen poznámky s tagem nebo podtagem (bez `#`, bez ohledu na velikost písmen).
    pub tag: String,
    /// Podřetězec názvu nebo cesty (bez ohledu na velikost písmen a diakritiky nerozlišuje).
    pub text: String,
    /// Ukázat poznámky bez odkazů.
    pub orphans: bool,
}

/// Graf: uzly a neorientované hrany (dvojice indexů, bez smyček a duplicit).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Graph {
    pub nodes: Vec<NoteNode>,
    pub edges: Vec<(usize, usize)>,
}

impl Graph {
    /// Sestaví graf z uzlů a odkazů `(zdroj, cíl)` podle cest. Neznámé cesty, smyčky a duplicity
    /// (včetně opačného směru) se zahodí.
    pub fn new(nodes: Vec<NoteNode>, links: impl IntoIterator<Item = (String, String)>) -> Self {
        let index: HashMap<&str, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.path.as_str(), i))
            .collect();
        let mut edges: Vec<(usize, usize)> = links
            .into_iter()
            .filter_map(|(from, to)| {
                let (a, b) = (*index.get(from.as_str())?, *index.get(to.as_str())?);
                (a != b).then_some((a.min(b), a.max(b)))
            })
            .collect();
        edges.sort_unstable();
        edges.dedup();
        Self { nodes, edges }
    }

    /// Stupně uzlů.
    pub fn degrees(&self) -> Vec<usize> {
        let mut degrees = vec![0; self.nodes.len()];
        for &(a, b) in &self.edges {
            degrees[a] += 1;
            degrees[b] += 1;
        }
        degrees
    }

    /// Sousedé uzlů (seznam sousedů pro každý uzel).
    pub fn neighbours(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); self.nodes.len()];
        for &(a, b) in &self.edges {
            out[a].push(b);
            out[b].push(a);
        }
        out
    }

    /// Podgraf z uzlů `keep` (pořadí zůstává) a hrany mezi nimi; vrací i původní indexy uzlů.
    fn induced(&self, keep: &[bool]) -> (Self, Vec<usize>) {
        let mut map = vec![usize::MAX; self.nodes.len()];
        let mut original = Vec::new();
        let mut nodes = Vec::new();
        for (i, node) in self.nodes.iter().enumerate() {
            if keep[i] {
                map[i] = nodes.len();
                original.push(i);
                nodes.push(node.clone());
            }
        }
        let edges = self
            .edges
            .iter()
            .filter(|&&(a, b)| keep[a] && keep[b])
            .map(|&(a, b)| (map[a], map[b]))
            .collect();
        (Self { nodes, edges }, original)
    }

    /// Globální graf zúžený filtrem. Druhá hodnota jsou původní indexy zachovaných uzlů.
    pub fn filtered(&self, filter: &Filter) -> (Self, Vec<usize>) {
        let folder = filter.folder.trim_matches('/');
        let tag = filter.tag.trim().trim_start_matches('#').to_lowercase();
        let text = filter.text.trim().to_lowercase();
        let degrees = self.degrees();
        let keep: Vec<bool> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| {
                let in_folder = folder.is_empty()
                    || node.folder() == folder
                    || node.folder().starts_with(&format!("{folder}/"));
                let has_tag = tag.is_empty()
                    || node.tags.iter().any(|t| {
                        let t = t.trim_start_matches('#').to_lowercase();
                        t == tag || t.starts_with(&format!("{tag}/"))
                    });
                let matches = text.is_empty()
                    || node.title.to_lowercase().contains(&text)
                    || node.path.to_lowercase().contains(&text);
                in_folder && has_tag && matches && (filter.orphans || degrees[i] > 0)
            })
            .collect();
        self.induced(&keep)
    }

    /// Lokální graf: uzly do vzdálenosti `depth` od `center` (cesta poznámky). Druhá hodnota
    /// jsou původní indexy. `None`, když poznámka v grafu není.
    pub fn local(&self, center: &str, depth: usize) -> Option<(Self, Vec<usize>)> {
        self.local_multi(&[(center.to_owned(), depth)])
    }

    /// Lokální graf z víc středů (rozbalení sousedů): sjednocení uzlů do dané vzdálenosti od
    /// každého z nich. Středy, které v grafu nejsou, se přeskočí; `None`, když není žádný.
    pub fn local_multi(&self, centers: &[(String, usize)]) -> Option<(Self, Vec<usize>)> {
        let neighbours = self.neighbours();
        let mut keep = vec![false; self.nodes.len()];
        let mut found = false;
        for (center, depth) in centers {
            let Some(start) = self.nodes.iter().position(|n| &n.path == center) else {
                continue;
            };
            found = true;
            let mut distance = vec![usize::MAX; self.nodes.len()];
            distance[start] = 0;
            keep[start] = true;
            let mut queue = VecDeque::from([start]);
            while let Some(node) = queue.pop_front() {
                if distance[node] >= *depth {
                    continue;
                }
                for &next in &neighbours[node] {
                    if distance[next] == usize::MAX {
                        distance[next] = distance[node] + 1;
                        keep[next] = true;
                        queue.push_back(next);
                    }
                }
            }
        }
        found.then(|| self.induced(&keep))
    }

    /// Skupina každého uzlu (index barvy) a názvy skupin. Uzly bez tagu mají skupinu `None`.
    pub fn groups(&self, by: GroupBy) -> (Vec<Option<usize>>, Vec<String>) {
        let mut names: BTreeMap<String, usize> = BTreeMap::new();
        let keys: Vec<Option<String>> = self
            .nodes
            .iter()
            .map(|node| match by {
                GroupBy::None => None,
                GroupBy::Tag => node
                    .tags
                    .first()
                    .map(|t| t.trim_start_matches('#').to_owned()),
                GroupBy::Folder => {
                    let folder = node.folder();
                    (!folder.is_empty())
                        .then(|| folder.split('/').next().unwrap_or(folder).to_owned())
                }
            })
            .collect();
        for key in keys.iter().flatten() {
            names.entry(key.clone()).or_insert(0);
        }
        for (i, value) in names.values_mut().enumerate() {
            *value = i;
        }
        let groups = keys
            .iter()
            .map(|key| key.as_ref().and_then(|k| names.get(k).copied()))
            .collect();
        (groups, names.into_keys().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(path: &str, tags: &[&str]) -> NoteNode {
        NoteNode {
            path: path.to_owned(),
            title: path
                .trim_end_matches(".md")
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_owned(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        }
    }

    fn sample() -> Graph {
        Graph::new(
            vec![
                node("A.md", &["projekt"]),
                node("Projekty/B.md", &["projekt/samar"]),
                node("Projekty/C.md", &[]),
                node("D.md", &["nápad"]),
                node("Osamělá.md", &[]),
            ],
            [
                ("A.md", "Projekty/B.md"),
                ("Projekty/B.md", "A.md"),
                ("Projekty/B.md", "Projekty/C.md"),
                ("C.md", "A.md"),
                ("A.md", "A.md"),
                ("D.md", "Projekty/C.md"),
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned())),
        )
    }

    #[test]
    fn edges_are_undirected_unique_and_known() {
        let g = sample();
        assert_eq!(g.edges, [(0, 1), (1, 2), (2, 3)]);
        assert_eq!(g.degrees(), [1, 2, 2, 1, 0]);
    }

    #[test]
    fn filters_narrow_by_folder_tag_text_and_orphans() {
        let g = sample();
        let (all, _) = g.filtered(&Filter::default());
        assert_eq!(all.nodes.len(), 4, "osamělá poznámka je skrytá");
        let (with_orphans, _) = g.filtered(&Filter {
            orphans: true,
            ..Filter::default()
        });
        assert_eq!(with_orphans.nodes.len(), 5);
        let (folder, original) = g.filtered(&Filter {
            folder: "Projekty/".into(),
            ..Filter::default()
        });
        assert_eq!(folder.nodes.len(), 2);
        assert_eq!(original, [1, 2]);
        assert_eq!(folder.edges, [(0, 1)]);
        let (tag, _) = g.filtered(&Filter {
            tag: "#Projekt".into(),
            orphans: true,
            ..Filter::default()
        });
        assert_eq!(tag.nodes.len(), 2, "i podtag");
        let (text, _) = g.filtered(&Filter {
            text: "c".into(),
            ..Filter::default()
        });
        assert_eq!(text.nodes.len(), 1);
    }

    #[test]
    fn local_graph_reaches_neighbours_up_to_the_depth() {
        let g = sample();
        let (one, _) = g.local("A.md", 1).expect("lokální graf");
        assert_eq!(one.nodes.len(), 2);
        let (two, original) = g.local("A.md", 2).expect("lokální graf");
        assert_eq!(two.nodes.len(), 3);
        assert_eq!(original, [0, 1, 2]);
        let (three, _) = g.local("A.md", 3).expect("lokální graf");
        assert_eq!(three.nodes.len(), 4);
        assert!(g.local("Neexistuje.md", 1).is_none());
        let (alone, _) = g.local("Osamělá.md", 5).expect("lokální graf");
        assert_eq!(alone.nodes.len(), 1);
    }

    #[test]
    fn expanding_neighbours_unions_several_centers() {
        let g = sample();
        // A do hloubky 1 (A, B) a D do hloubky 1 (D, C).
        let (both, original) = g
            .local_multi(&[("A.md".into(), 1), ("D.md".into(), 1)])
            .expect("graf");
        assert_eq!(original, [0, 1, 2, 3]);
        assert_eq!(both.edges.len(), 3);
        // Neexistující střed se přeskočí; bez jediného existujícího je výsledek prázdný.
        assert!(
            g.local_multi(&[("X.md".into(), 1), ("A.md".into(), 0)])
                .is_some()
        );
        assert!(g.local_multi(&[("X.md".into(), 1)]).is_none());
    }

    #[test]
    fn groups_follow_the_first_tag_or_the_top_folder() {
        let g = sample();
        let (groups, names) = g.groups(GroupBy::Tag);
        assert_eq!(names, ["nápad", "projekt", "projekt/samar"]);
        assert_eq!(groups, [Some(1), Some(2), None, Some(0), None]);
        let (groups, names) = g.groups(GroupBy::Folder);
        assert_eq!(names, ["Projekty"]);
        assert_eq!(groups, [None, Some(0), Some(0), None, None]);
        assert_eq!(g.groups(GroupBy::None).1.len(), 0);
    }
}
