//! Rozložení orientovaných grafů (Sugiyama): odstranění cyklů, rozdělení do vrstev, dummy uzly
//! pro dlouhé hrany a popisky, snížení křížení (barycentrická metoda s transpozicí) a souřadnice.
//!
//! Layout počítá vždy shora dolů; pro `LR`/`RL`/`BT` se rozměry na vstupu prohodí a výsledek se
//! otočí. Každá hrana je dlouhá aspoň dvě vrstvy, aby se do prostředka vešel popisek (jako dagre).

use super::svg::Pt;

/// Směr toku grafu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dir {
    #[default]
    TopDown,
    BottomUp,
    LeftRight,
    RightLeft,
}

impl Dir {
    /// Z klíčového slova mermaidu (`TD`, `TB`, `BT`, `LR`, `RL`).
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_ascii_uppercase().as_str() {
            "TD" | "TB" => Some(Self::TopDown),
            "BT" => Some(Self::BottomUp),
            "LR" => Some(Self::LeftRight),
            "RL" => Some(Self::RightLeft),
            _ => None,
        }
    }

    fn horizontal(self) -> bool {
        matches!(self, Self::LeftRight | Self::RightLeft)
    }
}

/// Rozměr uzlu.
#[derive(Debug, Clone, Copy)]
pub struct LayoutNode {
    pub w: f32,
    pub h: f32,
}

/// Hrana mezi uzly s volitelným popiskem (jeho rozměr).
#[derive(Debug, Clone, Copy)]
pub struct LayoutEdge {
    pub from: usize,
    pub to: usize,
    pub label: Option<(f32, f32)>,
}

/// Nastavení rozložení.
#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub dir: Dir,
    /// Mezera mezi uzly ve stejné vrstvě.
    pub node_sep: f32,
    /// Mezera mezi vrstvami uzlů.
    pub rank_sep: f32,
}

/// Trasa hrany: body od zdroje k cíli (středy uzlů a dummy uzlů) a střed popisku.
#[derive(Debug, Clone, Default)]
pub struct Route {
    pub points: Vec<Pt>,
    pub label: Option<Pt>,
}

/// Výsledek rozložení.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub centers: Vec<Pt>,
    pub routes: Vec<Route>,
}

#[derive(Debug, Clone, Copy)]
struct Vertex {
    /// Rozměry v orientaci shora dolů.
    w: f32,
    h: f32,
    rank: usize,
    real: bool,
}

