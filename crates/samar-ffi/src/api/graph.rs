//! Widget Graf na ploše Domů: okolí jedné poznámky s hotovým rozmístěním (`localGraph()`).
//!
//! Stejně jako na počítači (`samar-app`, `app/home.rs` a `app/graph.rs`): uzly jsou poznámky
//! z indexu, hrany odkazy mezi nimi, okolí do hloubky 1–3 od středu (`samar_graph::Graph::local`)
//! a silové rozložení (`samar_graph::Layout`). Rozložení se tu dopočítá do ustálení (se stropem
//! kroků) a polohy se pošlou normalizované, Kotlin jen kreslí. Výpočet je deterministický: stejný
//! index dá stejné polohy.

use std::cmp::Reverse;
use std::collections::VecDeque;

use samar_core::dashboard;
use samar_graph::{Graph, Layout, NoteNode};

use crate::dto::{GraphNodeDto, LocalGraphDto};
use crate::error::FfiResult;
use crate::handle::{VaultState, lock};

/// Nejvíc uzlů, které widget dostane; zbytek okolí (nejvzdálenější od středu) se vynechá.
/// Počítač strop nemá, ale kreslí do velkého okna; dlaždice na telefonu víc uzlů neunese.
pub const MAX_NODES: usize = 150;
/// Strop kroků rozložení. Rozložení se zastaví samo nejpozději po ~600 krocích (chladnutí
/// v `samar_graph::Layout`); počítač pro widget dělá 60 + 400.
pub const MAX_STEPS: usize = 600;
/// Hloubka okolí: 1 = sousedé, nejvýš 3 kroky (jako volba „Hloubka okolí“ na počítači).
pub const MAX_DEPTH: usize = 3;

/// `localGraph()`: okolí poznámky `center` (cesta od kořene vaultu, `.md` lze vynechat) do
/// hloubky `depth` (oříznuté na 1–3). Prázdný `center` = naposledy upravená poznámka (stejný
/// zdroj jako `recentNotes`). Neexistující poznámka vrátí `found = false` a prázdný graf.
pub fn local_graph(state: &VaultState, center: &str, depth: i64) -> FfiResult<LocalGraphDto> {
    let depth = usize::try_from(depth.clamp(1, MAX_DEPTH as i64)).unwrap_or(1);
    let (wanted, pages, links) = {
        let index = lock(&state.index);
        let wanted = if center.trim().is_empty() {
            index
                .recent_notes(1)?
                .into_iter()
                .next()
                .map(|note| note.path)
        } else {
            Some(dashboard::note_path(center))
        };
        let Some(wanted) = wanted else {
            return Ok(empty(None, depth, false));
        };
        (wanted, index.pages()?, index.link_pairs()?)
    };
    let nodes: Vec<NoteNode> = pages
        .into_iter()
        .map(|page| NoteNode {
            // Uzel se jmenuje jako soubor ve stromu, ne podle prvního nadpisu (jako na počítači).
            title: dashboard::note_name(&page.path).to_owned(),
            path: page.path,
            tags: Vec::new(),
        })
        .collect();
    let Some(center) = resolve(&nodes, &wanted) else {
        return Ok(empty(Some(wanted), depth, false));
    };
    let full = Graph::new(nodes, links);
    let Some((local, _)) = full.local(&center, depth) else {
        return Ok(empty(Some(center), depth, false));
    };
    Ok(build(local, &center, depth))
}

/// Cesta poznámky v indexu: přesná shoda, jinak jediná shoda bez ohledu na velikost písmen.
fn resolve(nodes: &[NoteNode], wanted: &str) -> Option<String> {
    if nodes.iter().any(|node| node.path == wanted) {
        return Some(wanted.to_owned());
    }
    let lower = wanted.to_lowercase();
    let mut matches = nodes
        .iter()
        .filter(|node| node.path.to_lowercase() == lower);
    match (matches.next(), matches.next()) {
        (Some(node), None) => Some(node.path.clone()),
        _ => None,
    }
}

fn empty(center: Option<String>, depth: usize, found: bool) -> LocalGraphDto {
    LocalGraphDto {
        title: center
            .as_deref()
            .map(|path| dashboard::note_name(path).to_owned())
            .unwrap_or_default(),
        center,
        found,
        depth,
        nodes: Vec::new(),
        edges: Vec::new(),
        truncated: false,
        total: 0,
    }
}

/// Vzdálenosti od uzlu `start` (nedosažitelné `usize::MAX`).
fn distances(graph: &Graph, start: usize) -> Vec<usize> {
    let neighbours = graph.neighbours();
    let mut distance = vec![usize::MAX; graph.nodes.len()];
    distance[start] = 0;
    let mut queue = VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        for &next in &neighbours[node] {
            if distance[next] == usize::MAX {
                distance[next] = distance[node] + 1;
                queue.push_back(next);
            }
        }
    }
    distance
}

