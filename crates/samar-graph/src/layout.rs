//! Silové rozložení grafu: odpuzování uzlů přes mřížku (jen blízké páry), pružiny na hranách,
//! slabá gravitace ke středu a tlumení. Jeden krok je O(uzly + hrany), takže 1000 uzlů se
//! přepočítá hluboko pod 16 ms a graf zůstane plynulý.

/// Vlastnosti rozložení.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Síla odpuzování uzlů.
    pub repulsion: f32,
    /// Dosah odpuzování; dál se uzly neovlivňují (a mřížka má tuto velikost buňky).
    pub cutoff: f32,
    /// Klidová délka hrany.
    pub spring_length: f32,
    /// Tuhost pružin.
    pub spring: f32,
    /// Přitažlivost ke středu.
    pub gravity: f32,
    /// Zachování rychlosti mezi kroky (0–1).
    pub damping: f32,
    /// Nejvyšší rychlost uzlu na krok.
    pub max_speed: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            repulsion: 2000.0,
            cutoff: 140.0,
            spring_length: 60.0,
            spring: 0.06,
            gravity: 0.0005,
            damping: 0.6,
            max_speed: 18.0,
        }
    }
}

/// Nejvíc buněk mřížky na jedné ose (ochrana proti rozletěným uzlům).
const MAX_CELLS: usize = 128;

/// Rozložení: polohy, rychlosti a pracovní mřížka.
#[derive(Debug, Clone)]
pub struct Layout {
    pub params: Params,
    edges: Vec<(usize, usize)>,
    pos: Vec<[f32; 2]>,
    /// Tuhost každé hrany: u uzlů s mnoha hranami slabší, aby je pružiny nesmrštily do klubka.
    stiffness: Vec<f32>,
    vel: Vec<[f32; 2]>,
    pinned: Vec<bool>,
    force: Vec<[f32; 2]>,
    // Mřížka jako spojové seznamy: začátek buňky a další uzel ve stejné buňce.
    head: Vec<usize>,
    next: Vec<usize>,
    energy: f32,
    /// Teplota 0–1 násobí nejvyšší rychlost a s každým krokem klesá, takže se rozložení
    /// vždy zastaví (i velký hustý graf, který by jinak kmital, #138). Probudí ji `wake`/`pin`.
    temperature: f32,
}

/// Pokles teploty za krok (~600 kroků z 1 na 0,05).
const COOLING: f32 = 0.995;
/// Nejnižší teplota; pod ní se rozložení považuje za ustálené.
const FROZEN: f32 = 0.05;

impl Layout {
    /// Rozložení `count` uzlů s danými hranami; počáteční polohy jsou spirála (deterministicky).
    pub fn new(count: usize, edges: &[(usize, usize)]) -> Self {
        Self::seeded(count, edges, &[])
    }