/// Rozloží graf.
pub fn layout(nodes: &[LayoutNode], edges: &[LayoutEdge], cfg: &Config) -> Layout {
    let n = nodes.len();
    if n == 0 {
        return Layout::default();
    }
    let flip = cfg.dir.horizontal();
    let swap = |w: f32, h: f32| if flip { (h, w) } else { (w, h) };

    // Hrany bez smyček; smyčky se kreslí zvlášť.
    let usable: Vec<usize> = (0..edges.len())
        .filter(|&i| edges[i].from != edges[i].to && edges[i].from < n && edges[i].to < n)
        .collect();
    let dag = acyclic(
        n,
        &usable
            .iter()
            .map(|&i| (edges[i].from, edges[i].to))
            .collect::<Vec<_>>(),
    );
    let ranks = rank(n, &dag.edges);

    let mut verts: Vec<Vertex> = nodes
        .iter()
        .zip(&ranks)
        .map(|(node, &rank)| {
            let (w, h) = swap(node.w, node.h);
            Vertex {
                w,
                h,
                rank,
                real: true,
            }
        })
        .collect();

    // Řetězce dummy uzlů pro každou použitelnou hranu.
    let mut chains: Vec<Vec<usize>> = Vec::with_capacity(usable.len());
    let mut label_vertex: Vec<Option<usize>> = Vec::with_capacity(usable.len());
    for (k, &edge_index) in usable.iter().enumerate() {
        let (u, v) = dag.edges[k];
        let len = ranks[v].saturating_sub(ranks[u]).max(1);
        let mut chain = vec![u];
        let mut label_at = None;
        let label_step = (len / 2).max(1);
        for step in 1..len {
            let (w, h) = match edges[edge_index].label {
                Some((lw, lh)) if step == label_step => swap(lw + 8.0, lh + 4.0),
                _ => (0.0, 0.0),
            };
            let id = verts.len();
            verts.push(Vertex {
                w,
                h,
                rank: ranks[u] + step,
                real: false,
            });
            if step == label_step && edges[edge_index].label.is_some() {
                label_at = Some(id);
            }
            chain.push(id);
        }
        chain.push(v);
        chains.push(chain);
        label_vertex.push(label_at);
    }

    let rank_count = verts.iter().map(|v| v.rank).max().unwrap_or(0) + 1;
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); rank_count];
    for (id, v) in verts.iter().enumerate() {
        layers[v.rank].push(id);
    }
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); verts.len()];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); verts.len()];
    for chain in &chains {
        for pair in chain.windows(2) {
            succs[pair[0]].push(pair[1]);
            preds[pair[1]].push(pair[0]);
        }
    }

    order(&mut layers, &preds, &succs);
    let xs = coordinates(&layers, &verts, &preds, &succs, cfg);

    // Svislé souřadnice: tloušťka vrstvy je nejvyšší uzel v ní.
    let gap = cfg.rank_sep / 2.0;
    let mut ys = vec![0.0f32; rank_count];
    let mut cursor = 0.0f32;
    let mut prev_half = 0.0f32;
    for (r, layer) in layers.iter().enumerate() {
        let thickness = layer.iter().map(|&v| verts[v].h).fold(0.0, f32::max);
        if r == 0 {
            cursor = thickness / 2.0;
        } else {
            cursor += prev_half + gap + thickness / 2.0;
        }
        ys[r] = cursor;
        prev_half = thickness / 2.0;
    }
    let total_h = cursor + prev_half;
    let min_x = verts
        .iter()
        .enumerate()
        .map(|(i, v)| xs[i] - v.w / 2.0)
        .fold(f32::MAX, f32::min);

    // Otočení do výsledného směru.
    let place = |x: f32, y: f32| -> Pt {
        let x = x - min_x;
        match cfg.dir {
            Dir::TopDown => Pt::new(x, y),
            Dir::BottomUp => Pt::new(x, total_h - y),
            Dir::LeftRight => Pt::new(y, x),
            Dir::RightLeft => Pt::new(total_h - y, x),
        }
    };
    let at = |id: usize| place(xs[id], ys[verts[id].rank]);

    let centers: Vec<Pt> = (0..n).map(at).collect();
    let mut routes = vec![Route::default(); edges.len()];
    for (k, &edge_index) in usable.iter().enumerate() {
        let mut points: Vec<Pt> = chains[k].iter().map(|&id| at(id)).collect();
        if dag.reversed[k] {
            points.reverse();
        }
        routes[edge_index] = Route {
            points,
            label: label_vertex[k].map(at),
        };
    }
    Layout { centers, routes }
}

struct Acyclic {
    /// Hrany po otočení zpětných (stejné pořadí jako vstup).
    edges: Vec<(usize, usize)>,
    reversed: Vec<bool>,
}

/// Odstraní cykly: hrany vedoucí při prohledávání do právě zpracovávaného uzlu se otočí.
fn acyclic(n: usize, edges: &[(usize, usize)]) -> Acyclic {
    let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (i, &(u, v)) in edges.iter().enumerate() {
        out[u].push((v, i));
    }
    let mut state = vec![0u8; n]; // 0 nenavštíven, 1 na zásobníku, 2 hotovo
    let mut reversed = vec![false; edges.len()];
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        state[start] = 1;
        while let Some(&mut (u, ref mut next)) = stack.last_mut() {
            if let Some(&(v, i)) = out[u].get(*next) {
                *next += 1;
                match state[v] {
                    0 => {
                        state[v] = 1;
                        stack.push((v, 0));
                    }
                    1 => reversed[i] = true,
                    _ => {}
                }
            } else {
                state[u] = 2;
                stack.pop();
            }
        }
    }
    let edges = edges
        .iter()
        .zip(&reversed)
        .map(|(&(u, v), &r)| if r { (v, u) } else { (u, v) })
        .collect();
    Acyclic { edges, reversed }
}