/// Seřadí okolí (střed první, pak podle vzdálenosti, stupně a cesty), ořízne na [`MAX_NODES`],
/// rozmístí a normalizuje polohy.
fn build(local: Graph, center: &str, depth: usize) -> LocalGraphDto {
    let total = local.nodes.len();
    let start = local
        .nodes
        .iter()
        .position(|node| node.path == center)
        .unwrap_or(0);
    let distance = distances(&local, start);
    let degree = local.degrees();
    let mut order: Vec<usize> = (0..total).collect();
    order.sort_by(|&a, &b| {
        (distance[a], Reverse(degree[a]), &local.nodes[a].path).cmp(&(
            distance[b],
            Reverse(degree[b]),
            &local.nodes[b].path,
        ))
    });
    order.truncate(MAX_NODES);
    let mut map = vec![usize::MAX; total];
    for (new, &old) in order.iter().enumerate() {
        map[old] = new;
    }
    let mut edges: Vec<(usize, usize)> = local
        .edges
        .iter()
        .filter_map(|&(a, b)| {
            let (a, b) = (map[a], map[b]);
            (a != usize::MAX && b != usize::MAX).then_some((a.min(b), a.max(b)))
        })
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let count = order.len();
    let mut shown_degree = vec![0usize; count];
    for &(a, b) in &edges {
        shown_degree[a] += 1;
        shown_degree[b] += 1;
    }
    let positions = settle(count, &edges);
    let nodes = order
        .iter()
        .enumerate()
        .map(|(new, &old)| {
            let node = &local.nodes[old];
            let [x, y] = positions.get(new).copied().unwrap_or([0.0, 0.0]);
            GraphNodeDto {
                path: node.path.clone(),
                title: node.title.clone(),
                center: new == 0,
                x,
                y,
                degree: shown_degree[new],
                distance: distance[old],
            }
        })
        .collect();
    LocalGraphDto {
        center: Some(center.to_owned()),
        title: dashboard::note_name(center).to_owned(),
        found: true,
        depth,
        nodes,
        edges: edges.into_iter().map(|(a, b)| [a, b]).collect(),
        truncated: count < total,
        total,
    }
}

/// Rozložení do ustálení (nejvýš [`MAX_STEPS`] kroků), polohy normalizované do −1..1: střed
/// obdélníku kolem uzlů v 0, delší strana od −1 do 1, poměr stran zachovaný.
fn settle(count: usize, edges: &[(usize, usize)]) -> Vec<[f32; 2]> {
    let mut layout = Layout::new(count, edges);
    for _ in 0..MAX_STEPS {
        if layout.settled() {
            break;
        }
        layout.step();
    }
    normalize(layout.positions())
}