    /// Jako [`Layout::new`], ale uzly s polohou v `seed` ji zachovají; ostatní vzniknou
    /// u prvního souseda s polohou (rozbalení sousedů), jinak na spirále.
    pub fn seeded(count: usize, edges: &[(usize, usize)], seed: &[Option<[f32; 2]>]) -> Self {
        let params = Params::default();
        let edges: Vec<(usize, usize)> = edges
            .iter()
            .copied()
            .filter(|&(a, b)| a < count && b < count && a != b)
            .collect();
        let mut pos: Vec<Option<[f32; 2]>> =
            (0..count).map(|i| seed.get(i).copied().flatten()).collect();
        let mut placed_near = vec![0u32; count];
        for _ in 0..2 {
            for &(a, b) in &edges {
                for (from, to) in [(a, b), (b, a)] {
                    if pos[to].is_none()
                        && let Some(origin) = pos[from]
                    {
                        placed_near[from] += 1;
                        let angle = placed_near[from] as f32 * 2.399_963;
                        pos[to] = Some([
                            origin[0] + params.spring_length * angle.cos(),
                            origin[1] + params.spring_length * angle.sin(),
                        ]);
                    }
                }
            }
        }
        let pos: Vec<[f32; 2]> = pos
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                p.unwrap_or_else(|| {
                    // Zlatý úhel: rovnoměrná spirála.
                    let radius = params.spring_length * (i as f32 + 1.0).sqrt();
                    let angle = i as f32 * 2.399_963;
                    [radius * angle.cos(), radius * angle.sin()]
                })
            })
            .collect();
        let mut degree = vec![0u32; count];
        for &(a, b) in &edges {
            degree[a] += 1;
            degree[b] += 1;
        }
        let stiffness = edges
            .iter()
            .map(|&(a, b)| 1.0 / degree[a].max(degree[b]).max(1) as f32)
            .collect();
        Self {
            params,
            edges,
            stiffness,
            vel: vec![[0.0; 2]; count],
            pinned: vec![false; count],
            force: vec![[0.0; 2]; count],
            head: Vec::new(),
            next: vec![usize::MAX; count],
            energy: f32::MAX,
            temperature: 1.0,
            pos,
        }
    }

    pub fn len(&self) -> usize {
        self.pos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }

    /// Polohy uzlů.
    pub fn positions(&self) -> &[[f32; 2]] {
        &self.pos
    }

    /// Přichytí uzel na místo (tažení myší); uzel se nehýbe, dokud se neuvolní.
    pub fn pin(&mut self, node: usize, at: [f32; 2]) {
        if let Some(pos) = self.pos.get_mut(node) {
            *pos = at;
            self.pinned[node] = true;
            self.vel[node] = [0.0; 2];
            self.energy = f32::MAX;
            self.temperature = 1.0;
        }
    }

    pub fn unpin(&mut self, node: usize) {
        if let Some(pinned) = self.pinned.get_mut(node) {
            *pinned = false;
        }
    }

    /// Rozložení se uklidnilo (průměrná kinetická energie je zanedbatelná).
    pub fn settled(&self) -> bool {
        !self.pos.is_empty()
            && (self.energy / (self.pos.len() as f32) < 0.01 || self.temperature <= FROZEN)
    }

    /// Znovu „rozpohybuje“ rozložení (po změně filtru nebo tažení).
    pub fn wake(&mut self) {
        self.energy = f32::MAX;
        self.temperature = 1.0;
    }

    /// Jeden krok simulace.
    pub fn step(&mut self) {
        let n = self.pos.len();
        if n == 0 {
            return;
        }
        let p = self.params;
        let max_speed = p.max_speed * self.temperature;
        self.temperature = (self.temperature * COOLING).max(FROZEN);
        self.force.iter_mut().for_each(|f| *f = [0.0; 2]);
        self.repel(p);
        for (&(a, b), &stiffness) in self.edges.iter().zip(&self.stiffness) {
            let dx = self.pos[b][0] - self.pos[a][0];
            let dy = self.pos[b][1] - self.pos[a][1];
            let d = (dx * dx + dy * dy).sqrt().max(0.01);
            let f = p.spring * stiffness * (d - p.spring_length);
            let (fx, fy) = (f * dx / d, f * dy / d);
            self.force[a][0] += fx;
            self.force[a][1] += fy;
            self.force[b][0] -= fx;
            self.force[b][1] -= fy;
        }
        let mut energy = 0.0;
        for i in 0..n {
            if self.pinned[i] {
                continue;
            }
            self.force[i][0] -= p.gravity * self.pos[i][0];
            self.force[i][1] -= p.gravity * self.pos[i][1];
            let mut v = [
                (self.vel[i][0] + self.force[i][0]) * p.damping,
                (self.vel[i][1] + self.force[i][1]) * p.damping,
            ];
            let speed = (v[0] * v[0] + v[1] * v[1]).sqrt();
            if speed > max_speed {
                v = [v[0] * max_speed / speed, v[1] * max_speed / speed];
            }
            self.vel[i] = v;
            self.pos[i][0] += v[0];
            self.pos[i][1] += v[1];
            energy += v[0] * v[0] + v[1] * v[1];
        }
        self.energy = energy;
    }

    /// Odpuzování blízkých uzlů přes mřížku s buňkou velikosti `cutoff`.
    fn repel(&mut self, p: Params) {
        let n = self.pos.len();
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for pos in &self.pos {
            for axis in 0..2 {
                min[axis] = min[axis].min(pos[axis]);
                max[axis] = max[axis].max(pos[axis]);
            }
        }
        // Buňka nesmí být menší než dosah a mřížka nesmí být příliš velká.
        let span = (max[0] - min[0]).max(max[1] - min[1]).max(1.0);
        let cell = p.cutoff.max(span / MAX_CELLS as f32);
        let cells = ((span / cell).floor() as usize + 1).min(MAX_CELLS);
        self.head.clear();
        self.head.resize(cells * cells, usize::MAX);
        let cell_of = |pos: [f32; 2]| {
            let cx = (((pos[0] - min[0]) / cell) as usize).min(cells - 1);
            let cy = (((pos[1] - min[1]) / cell) as usize).min(cells - 1);
            (cx, cy)
        };
        for i in 0..n {
            let (cx, cy) = cell_of(self.pos[i]);
            self.next[i] = self.head[cy * cells + cx];
            self.head[cy * cells + cx] = i;
        }
        let cutoff2 = p.cutoff * p.cutoff;
        for i in 0..n {
            let (cx, cy) = cell_of(self.pos[i]);
            for ny in cy.saturating_sub(1)..=(cy + 1).min(cells - 1) {
                for nx in cx.saturating_sub(1)..=(cx + 1).min(cells - 1) {
                    let mut j = self.head[ny * cells + nx];
                    while j != usize::MAX {
                        if j > i {
                            let mut dx = self.pos[i][0] - self.pos[j][0];
                            let mut dy = self.pos[i][1] - self.pos[j][1];
                            let mut d2 = dx * dx + dy * dy;
                            if d2 < cutoff2 {
                                if d2 < 0.01 {
                                    // Souběžné uzly se rozdělí deterministicky.
                                    dx = (i as f32 - j as f32) * 0.1;
                                    dy = 0.1;
                                    d2 = dx * dx + dy * dy;
                                }
                                let f = p.repulsion / d2;
                                let d = d2.sqrt();
                                let (fx, fy) = (f * dx / d, f * dy / d);
                                self.force[i][0] += fx;
                                self.force[i][1] += fy;
                                self.force[j][0] -= fx;
                                self.force[j][1] -= fy;
                            }
                        }
                        j = self.next[j];
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn chain(n: usize) -> Vec<(usize, usize)> {
        (1..n).map(|i| (i - 1, i)).collect()
    }

    #[test]
    fn layout_settles_and_keeps_linked_nodes_near_the_spring_length() {
        let mut layout = Layout::new(6, &chain(6));
        for _ in 0..800 {
            layout.step();
            if layout.settled() {
                break;
            }
        }
        assert!(layout.settled(), "rozložení se neuklidnilo");
        let pos = layout.positions();
        let d = |a: usize, b: usize| {
            ((pos[a][0] - pos[b][0]).powi(2) + (pos[a][1] - pos[b][1]).powi(2)).sqrt()
        };
        for i in 1..6 {
            let length = d(i - 1, i);
            assert!((20.0..140.0).contains(&length), "{i}: {length}");
        }
        assert!(pos.iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn disconnected_and_coincident_nodes_do_not_produce_nan() {
        let mut layout = Layout::seeded(4, &[], &[Some([0.0, 0.0]); 4]);
        for _ in 0..200 {
            layout.step();
        }
        assert!(layout.positions().iter().flatten().all(|v| v.is_finite()));
        assert_ne!(layout.positions()[0], layout.positions()[1]);
        assert!(Layout::new(0, &[]).is_empty());
        Layout::new(0, &[]).step();
    }

    #[test]
    fn pinned_nodes_stay_and_new_nodes_appear_next_to_their_neighbour() {
        let mut layout = Layout::new(3, &[(0, 1), (1, 2)]);
        layout.pin(0, [500.0, 500.0]);
        for _ in 0..50 {
            layout.step();
        }
        assert_eq!(layout.positions()[0], [500.0, 500.0]);
        layout.unpin(0);

        let seed = [Some([10.0, 10.0]), Some([70.0, 10.0]), None, None];
        let expanded = Layout::seeded(4, &[(0, 1), (1, 2), (2, 3)], &seed);
        let new = expanded.positions()[2];
        let near = ((new[0] - 70.0).powi(2) + (new[1] - 10.0).powi(2)).sqrt();
        assert!(near < 100.0, "{new:?}");
        assert_eq!(expanded.positions()[0], [10.0, 10.0]);
    }

    #[test]
    fn a_thousand_nodes_step_well_within_a_frame() {
        let n = 1000;
        let mut edges = chain(n);
        edges.extend((0..n).step_by(3).map(|i| (i, (i * 7 + 13) % n)));
        let mut layout = Layout::new(n, &edges);
        for _ in 0..20 {
            layout.step();
        }
        let started = Instant::now();
        let steps = 20;
        for _ in 0..steps {
            layout.step();
        }
        let each = started.elapsed() / steps;
        // I v debug sestavení (bez optimalizací) se vejde do snímku při 60 fps.
        assert!(each.as_millis() < 16, "krok trvá {each:?}");
        assert!(layout.positions().iter().flatten().all(|v| v.is_finite()));
    }
}

#[cfg(test)]
mod dense {
    use super::*;

    /// Náhodný graf jako ve vygenerovaném vaultu z #138: 3 odkazy na poznámku.
    pub(super) fn random_graph(n: usize) -> Vec<(usize, usize)> {
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut edges = Vec::new();
        for a in 0..n {
            for _ in 0..3 {
                let b = (next() % n as u64) as usize;
                if a != b {
                    edges.push((a, b));
                }
            }
        }
        edges
    }

    /// Medián vzdálenosti k nejbližšímu sousedovi a podíl uzlů blíž než `close`.
    pub(super) fn spread(pos: &[[f32; 2]], close: f32) -> (f32, f32) {
        let mut nearest: Vec<f32> = pos
            .iter()
            .enumerate()
            .map(|(i, a)| {
                pos.iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt())
                    .fold(f32::MAX, f32::min)
            })
            .collect();
        nearest.sort_by(f32::total_cmp);
        let overlapping = nearest.iter().filter(|d| **d < close).count() as f32 / pos.len() as f32;
        (nearest[nearest.len() / 2], overlapping)
    }

    #[test]
    fn a_dense_thousand_node_graph_spreads_out_and_stops() {
        // Vault z #138: 1000 poznámek, 3 náhodné odkazy na poznámku.
        let n = 1000;
        let mut layout = Layout::new(n, &random_graph(n));
        let mut steps = 0;
        while !layout.settled() && steps < 2000 {
            layout.step();
            steps += 1;
        }
        assert!(layout.settled(), "rozložení se nezastavilo");
        let (median, overlapping) = spread(layout.positions(), 12.0);
        assert!(median >= 15.0, "uzly v klubku: medián {median}");
        assert!(
            overlapping < 0.05,
            "překrývá se {:.0} % uzlů",
            overlapping * 100.0
        );
    }
}