/// Vrstvy nejdelší cestou; kořeny se přitáhnou k nejbližšímu následníku.
fn rank(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    const MIN_LEN: usize = 2;
    let mut indeg = vec![0usize; n];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v) in edges {
        indeg[v] += 1;
        out[u].push(v);
    }
    let mut order = Vec::with_capacity(n);
    let mut queue: Vec<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
    let mut left = indeg.clone();
    let mut head = 0;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        order.push(u);
        for &v in &out[u] {
            left[v] -= 1;
            if left[v] == 0 {
                queue.push(v);
            }
        }
    }
    let mut ranks = vec![0usize; n];
    for &u in &order {
        for &v in &out[u] {
            ranks[v] = ranks[v].max(ranks[u] + MIN_LEN);
        }
    }
    for &u in order.iter().rev() {
        if indeg[u] == 0 && !out[u].is_empty() {
            let nearest = out[u].iter().map(|&v| ranks[v]).min().unwrap_or(MIN_LEN);
            ranks[u] = nearest.saturating_sub(MIN_LEN);
        }
    }
    ranks
}

/// Počet křížení hran mezi dvěma sousedními vrstvami.
fn crossings_between(upper: &[usize], lower: &[usize], succs: &[Vec<usize>]) -> usize {
    let mut pos = std::collections::HashMap::new();
    for (i, &v) in lower.iter().enumerate() {
        pos.insert(v, i);
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (i, &u) in upper.iter().enumerate() {
        for s in &succs[u] {
            if let Some(&j) = pos.get(s) {
                pairs.push((i, j));
            }
        }
    }
    let mut count = 0;
    for a in 0..pairs.len() {
        for b in a + 1..pairs.len() {
            let (p, q) = (pairs[a], pairs[b]);
            if (p.0 < q.0 && p.1 > q.1) || (p.0 > q.0 && p.1 < q.1) {
                count += 1;
            }
        }
    }
    count
}

fn total_crossings(layers: &[Vec<usize>], succs: &[Vec<usize>]) -> usize {
    layers
        .windows(2)
        .map(|w| crossings_between(&w[0], &w[1], succs))
        .sum()
}

/// Seřadí jednu vrstvu podle barycentra sousedů ve vrstvě `reference`; uzly bez sousedů drží místo.
fn sort_by_barycenter(layer: &mut [usize], reference: &[usize], neighbours: &[Vec<usize>]) {
    let mut pos = std::collections::HashMap::new();
    for (i, &v) in reference.iter().enumerate() {
        pos.insert(v, i as f32);
    }
    let keys: Vec<Option<f32>> = layer
        .iter()
        .map(|&v| {
            let ps: Vec<f32> = neighbours[v]
                .iter()
                .filter_map(|u| pos.get(u).copied())
                .collect();
            if ps.is_empty() {
                None
            } else {
                Some(ps.iter().sum::<f32>() / ps.len() as f32)
            }
        })
        .collect();
    let mut movable: Vec<(f32, usize)> = layer
        .iter()
        .zip(&keys)
        .filter_map(|(&v, k)| k.map(|k| (k, v)))
        .collect();
    movable.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut it = movable.into_iter();
    let fixed: Vec<Option<usize>> = layer
        .iter()
        .zip(&keys)
        .map(|(&v, k)| if k.is_none() { Some(v) } else { None })
        .collect();
    for (slot, fixed) in layer.iter_mut().zip(fixed) {
        *slot = match fixed {
            Some(v) => v,
            None => it.next().map_or(*slot, |(_, v)| v),
        };
    }
}

/// Pořadí uzlů ve vrstvách: střídavé průchody dolů a nahoru, nakonec lokální prohazování.
fn order(layers: &mut [Vec<usize>], preds: &[Vec<usize>], succs: &[Vec<usize>]) {
    if layers.len() < 2 {
        return;
    }
    // Velké grafy: jediný průchod bez počítání křížení (to je kvadratické v počtu hran).
    let edge_count: usize = succs.iter().map(Vec::len).sum();
    if edge_count > 1_500 {
        for r in 1..layers.len() {
            let (head, tail) = layers.split_at_mut(r);
            sort_by_barycenter(&mut tail[0], &head[r - 1], preds);
        }
        return;
    }
    let mut best = layers.to_vec();
    let mut best_cross = total_crossings(layers, succs);
    let total: usize = layers.iter().map(Vec::len).sum();
    let rounds = if total > 400 { 6 } else { 24 };
    for round in 0..rounds {
        if best_cross == 0 {
            break;
        }
        if round % 2 == 0 {
            for r in 1..layers.len() {
                let (head, tail) = layers.split_at_mut(r);
                sort_by_barycenter(&mut tail[0], &head[r - 1], preds);
            }
        } else {
            for r in (0..layers.len() - 1).rev() {
                let (head, tail) = layers.split_at_mut(r + 1);
                sort_by_barycenter(&mut head[r], &tail[0], succs);
            }
        }
        let cross = total_crossings(layers, succs);
        if cross < best_cross {
            best_cross = cross;
            best = layers.to_vec();
        }
    }
    layers.clone_from_slice(&best);
    if total <= 400 {
        transpose(layers, succs);
    }
}

/// Prohazuje sousední uzly, dokud to snižuje počet křížení s oběma sousedními vrstvami.
fn transpose(layers: &mut [Vec<usize>], succs: &[Vec<usize>]) {
    let local = |layers: &[Vec<usize>], r: usize| -> usize {
        let mut c = 0;
        if r > 0 {
            c += crossings_between(&layers[r - 1], &layers[r], succs);
        }
        if r + 1 < layers.len() {
            c += crossings_between(&layers[r], &layers[r + 1], succs);
        }
        c
    };
    for _ in 0..8 {
        let mut improved = false;
        for r in 0..layers.len() {
            for i in 0..layers[r].len().saturating_sub(1) {
                let before = local(layers, r);
                layers[r].swap(i, i + 1);
                if local(layers, r) < before {
                    improved = true;
                } else {
                    layers[r].swap(i, i + 1);
                }
            }
        }
        if !improved {
            break;
        }
    }
}

/// Nejmenší čtverce s nerovnostmi `x[i] <= x[i+1]` (pool adjacent violators).
fn isotonic(values: &[f32]) -> Vec<f32> {
    let mut blocks: Vec<(f32, usize)> = Vec::new(); // (součet, počet)
    for &v in values {
        blocks.push((v, 1));
        while blocks.len() > 1 {
            let (s2, c2) = blocks[blocks.len() - 1];
            let (s1, c1) = blocks[blocks.len() - 2];
            if s1 / c1 as f32 > s2 / c2 as f32 {
                blocks.truncate(blocks.len() - 2);
                blocks.push((s1 + s2, c1 + c2));
            } else {
                break;
            }
        }
    }
    let mut out = Vec::with_capacity(values.len());
    for (sum, count) in blocks {
        out.extend(std::iter::repeat_n(sum / count as f32, count));
    }
    out
}

/// Vodorovné souřadnice: uzly se opakovaně posouvají k průměru sousedů při zachování pořadí a mezer.
fn coordinates(
    layers: &[Vec<usize>],
    verts: &[Vertex],
    preds: &[Vec<usize>],
    succs: &[Vec<usize>],
    cfg: &Config,
) -> Vec<f32> {
    let mut x = vec![0.0f32; verts.len()];
    let sep = |a: usize, b: usize| -> f32 {
        let gap = if verts[a].real && verts[b].real {
            cfg.node_sep
        } else {
            (cfg.node_sep / 2.0).max(10.0)
        };
        (verts[a].w + verts[b].w) / 2.0 + gap
    };
    for layer in layers {
        let mut cursor = 0.0;
        for (i, &v) in layer.iter().enumerate() {
            if i > 0 {
                cursor += sep(layer[i - 1], v);
            }
            x[v] = cursor;
        }
        let shift = cursor / 2.0;
        for &v in layer {
            x[v] -= shift;
        }
    }
    let settle = |x: &mut [f32], layer: &[usize], toward: &dyn Fn(usize) -> Vec<usize>| {
        let mut offsets = Vec::with_capacity(layer.len());
        let mut acc = 0.0;
        for (i, &v) in layer.iter().enumerate() {
            if i > 0 {
                acc += sep(layer[i - 1], v);
            }
            offsets.push(acc);
        }
        let desired: Vec<f32> = layer
            .iter()
            .zip(&offsets)
            .map(|(&v, off)| {
                let ns = toward(v);
                let target = if ns.is_empty() {
                    x[v]
                } else {
                    ns.iter().map(|&u| x[u]).sum::<f32>() / ns.len() as f32
                };
                target - off
            })
            .collect();
        for ((&v, fit), off) in layer.iter().zip(isotonic(&desired)).zip(&offsets) {
            x[v] = fit + off;
        }
    };
    for _ in 0..10 {
        for layer in layers.iter().skip(1) {
            settle(&mut x, layer, &|v| preds[v].clone());
        }
        for layer in layers.iter().rev().skip(1) {
            settle(&mut x, layer, &|v| succs[v].clone());
        }
    }
    for layer in layers {
        settle(&mut x, layer, &|v| {
            let mut all = preds[v].clone();
            all.extend(&succs[v]);
            all
        });
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node() -> LayoutNode {
        LayoutNode { w: 80.0, h: 36.0 }
    }

    fn edge(from: usize, to: usize) -> LayoutEdge {
        LayoutEdge {
            from,
            to,
            label: None,
        }
    }

    fn cfg(dir: Dir) -> Config {
        Config {
            dir,
            node_sep: 40.0,
            rank_sep: 50.0,
        }
    }

    #[test]
    fn chain_goes_down_in_top_down() {
        let l = layout(
            &[node(), node(), node()],
            &[edge(0, 1), edge(1, 2)],
            &cfg(Dir::TopDown),
        );
        assert!(l.centers[0].y < l.centers[1].y && l.centers[1].y < l.centers[2].y);
        assert!((l.centers[0].x - l.centers[2].x).abs() < 1.0);
    }

    #[test]
    fn directions_orient_the_flow() {
        let nodes = [node(), node()];
        let e = [edge(0, 1)];
        let lr = layout(&nodes, &e, &cfg(Dir::LeftRight));
        assert!(lr.centers[0].x < lr.centers[1].x);
        let rl = layout(&nodes, &e, &cfg(Dir::RightLeft));
        assert!(rl.centers[0].x > rl.centers[1].x);
        let bt = layout(&nodes, &e, &cfg(Dir::BottomUp));
        assert!(bt.centers[0].y > bt.centers[1].y);
    }

    #[test]
    fn cycle_does_not_hang_and_keeps_all_nodes() {
        let l = layout(
            &[node(), node(), node()],
            &[edge(0, 1), edge(1, 2), edge(2, 0)],
            &cfg(Dir::TopDown),
        );
        assert_eq!(l.centers.len(), 3);
        // zpětná hrana jde stále od zdroje k cíli
        let back = &l.routes[2].points;
        assert_eq!(back.first().copied(), Some(l.centers[2]));
        assert_eq!(back.last().copied(), Some(l.centers[0]));
    }

    #[test]
    fn nodes_in_one_layer_do_not_overlap() {
        let nodes = vec![node(); 5];
        let edges: Vec<_> = (1..5).map(|i| edge(0, i)).collect();
        let l = layout(&nodes, &edges, &cfg(Dir::TopDown));
        let mut xs: Vec<f32> = l.centers[1..].iter().map(|c| c.x).collect();
        xs.sort_by(f32::total_cmp);
        assert!(xs.windows(2).all(|w| w[1] - w[0] >= 80.0));
    }

    #[test]
    fn long_edge_gets_intermediate_points_and_label_position() {
        let edges = [
            edge(0, 1),
            edge(1, 2),
            LayoutEdge {
                from: 0,
                to: 2,
                label: Some((30.0, 14.0)),
            },
        ];
        let l = layout(&[node(), node(), node()], &edges, &cfg(Dir::TopDown));
        assert!(l.routes[2].points.len() > 2);
        let label = l.routes[2].label.expect("popisek");
        assert!(label.y > l.centers[0].y && label.y < l.centers[2].y);
    }

    #[test]
    fn self_loops_and_unknown_nodes_are_ignored() {
        let l = layout(&[node()], &[edge(0, 0), edge(0, 5)], &cfg(Dir::TopDown));
        assert_eq!(l.centers.len(), 1);
        assert!(l.routes[0].points.is_empty());
    }

    #[test]
    fn crossing_reduction_untangles_a_simple_case() {
        // 0 -> 3, 1 -> 2: v pořadí 0,1 / 2,3 se hrany kříží; po seřazení ne
        let nodes = vec![node(); 4];
        let edges = [edge(0, 3), edge(1, 2)];
        let l = layout(&nodes, &edges, &cfg(Dir::TopDown));
        let a = (l.centers[0].x, l.centers[3].x);
        let b = (l.centers[1].x, l.centers[2].x);
        assert!((a.0 < b.0) == (a.1 < b.1));
    }

    #[test]
    fn isotonic_regression_pools_violations() {
        assert_eq!(isotonic(&[1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
        assert_eq!(isotonic(&[3.0, 1.0]), [2.0, 2.0]);
    }

    #[test]
    fn empty_graph_is_empty() {
        let l = layout(&[], &[], &cfg(Dir::TopDown));
        assert!(l.centers.is_empty() && l.routes.is_empty());
    }
}