fn normalize(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in points {
        for axis in 0..2 {
            min[axis] = min[axis].min(finite(p[axis]));
            max[axis] = max[axis].max(finite(p[axis]));
        }
    }
    let half = ((max[0] - min[0]).max(max[1] - min[1])) / 2.0;
    let mid = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    points
        .iter()
        .map(|p| {
            if half > f32::EPSILON {
                [
                    ((finite(p[0]) - mid[0]) / half).clamp(-1.0, 1.0),
                    ((finite(p[1]) - mid[1]) / half).clamp(-1.0, 1.0),
                ]
            } else {
                [0.0, 0.0]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    /// Řetěz A → B → C → D, k B navíc E a F; G bez odkazů.
    fn vault() -> TestVault {
        let vault = TestVault::new(&[
            ("A.md", "# A\n\n[[B]]\n"),
            ("B.md", "[[C]] a [[E]]\n"),
            ("C.md", "[[D]]\n"),
            ("D.md", "konec\n"),
            ("Projekty/E.md", "[[B]]\n"),
            ("F.md", "[[B]]\n"),
            ("G.md", "sám\n"),
        ]);
        crate::api::vault::sync_index(&vault.state, false).unwrap();
        vault
    }

    fn paths(graph: &LocalGraphDto) -> Vec<&str> {
        graph.nodes.iter().map(|n| n.path.as_str()).collect()
    }

    #[test]
    fn the_center_comes_first_and_the_depth_widens_the_neighbourhood() {
        let vault = vault();
        let one = local_graph(&vault.state, "A", 1).unwrap();
        assert!(one.found);
        assert_eq!(one.center.as_deref(), Some("A.md"));
        assert_eq!(one.title, "A");
        assert_eq!(paths(&one), ["A.md", "B.md"]);
        assert!(one.nodes[0].center && !one.nodes[1].center);
        assert_eq!(one.edges, [[0, 1]]);

        let two = local_graph(&vault.state, "A.md", 2).unwrap();
        // Sousedé B podle stupně a cesty, všichni ve vzdálenosti 2.
        assert_eq!(
            paths(&two),
            ["A.md", "B.md", "C.md", "F.md", "Projekty/E.md"]
        );
        assert_eq!(
            two.nodes.iter().map(|n| n.distance).collect::<Vec<_>>(),
            [0, 1, 2, 2, 2]
        );
        assert_eq!(two.nodes[1].degree, 4);
        assert_eq!(two.nodes[3].title, "F");

        let three = local_graph(&vault.state, "a", 3).unwrap();
        assert_eq!(three.center.as_deref(), Some("A.md"));
        assert_eq!(three.nodes.len(), 6);
        assert!(!three.truncated);
        assert_eq!(three.total, 6);
        // Hloubka mimo rozsah se ořízne.
        assert_eq!(local_graph(&vault.state, "A", 9).unwrap().depth, 3);
        assert_eq!(local_graph(&vault.state, "A", 0).unwrap().depth, 1);
    }

    #[test]
    fn a_missing_note_and_a_note_without_links() {
        let vault = vault();
        let missing = local_graph(&vault.state, "Chybí", 1).unwrap();
        assert!(!missing.found);
        assert_eq!(missing.center.as_deref(), Some("Chybí.md"));
        assert_eq!(missing.title, "Chybí");
        assert!(missing.nodes.is_empty() && missing.edges.is_empty());

        let alone = local_graph(&vault.state, "G", 2).unwrap();
        assert!(alone.found);
        assert_eq!(paths(&alone), ["G.md"]);
        assert!(alone.edges.is_empty());
        assert_eq!((alone.nodes[0].x, alone.nodes[0].y), (0.0, 0.0));
    }

    #[test]
    fn without_a_choice_the_last_edited_note_is_the_center() {
        let vault = vault();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(vault.path("C.md"))
            .unwrap()
            .set_modified(later)
            .unwrap();
        crate::api::vault::sync_index(&vault.state, false).unwrap();
        let graph = local_graph(&vault.state, "  ", 1).unwrap();
        assert_eq!(graph.center.as_deref(), Some("C.md"));
        assert_eq!(paths(&graph), ["C.md", "B.md", "D.md"]);

        let empty = TestVault::new(&[]);
        crate::api::vault::sync_index(&empty.state, false).unwrap();
        let none = local_graph(&empty.state, "", 1).unwrap();
        assert_eq!(none.center, None);
        assert!(!none.found && none.nodes.is_empty());
    }

    #[test]
    fn positions_are_deterministic_and_normalized() {
        let vault = vault();
        let first = local_graph(&vault.state, "B", 3).unwrap();
        let second = local_graph(&vault.state, "B", 3).unwrap();
        assert_eq!(first, second);
        let extent = first
            .nodes
            .iter()
            .flat_map(|n| [n.x.abs(), n.y.abs()])
            .fold(0.0f32, f32::max);
        assert!((extent - 1.0).abs() < 1e-4, "{extent}");
        assert!(
            first
                .nodes
                .iter()
                .all(|n| n.x.is_finite() && n.y.is_finite())
        );
        // Uzly se nepřekrývají do jednoho bodu.
        let a = &first.nodes[0];
        assert!(first.nodes[1..].iter().all(|n| (n.x, n.y) != (a.x, a.y)));
        let json = serde_json::to_value(&first).unwrap();
        assert_eq!(json["nodes"][0]["center"], true);
        assert!(json["edges"][0].is_array());
    }

    #[test]
    fn a_large_neighbourhood_keeps_the_nearest_notes() {
        let mut files: Vec<(String, String)> = (0..MAX_NODES + 10)
            .map(|i| (format!("Listy/L{i:03}.md"), "[[Hub]]\n".to_owned()))
            .collect();
        files.push(("Hub.md".to_owned(), "[[Daleko]]\n".to_owned()));
        files.push(("Daleko.md".to_owned(), "[[Za]]\n".to_owned()));
        files.push(("Za.md".to_owned(), String::new()));
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, t)| (p.as_str(), t.as_str()))
            .collect();
        let vault = TestVault::new(&refs);
        crate::api::vault::sync_index(&vault.state, false).unwrap();
        let graph = local_graph(&vault.state, "Hub", 2).unwrap();
        assert!(graph.truncated);
        assert_eq!(graph.total, MAX_NODES + 13);
        assert_eq!(graph.nodes.len(), MAX_NODES);
        assert_eq!(graph.nodes[0].path, "Hub.md");
        // Vynechaný je uzel ve vzdálenosti 2, sousedé zůstali.
        assert!(graph.nodes.iter().all(|n| n.distance <= 1));
        assert!(
            graph
                .edges
                .iter()
                .all(|[a, b]| *a < MAX_NODES && *b < MAX_NODES)
        );
    }
}
