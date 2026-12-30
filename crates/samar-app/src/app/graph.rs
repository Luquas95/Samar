//! Graf odkazů a radar v tabu „Graf“ (fáze 7, ADR 0036).
//!
//! Data (poznámky, tagy, vlastnosti a odkazy) jdou z indexu; model, filtry, lokální graf, rozložení
//! a radar jsou v `samar-graph`. Tady je stav pohledu, kamera (posun a přiblížení), kreslení přes
//! Iced `canvas` a ovládání myší: tažení pozadí posouvá, kolečko přibližuje, tažení uzlu ho
//! přesouvá, klik otevře poznámku a pravé tlačítko rozbalí sousedy uzlu (jako Juggl).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use iced::widget::canvas::{self, Frame, Path, Stroke, Text};
use iced::widget::{Space, checkbox, column, container, row, text_input};
use iced::{Color, Element, Length, Point, Rectangle, Size, Vector, mouse};
use samar_graph::{Filter, Graph, GroupBy, Layout, NoteNode, RINGS, RadarItem, RadarPoint, radar};
use samar_index::{Answer, Lookup, PageInfo};

use super::bars::plural;
use super::focus_ring::stop_id;
use super::links::Pending;
use super::shifted::Shifted;
use super::sidebar::text_width;
use super::{Message, Samar};
use crate::style;

/// Pseudo-cesta tabu s grafem (viz `workspace::GRAPH_VIEW`).
pub(crate) use crate::workspace::GRAPH_VIEW;

/// Rychlost animace rozložení: jeden krok za snímek při 60 fps.
pub(crate) const FRAME: std::time::Duration = std::time::Duration::from_millis(16);
/// Kroky simulace hned po sestavení grafu, aby se neukázal chaos.
const WARMUP_STEPS: usize = 60;
/// Nejvyšší počet popisků uzlů najednou.
const MAX_LABELS: usize = 120;
/// Od jakého přiblížení se popisky uzlů kreslí, jejich písmo a mezera od uzlu.
const LABEL_ZOOM: f32 = 0.8;
const LABEL_SIZE: f32 = 13.0;
const LABEL_GAP: f32 = 4.0;
/// Okraj (v bodech) kolem plátna, který se kreslí navíc. O tolik jde graf posunout tažením bez
/// nového kreslení geometrie (#138).
const PAN_MARGIN: f32 = 300.0;
/// Barvy skupin (tag nebo složka); doplňují barvy tématu.
const PALETTE: [(u8, u8, u8); 8] = [
    (0x61, 0xaf, 0xef),
    (0xe5, 0xc0, 0x7b),
    (0xc6, 0x78, 0xdd),
    (0xe0, 0x6c, 0x75),
    (0x56, 0xb6, 0xc2),
    (0xd1, 0x9a, 0x66),
    (0x98, 0xc3, 0x79),
    (0xbe, 0x5a, 0x9c),
];

/// Barva skupin, na které v [`PALETTE`] nezbylo místo; jiná než barva uzlu bez skupiny.
const REST_COLOR: (u8, u8, u8) = (0x80, 0x86, 0x90);
/// Pořadí skupiny „ostatní“, hned za barvami palety.
const REST: usize = PALETTE.len();

/// Přidělí skupinám barvy: vlastní dostane jen tolik nejčastějších, kolik je v paletě odlišných
/// barev, ostatní se sloučí do „ostatní“. Vrací barvu každé původní skupiny a názvy v legendě.
fn color_slots(
    names: &[String],
    members: impl Iterator<Item = usize>,
) -> (Vec<usize>, Vec<String>) {
    if names.len() <= PALETTE.len() {
        return ((0..names.len()).collect(), names.to_vec());
    }
    let mut counts = vec![0_usize; names.len()];
    for group in members {
        if let Some(count) = counts.get_mut(group) {
            *count += 1;
        }
    }
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by_key(|&group| std::cmp::Reverse(counts[group]));
    order.truncate(PALETTE.len());
    // V legendě zůstávají skupiny v původním (abecedním) pořadí.
    order.sort_unstable();
    let slots = (0..names.len())
        .map(|group| order.iter().position(|&kept| kept == group).unwrap_or(REST))
        .collect();
    let mut shown: Vec<String> = order.iter().map(|&group| names[group].clone()).collect();
    shown.push("ostatní".to_owned());
    (slots, shown)
}

/// Co graf ukazuje.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Mode {
    /// Celý vault s filtry.
    #[default]
    Global,
    /// Okolí otevřené poznámky.
    Local,
    /// Poznámky podle témat a priority.
    Radar,
}

/// Zprávy pohledu.
#[derive(Debug, Clone)]
pub(crate) enum GraphMessage {
    Mode(Mode),
    Group(GroupBy),
    Folder(String),
    Tag(String),
    Text(String),
    Orphans(bool),
    Depth(usize),
    Labels(bool),
    /// Rozbalit nebo sbalit legendu barev.
    Legend(bool),
    /// Posun kamery o vektor v bodech obrazovky.
    Pan(Vector),
    /// Konec posunu tažením: geometrie se nakreslí znovu pro nový posun.
    PanEnd,
    /// Skutečná velikost plátna (pro přizpůsobení kamery).
    CanvasSize(Size),
    /// Přiblížení o násobek kolem bodu plátna.
    Zoom {
        factor: f32,
        at: Point,
        size: Size,
    },
    Hover(Option<usize>),
    /// Tažení uzlu: nová poloha v bodech plátna.
    DragNode {
        node: usize,
        at: Point,
        size: Size,
    },
    DragEnd,
    /// Otevřít poznámku uzlu.
    Open(usize),
    /// Rozbalit nebo sbalit sousedy uzlu (jen v lokálním grafu).
    Expand(usize),
    /// Vrátit kameru a znovu rozložit.
    Reset,
    /// Přepočítat data z indexu.
    Refresh,
}

/// Kamera: bod `[0, 0]` světa je ve středu plátna posunutý o `pan`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Camera {
    pub pan: Vector,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            pan: Vector::new(0.0, 0.0),
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// Bod světa → bod plátna.
    pub fn to_screen(self, world: [f32; 2], size: Size) -> Point {
        Point::new(
            size.width / 2.0 + self.pan.x + world[0] * self.zoom,
            size.height / 2.0 + self.pan.y + world[1] * self.zoom,
        )
    }

    /// Bod plátna → bod světa.
    pub fn to_world(self, screen: Point, size: Size) -> [f32; 2] {
        [
            (screen.x - size.width / 2.0 - self.pan.x) / self.zoom,
            (screen.y - size.height / 2.0 - self.pan.y) / self.zoom,
        ]
    }

    /// Přiblíží o `factor` tak, aby bod `at` zůstal na místě.
    pub fn zoom_at(&mut self, factor: f32, at: Point, size: Size) {
        let before = self.to_world(at, size);
        self.zoom = (self.zoom * factor).clamp(0.05, 8.0);
        let after = self.to_screen(before, size);
        self.pan = Vector::new(self.pan.x + at.x - after.x, self.pan.y + at.y - after.y);
    }

    /// Kamera, ve které se všechny body vejdou do plátna s okrajem.
    pub fn fit(points: &[[f32; 2]], size: Size) -> Self {
        if points.is_empty() {
            return Self::default();
        }
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in points {
            for axis in 0..2 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
        }
        let (w, h) = ((max[0] - min[0]).max(1.0), (max[1] - min[1]).max(1.0));
        let zoom = ((size.width - 80.0).max(40.0) / w)
            .min((size.height - 80.0).max(40.0) / h)
            .clamp(0.05, 2.0);
        let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
        Self {
            pan: Vector::new(-center[0] * zoom, -center[1] * zoom),
            zoom,
        }
    }
}

/// Levý okraj popisku širokého `width` u uzlu na `x` s poloměrem `r`: vpravo od uzlu, a když by
/// tam přetekl plátno široké `room`, vlevo. Popisek uzlu mimo plátno zůstává vpravo.
fn label_left(x: f32, r: f32, width: f32, room: f32) -> f32 {
    let right = x + r + LABEL_GAP;
    if x > room || right + width <= room {
        return right;
    }
    let left = x - r - LABEL_GAP - width;
    if left >= 0.0 {
        left
    } else {
        // Nevejde se na žádnou stranu: přisune se k okraji, aby byl vidět co nejdelší.
        (room - width).max(0.0)
    }
}

/// Uzel pod bodem plátna (nejbližší, jehož kruh bod pokrývá).
pub(crate) fn node_at(
    positions: &[[f32; 2]],
    radii: &[f32],
    camera: Camera,
    size: Size,
    at: Point,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, pos) in positions.iter().enumerate() {
        let p = camera.to_screen(*pos, size);
        let reach = (radii[i] * camera.zoom.sqrt()).max(6.0) + 2.0;
        let d = ((p.x - at.x).powi(2) + (p.y - at.y).powi(2)).sqrt();
        if d <= reach && best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Poloměr uzlu podle stupně (v bodech světa) a základní velikosti.
fn radius_of(degree: usize, base: f32) -> f32 {
    base + (degree as f32).sqrt() * base * 0.35
}

/// Stav pohledu.
pub(crate) struct GraphState {
    pub mode: Mode,
    pages: Arc<Vec<PageInfo>>,
    links: Vec<(String, String)>,
    pages_ready: bool,
    links_ready: bool,
    full: Graph,
    pub filter: Filter,
    pub group_by: GroupBy,
    pub depth: usize,
    pub labels: bool,
    /// Je rozbalená legenda barev?
    legend: bool,
    node_size: f32,
    topic_key: String,
    priority_key: String,
    /// Poznámka, kolem které se kreslí lokální graf.
    pub center: Option<String>,
    /// Poznámky, jejichž sousedé jsou rozbalení (Juggl).
    expanded: BTreeSet<String>,
    graph: Graph,
    original: Vec<usize>,
    groups: Vec<Option<usize>>,
    group_names: Vec<String>,
    radii: Vec<f32>,
    /// Šířky popisků uzlů v bodech obrazovky.
    label_widths: Vec<f32>,
    layout: Layout,
    pub camera: Camera,
    canvas_size: Size,
    /// Kamera sleduje celé rozložení, dokud s ní uživatel nepohne (posun, přiblížení, tažení
    /// uzlu). Jinak by zůstala nastavená podle rozložení po prvních krocích a ustálený graf by byl
    /// malé klubko uprostřed (#138).
    follow: bool,
    pub hover: Option<usize>,
    radar_topics: Vec<String>,
    /// Barva každého tématu radaru a názvy barev v legendě.
    radar_slots: Vec<usize>,
    radar_names: Vec<String>,
    radar_points: Vec<RadarPoint>,
    radar_items: Vec<RadarItem>,
    pub cache: canvas::Cache,
    /// Posun kamery, pro který je nakreslená geometrie v `cache`. Při tažení se geometrie jen
    /// přeloží o rozdíl proti `camera.pan` a znovu se netesseluje (#138).
    drawn_pan: Vector,
    pub request: (u64, u64),
    /// Naposledy převzaté volby z nastavení; stejné se znovu neaplikují (přepínače v liště zůstanou).
    options: Option<GraphOptions>,
}

impl Default for GraphState {
    fn default() -> Self {
        Self {
            mode: Mode::Global,
            pages: Arc::default(),
            links: Vec::new(),
            pages_ready: false,
            links_ready: false,
            full: Graph::default(),
            filter: Filter::default(),
            group_by: GroupBy::Tag,
            depth: 2,
            labels: true,
            legend: false,
            node_size: 5.0,
            topic_key: "topic".to_owned(),
            priority_key: "priority".to_owned(),
            center: None,
            expanded: BTreeSet::new(),
            graph: Graph::default(),
            original: Vec::new(),
            groups: Vec::new(),
            group_names: Vec::new(),
            radii: Vec::new(),
            label_widths: Vec::new(),
            layout: Layout::new(0, &[]),
            camera: Camera::default(),
            canvas_size: Size::new(800.0, 600.0),
            follow: true,
            hover: None,
            radar_topics: Vec::new(),
            radar_slots: Vec::new(),
            radar_names: Vec::new(),
            radar_points: Vec::new(),
            radar_items: Vec::new(),
            cache: canvas::Cache::default(),
            drawn_pan: Vector::new(0.0, 0.0),
            request: (0, 0),
            options: None,
        }
    }
}

impl std::fmt::Debug for GraphState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphState")
            .field("mode", &self.mode)
            .field("nodes", &self.graph.nodes.len())
            .finish_non_exhaustive()
    }
}

impl GraphState {
    /// Přijala se obě data z indexu?
    fn ready(&self) -> bool {
        self.pages_ready && self.links_ready
    }

    /// Hýbe se rozložení (a je třeba pravidelně překreslovat)?
    pub fn is_animating(&self) -> bool {
        self.mode != Mode::Radar && !self.layout.is_empty() && !self.layout.settled()
    }

    /// Počet zobrazených uzlů a hran.
    pub fn counts(&self) -> (usize, usize) {
        match self.mode {
            Mode::Radar => (self.radar_points.len(), 0),
            _ => (self.graph.nodes.len(), self.graph.edges.len()),
        }
    }

    /// Kamera na celý graf: počítá i s popisky vpravo od uzlů, dokud se kvůli nim nemusí
    /// oddálit tak, že by se popisky přestaly kreslit.
    fn fitted(&self) -> Camera {
        let points = self.layout.positions();
        let size = self.canvas_size;
        let plain = Camera::fit(points, size);
        if !self.labels || plain.zoom < LABEL_ZOOM || points.is_empty() {
            return plain;
        }
        // Vodorovný rozsah uzlů s popisky při přiblížení `zoom`, bez posunu kamery.
        let extent = |zoom: f32| {
            points
                .iter()
                .zip(self.radii.iter().zip(&self.label_widths))
                .fold(
                    (f32::MAX, f32::MIN),
                    |(left, right), (p, (radius, width))| {
                        let r = radius * zoom.sqrt();
                        let x = p[0] * zoom;
                        (left.min(x - r), right.max(x + r + LABEL_GAP + width))
                    },
                )
        };
        let room = size.width - 40.0;
        let fits = |zoom: f32| {
            let (left, right) = extent(zoom);
            right - left <= room
        };
        let mut zoom = plain.zoom;
        if !fits(zoom) {
            let (mut low, mut high) = (LABEL_ZOOM, zoom);
            if !fits(low) {
                // Ani tak se nevejdou: popisky u kraje se kreslí vlevo od uzlu.
                return plain;
            }
            for _ in 0..12 {
                let middle = (low + high) / 2.0;
                if fits(middle) {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            zoom = low;
        }
        let (left, right) = extent(zoom);
        Camera {
            pan: Vector::new(-(left + right) / 2.0, plain.pan.y / plain.zoom * zoom),
            zoom,
        }
    }

    /// Skupiny pro legendu: název a barva (`None` = uzly bez skupiny).
    fn legend_groups(&self) -> Vec<(String, Option<usize>)> {
        let names = match self.mode {
            Mode::Radar => &self.radar_names,
            _ => &self.group_names,
        };
        let mut groups: Vec<(String, Option<usize>)> = names
            .iter()
            .enumerate()
            .map(|(index, name)| (name.clone(), Some(index)))
            .collect();
        if self.mode != Mode::Radar && self.groups.contains(&None) {
            let rest = match self.group_by {
                GroupBy::Tag => "bez tagu",
                GroupBy::Folder => "kořen vaultu",
                GroupBy::None => "poznámky",
            };
            groups.push((rest.to_owned(), None));
        }
        groups
    }

    /// Zahodí nakreslenou geometrii; nová se nakreslí pro aktuální posun kamery.
    fn redraw(&mut self) {
        self.cache.clear();
        self.drawn_pan = self.camera.pan;
    }

    /// O kolik se má nakreslená geometrie přeložit, aby odpovídala aktuálnímu posunu.
    fn pan_offset(&self) -> Vector {
        if self.mode == Mode::Radar {
            return Vector::new(0.0, 0.0);
        }
        self.camera.pan - self.drawn_pan
    }

    /// Nechá rozložení ustálit hned (nejvýš `limit` kroků) a kameru nastaví na celý graf.
    /// Widget plochy se pak nehýbe a nepotřebuje časovač.
    pub fn settle(&mut self, limit: usize) {
        let mut steps = 0;
        while self.is_animating() && steps < limit {
            self.layout.step();
            steps += 1;
        }
        self.camera = self.fitted();
        self.follow = true;
        self.redraw();
    }

    /// Ukazuje graf něco (data přišla a výsledek není prázdný)?
    pub fn has_nodes(&self) -> bool {
        self.ready() && self.counts().0 > 0
    }

    /// Jeden krok animace (volá se z časovače).
    pub fn tick(&mut self) {
        if self.is_animating() {
            self.layout.step();
            if self.follow {
                self.camera = self.fitted();
            }
            self.redraw();
        }
    }

    /// Sestaví graf, radar a rozložení podle režimu a filtrů; polohy známých uzlů zachová.
    pub fn rebuild(&mut self) {
        if !self.ready() {
            return;
        }
        let previous: HashMap<String, [f32; 2]> = self
            .graph
            .nodes
            .iter()
            .zip(self.layout.positions())
            .map(|(n, p)| (n.path.clone(), *p))
            .collect();
        let (graph, original) = match self.mode {
            Mode::Local => {
                let mut centers: Vec<(String, usize)> = self
                    .center
                    .iter()
                    .map(|c| (c.clone(), self.depth))
                    .collect();
                centers.extend(self.expanded.iter().map(|p| (p.clone(), 1)));
                self.full
                    .local_multi(&centers)
                    .unwrap_or_else(|| (Graph::default(), Vec::new()))
            }
            _ => self.full.filtered(&self.filter),
        };
        let (groups, names) = graph.groups(self.group_by);
        let (slots, names) = color_slots(&names, groups.iter().copied().flatten());
        let groups = groups
            .into_iter()
            .map(|group| group.and_then(|group| slots.get(group).copied()))
            .collect();
        let degrees = graph.degrees();
        self.radii = degrees
            .iter()
            .map(|d| radius_of(*d, self.node_size))
            .collect();
        // Přesné měření jen tam, kde se popisky opravdu ukážou; velký graf je kreslí až po
        // přiblížení a stačí mu odhad.
        let exact = graph.nodes.len() <= MAX_LABELS;
        self.label_widths = graph
            .nodes
            .iter()
            .map(|node| {
                if exact {
                    text_width(&node.title, iced::Font::default(), LABEL_SIZE)
                } else {
                    node.title.chars().count() as f32 * LABEL_SIZE * 0.55
                }
            })
            .collect();
        let seed: Vec<Option<[f32; 2]>> = graph
            .nodes
            .iter()
            .map(|n| previous.get(&n.path).copied())
            .collect();
        let fresh = seed.iter().all(Option::is_none);
        self.layout = Layout::seeded(graph.nodes.len(), &graph.edges, &seed);
        self.layout.wake();
        if fresh {
            for _ in 0..WARMUP_STEPS {
                self.layout.step();
            }
            self.camera = self.fitted();
            self.follow = true;
        }
        self.graph = graph;
        self.original = original;
        self.groups = groups;
        self.group_names = names;
        self.hover = None;
        self.rebuild_radar();
        self.redraw();
    }

    fn rebuild_radar(&mut self) {
        let items: Vec<RadarItem> = self
            .pages
            .iter()
            .map(|page| {
                let property = |key: &str| {
                    page.props
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))
                        .map(|(_, v)| v.clone())
                };
                RadarItem {
                    path: page.path.clone(),
                    title: note_name(&page.path),
                    topic: property(&self.topic_key)
                        .or_else(|| page.tags.first().cloned())
                        .unwrap_or_default(),
                    priority: property(&self.priority_key).unwrap_or_default(),
                }
            })
            .collect();
        let (topics, points) = radar(&items);
        (self.radar_slots, self.radar_names) =
            color_slots(&topics, points.iter().map(|point| point.topic));
        self.radar_topics = topics;
        self.radar_points = points;
        self.radar_items = items;
    }

    /// Cesta poznámky zobrazeného uzlu; v radaru je `node` index bodu do `radar_items` (#137).
    fn path_of(&self, node: usize) -> Option<&str> {
        match self.mode {
            Mode::Radar => self.radar_items.get(node).map(|i| i.path.as_str()),
            _ => self.graph.nodes.get(node).map(|n| n.path.as_str()),
        }
    }

    /// Zpracuje zprávu pohledu. Vrací cestu poznámky, kterou má aplikace otevřít.
    pub fn update(&mut self, message: GraphMessage) -> GraphEffect {
        match message {
            GraphMessage::Mode(mode) => {
                self.mode = mode;
                self.expanded.clear();
                self.rebuild();
            }
            GraphMessage::Group(group) => {
                self.group_by = group;
                self.rebuild();
            }
            GraphMessage::Folder(folder) => {
                self.filter.folder = folder;
                self.rebuild();
            }
            GraphMessage::Tag(tag) => {
                self.filter.tag = tag;
                self.rebuild();
            }
            GraphMessage::Text(text) => {
                self.filter.text = text;
                self.rebuild();
            }
            GraphMessage::Orphans(on) => {
                self.filter.orphans = on;
                self.rebuild();
            }
            GraphMessage::Depth(depth) => {
                self.depth = depth.clamp(1, 6);
                self.rebuild();
            }
            GraphMessage::Labels(on) => {
                self.labels = on;
                self.redraw();
            }
            GraphMessage::Legend(on) => self.legend = on,
            GraphMessage::Pan(delta) => {
                self.follow = false;
                self.camera.pan =
                    Vector::new(self.camera.pan.x + delta.x, self.camera.pan.y + delta.y);
                // Geometrie se kreslí s okrajem `PAN_MARGIN`; dál se už musí nakreslit znovu.
                let offset = self.pan_offset();
                if offset.x.abs() > PAN_MARGIN || offset.y.abs() > PAN_MARGIN {
                    self.redraw();
                }
            }
            GraphMessage::CanvasSize(size) => {
                self.canvas_size = size;
                if self.follow {
                    self.camera = self.fitted();
                    self.redraw();
                }
            }
            GraphMessage::PanEnd => {
                if self.pan_offset() != Vector::new(0.0, 0.0) {
                    self.redraw();
                }
            }
            GraphMessage::Zoom { factor, at, size } => {
                self.follow = false;
                self.canvas_size = size;
                self.camera.zoom_at(factor, at, size);
                self.redraw();
            }
            GraphMessage::Hover(hover) => {
                if self.hover != hover {
                    self.hover = hover;
                    self.redraw();
                }
            }
            GraphMessage::DragNode { node, at, size } => {
                self.follow = false;
                self.canvas_size = size;
                let world = self.camera.to_world(at, size);
                self.layout.pin(node, world);
                self.redraw();
            }
            GraphMessage::DragEnd => {
                for node in 0..self.layout.len() {
                    self.layout.unpin(node);
                }
                self.layout.wake();
            }
            GraphMessage::Open(node) => {
                if let Some(path) = self.path_of(node) {
                    return GraphEffect::Open(path.to_owned());
                }
            }
            GraphMessage::Expand(node) => {
                if self.mode == Mode::Local
                    && let Some(path) = self.path_of(node).map(str::to_owned)
                    && !self.expanded.remove(&path)
                {
                    self.expanded.insert(path);
                }
                self.rebuild();
            }
            GraphMessage::Reset => {
                self.expanded.clear();
                self.layout = Layout::seeded(self.graph.nodes.len(), &self.graph.edges, &[]);
                self.layout.wake();
                for _ in 0..WARMUP_STEPS {
                    self.layout.step();
                }
                self.camera = self.fitted();
                self.follow = true;
                self.redraw();
            }
            GraphMessage::Refresh => return GraphEffect::Reload,
        }
        GraphEffect::None
    }

    /// Přijme poznámky z indexu.
    pub fn set_pages(&mut self, pages: Vec<PageInfo>) {
        self.pages = Arc::new(pages);
        self.pages_ready = true;
        self.rebuild_full();
    }

    /// Přijme odkazy z indexu.
    pub fn set_links(&mut self, links: Vec<(String, String)>) {
        self.links = links;
        self.links_ready = true;
        self.rebuild_full();
    }

    fn rebuild_full(&mut self) {
        if !self.ready() {
            return;
        }
        let nodes: Vec<NoteNode> = self
            .pages
            .iter()
            .map(|page| NoteNode {
                path: page.path.clone(),
                // Uzel se jmenuje jako soubor ve stromu, ne podle prvního nadpisu (#224).
                title: note_name(&page.path),
                tags: page.tags.clone(),
            })
            .collect();
        self.full = Graph::new(nodes, self.links.iter().cloned());
        self.rebuild();
    }

    /// Převezme volby ze schématu nastavení (velikost uzlů, popisky, skupiny, klíče radaru).
    pub fn apply_options(&mut self, options: &GraphOptions) {
        if self.options.as_ref() == Some(options) {
            return;
        }
        self.options = Some(options.clone());
        self.group_by = options.group_by;
        self.filter.orphans = options.orphans;
        self.labels = options.labels;
        self.depth = options.depth;
        self.node_size = options.node_size;
        self.topic_key = options.topic_key.clone();
        self.priority_key = options.priority_key.clone();
        self.rebuild();
    }

    /// Povolí nové načtení dat (dotazy ještě nejsou zodpovězené).
    pub fn mark_stale(&mut self) {
        self.pages_ready = false;
        self.links_ready = false;
    }
}

/// Co má aplikace po zprávě udělat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GraphEffect {
    None,
    Open(String),
    Reload,
}

/// Volby grafu ze schématu nastavení.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GraphOptions {
    pub group_by: GroupBy,
    pub orphans: bool,
    pub labels: bool,
    pub depth: usize,
    pub node_size: f32,
    pub topic_key: String,
    pub priority_key: String,
}

/// Barva skupiny `index`, nebo barva uzlu bez skupiny.
fn group_color(index: Option<usize>, fallback: Color) -> Color {
    match index {
        Some(i) => {
            let (r, g, b) = PALETTE.get(i).copied().unwrap_or(REST_COLOR);
            Color::from_rgb8(r, g, b)
        }
        None => fallback,
    }
}

/// Barvy kresby z tématu.
#[derive(Debug, Clone, Copy)]
struct Palette {
    node: Color,
    line: Color,
    text: Color,
    accent: Color,
    muted: Color,
}

/// Stav myši uvnitř plátna (nepatří do modelu).
#[derive(Debug, Default)]
pub(crate) struct Interaction {
    /// Uzel, který se zrovna táhne, a zda se mezitím pohnul.
    node: Option<(usize, bool)>,
    /// Poslední bod tažení pozadí.
    pan: Option<Point>,
}

/// Plátno grafu a radaru.
struct GraphCanvas<'a> {
    state: &'a GraphState,
    palette: Palette,
    /// Zpráva aplikace pro zprávu grafu (pohled Graf, nebo widget plochy).
    route: fn(GraphMessage) -> Message,
}

impl GraphCanvas<'_> {
    fn draw_graph(&self, frame: &mut Frame, size: Size) {
        let state = self.state;
        // Kreslí se pro posun `drawn_pan`, rozdíl proti kameře dorovná `Shifted` (#138).
        let camera = Camera {
            pan: state.drawn_pan,
            ..state.camera
        };
        let positions = state.layout.positions();
        let hover = state.hover;
        let screen: Vec<Point> = positions
            .iter()
            .map(|p| camera.to_screen(*p, size))
            .collect();
        // Co je celé mimo plátno, se netesseluje (přiblížený velký graf, #138).
        let margin = PAN_MARGIN + 20.0;
        let view = Rectangle::new(
            Point::new(-margin, -margin),
            Size::new(size.width + 2.0 * margin, size.height + 2.0 * margin),
        );
        let on_screen = |a: Point, c: Point| {
            let (left, right) = (a.x.min(c.x), a.x.max(c.x));
            let (top, bottom) = (a.y.min(c.y), a.y.max(c.y));
            right >= view.x
                && left <= view.x + view.width
                && bottom >= view.y
                && top <= view.y + view.height
        };
        // Všechny hrany jednou cestou (jedna tesalace), hrany označeného uzlu zvlášť.
        let edges = Path::new(|b| {
            for &(a, c) in &state.graph.edges {
                if Some(a) != hover && Some(c) != hover && on_screen(screen[a], screen[c]) {
                    b.move_to(screen[a]);
                    b.line_to(screen[c]);
                }
            }
        });
        // Hrany barvou `muted`: tmavá `border` měla proti černé kontrast 1,1:1 a graf se
        // rozpadal na tečky (UX-28); `muted` má 3,6:1, nad hranicí 3:1 pro grafické prvky.
        frame.stroke(
            &edges,
            Stroke::default()
                .with_width(1.0)
                .with_color(self.palette.muted),
        );
        if let Some(h) = hover {
            let linked = Path::new(|b| {
                for &(a, c) in &state.graph.edges {
                    if a == h || c == h {
                        b.move_to(screen[a]);
                        b.line_to(screen[c]);
                    }
                }
            });
            frame.stroke(
                &linked,
                Stroke::default()
                    .with_width(1.8)
                    .with_color(self.palette.accent),
            );
        }
        // Uzly po skupinách: jedna cesta na barvu.
        let groups = state.group_names.len().max(1);
        for group in std::iter::once(None).chain((0..groups).map(Some)) {
            let color = group_color(group, self.palette.node);
            let path = Path::new(|b| {
                for (i, point) in screen.iter().enumerate() {
                    if state.groups[i] == group && view.contains(*point) {
                        let r = (state.radii[i] * camera.zoom.sqrt()).max(2.0);
                        b.circle(*point, r);
                    }
                }
            });
            frame.fill(&path, color);
        }
        if let Some(h) = hover {
            let r = (state.radii[h] * camera.zoom.sqrt()).max(2.0) + 3.0;
            frame.stroke(
                &Path::circle(screen[h], r),
                Stroke::default()
                    .with_width(2.0)
                    .with_color(self.palette.accent),
            );
        }
        // Popisky: označený vždy, ostatní při dostatečném přiblížení a jen v okně.
        let visible = Rectangle::new(
            Point::new(-PAN_MARGIN, -PAN_MARGIN),
            Size::new(
                size.width + 2.0 * PAN_MARGIN,
                size.height + 2.0 * PAN_MARGIN,
            ),
        );
        let mut drawn = 0;
        for (i, point) in screen.iter().enumerate() {
            let show = Some(i) == hover
                || (state.labels && camera.zoom >= LABEL_ZOOM && drawn < MAX_LABELS);
            if !show || !visible.contains(*point) {
                continue;
            }
            drawn += 1;
            let r = (state.radii[i] * camera.zoom.sqrt()).max(2.0);
            frame.fill_text(Text {
                content: state.graph.nodes[i].title.clone(),
                position: Point::new(
                    label_left(point.x, r, state.label_widths[i], size.width),
                    point.y - 7.0,
                ),
                color: if Some(i) == hover {
                    self.palette.accent
                } else {
                    self.palette.text
                },
                size: LABEL_SIZE.into(),
                ..Text::default()
            });
        }
    }

    fn draw_radar(&self, frame: &mut Frame, size: Size) {
        let state = self.state;
        let center = Point::new(size.width / 2.0, size.height / 2.0);
        let radius = (size.width.min(size.height) / 2.0 - 40.0).max(60.0);
        let ring = |frame: &mut Frame, k: usize| {
            frame.stroke(
                &Path::circle(center, radius * (k as f32 + 1.0) / RINGS as f32),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(self.palette.line),
            );
        };
        for k in 0..RINGS {
            ring(frame, k);
        }
        let names = ["Vysoká", "Střední", "Nízká", "Bez priority"];
        for (k, name) in names.iter().enumerate().take(RINGS) {
            frame.fill_text(Text {
                content: (*name).to_owned(),
                position: Point::new(
                    center.x + 4.0,
                    center.y - radius * (k as f32 + 1.0) / RINGS as f32 + 2.0,
                ),
                color: self.palette.muted,
                size: 11.0.into(),
                ..Text::default()
            });
        }
        let sectors = state.radar_topics.len().max(1) as f32;
        for (i, topic) in state.radar_topics.iter().enumerate() {
            let angle = i as f32 / sectors * std::f32::consts::TAU;
            let edge = Point::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            );
            frame.stroke(
                &Path::line(center, edge),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(self.palette.line),
            );
            let mid = angle + std::f32::consts::TAU / sectors / 2.0;
            let width = text_width(topic, iced::Font::default(), LABEL_SIZE);
            let left = center.x + (radius + 14.0) * mid.cos() - 20.0;
            frame.fill_text(Text {
                content: topic.clone(),
                position: Point::new(
                    left.min(size.width - width).max(0.0),
                    center.y + (radius + 14.0) * mid.sin() - 6.0,
                ),
                color: group_color(state.radar_slots.get(i).copied(), self.palette.text),
                size: LABEL_SIZE.into(),
                ..Text::default()
            });
        }
        for point in &state.radar_points {
            let at = Point::new(center.x + radius * point.x, center.y + radius * point.y);
            frame.fill(
                &Path::circle(at, 5.0),
                group_color(
                    state.radar_slots.get(point.topic).copied(),
                    self.palette.node,
                ),
            );
            if state.hover == Some(point.item) {
                frame.stroke(
                    &Path::circle(at, 8.0),
                    Stroke::default()
                        .with_width(2.0)
                        .with_color(self.palette.accent),
                );
                let title = &state.radar_items[point.item].title;
                let width = text_width(title, iced::Font::default(), LABEL_SIZE);
                frame.fill_text(Text {
                    content: title.clone(),
                    position: Point::new(label_left(at.x, 6.0, width, size.width), at.y - 7.0),
                    color: self.palette.accent,
                    size: LABEL_SIZE.into(),
                    ..Text::default()
                });
            }
        }
    }

    /// Uzel nebo bod radaru pod kurzorem.
    fn hit(&self, at: Point, size: Size) -> Option<usize> {
        let state = self.state;
        match state.mode {
            Mode::Radar => {
                let center = Point::new(size.width / 2.0, size.height / 2.0);
                let radius = (size.width.min(size.height) / 2.0 - 40.0).max(60.0);
                state
                    .radar_points
                    .iter()
                    .find(|p| {
                        let x = center.x + radius * p.x;
                        let y = center.y + radius * p.y;
                        ((x - at.x).powi(2) + (y - at.y).powi(2)).sqrt() <= 8.0
                    })
                    .map(|p| p.item)
            }
            _ => node_at(
                state.layout.positions(),
                &state.radii,
                state.camera,
                size,
                at,
            ),
        }
    }
}

impl canvas::Program<Message> for GraphCanvas<'_> {
    type State = Interaction;

    fn update(
        &self,
        interaction: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let size = bounds.size();
        let route = self.route;
        let publish = |m: GraphMessage| Some(canvas::Action::publish(route(m)));
        let radar = self.state.mode == Mode::Radar;
        if size != self.state.canvas_size {
            return publish(GraphMessage::CanvasSize(size));
        }
        match event {
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = cursor.position_in(bounds)?;
                if let Some((node, moved)) = &mut interaction.node {
                    *moved = true;
                    return publish(GraphMessage::DragNode {
                        node: *node,
                        at,
                        size,
                    });
                }
                if let Some(last) = interaction.pan {
                    interaction.pan = Some(at);
                    return publish(GraphMessage::Pan(Vector::new(at.x - last.x, at.y - last.y)));
                }
                let hover = self.hit(at, size);
                (hover != self.state.hover)
                    .then(|| canvas::Action::publish(route(GraphMessage::Hover(hover))))
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                match self.hit(at, size) {
                    Some(node) if !radar => {
                        interaction.node = Some((node, false));
                        None
                    }
                    Some(node) => publish(GraphMessage::Open(node)),
                    None if !radar => {
                        interaction.pan = Some(at);
                        None
                    }
                    None => None,
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if interaction.pan.take().is_some() {
                    return publish(GraphMessage::PanEnd);
                }
                match interaction.node.take() {
                    Some((node, false)) => publish(GraphMessage::Open(node)),
                    Some(_) => publish(GraphMessage::DragEnd),
                    None => None,
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let at = cursor.position_in(bounds)?;
                self.hit(at, size)
                    .and_then(|node| publish(GraphMessage::Expand(node)))
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) if !radar => {
                let at = cursor.position_in(bounds)?;
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                publish(GraphMessage::Zoom {
                    factor: 1.15_f32.powf(lines),
                    at,
                    size,
                })
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _interaction: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let geometry =
            self.state
                .cache
                .draw(renderer, bounds.size(), |frame| match self.state.mode {
                    Mode::Radar => self.draw_radar(frame, bounds.size()),
                    _ => self.draw_graph(frame, bounds.size()),
                });
        vec![geometry]
    }

    fn mouse_interaction(
        &self,
        interaction: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if interaction.node.is_some() || interaction.pan.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match cursor
            .position_in(bounds)
            .and_then(|at| self.hit(at, bounds.size()))
        {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::default(),
        }
    }
}

/// Lišta grafu: přepínače a filtr.
pub(super) fn controls_id() -> iced::widget::Id {
    iced::widget::Id::new("graph-controls")
}

impl Samar {
    /// Otevře tab s grafem a načte data z indexu.
    pub(super) fn open_graph_view(&mut self) {
        if !self.module_on(super::modules::GRAPH) {
            self.inform("Modul Graf je vypnutý.");
            return;
        }
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        // Lokální graf patří poznámce, která byla otevřená před přepnutím.
        if let Some(note) = workspace.note().map(|n| n.relative().to_owned()) {
            self.graph.center = Some(note);
        }
        self.notice = workspace.open_graph_view(&mut self.editor).err();
        self.settle_autosave();
        self.load_graph_options();
        self.refresh_graph();
    }

    /// Načte volby z nastavení.
    pub(super) fn load_graph_options(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let layers = workspace.layers();
        let value = |setting: &samar_core::settings::Setting| layers.value(setting).0;
        let settings = super::modules::graph_settings();
        let text = |i: usize| value(&settings[i]).as_text();
        let int = |i: usize| match value(&settings[i]) {
            samar_core::settings::Value::Int(n) => n,
            _ => 0,
        };
        let flag = |i: usize| value(&settings[i]) == samar_core::settings::Value::Bool(true);
        let group_by = match text(0).as_str() {
            "folder" => GroupBy::Folder,
            "none" => GroupBy::None,
            _ => GroupBy::Tag,
        };
        let options = GraphOptions {
            group_by,
            orphans: flag(1),
            labels: flag(2),
            depth: int(3).clamp(1, 6) as usize,
            node_size: int(4).clamp(2, 12) as f32,
            topic_key: text(5),
            priority_key: text(6),
        };
        self.graph.apply_options(&options);
    }

    /// Zeptá se indexu na poznámky a odkazy.
    pub(super) fn refresh_graph(&mut self) {
        if !self.module_on(super::modules::GRAPH) {
            return;
        }
        self.graph.mark_stale();
        let pages = self.ask_index(Lookup::Pages, Pending::GraphPages);
        let links = self.ask_index(Lookup::LinkPairs, Pending::GraphLinks);
        self.graph.request = (pages.unwrap_or(0), links.unwrap_or(0));
    }

    /// Po změně indexu obnoví data grafu, je-li jeho tab otevřený.
    pub(super) fn refresh_graph_if_open(&mut self) {
        let open = self
            .workspace
            .as_ref()
            .is_some_and(|w| w.tabs().index_of(GRAPH_VIEW).is_some());
        if open {
            self.refresh_graph();
        }
    }

    pub(super) fn graph_answered(&mut self, id: u64, answer: Answer) {
        match answer {
            Answer::Pages(pages) if id == self.graph.request.0 => self.graph.set_pages(pages),
            Answer::LinkPairs(links) if id == self.graph.request.1 => self.graph.set_links(links),
            _ => {}
        }
    }

    pub(super) fn graph_message(&mut self, message: GraphMessage) {
        match self.graph.update(message) {
            GraphEffect::None => {}
            GraphEffect::Open(path) => self.open_note(&path),
            GraphEffect::Reload => self.refresh_graph(),
        }
    }

    /// Je tab s grafem právě vidět a hýbe se rozložení?
    pub(super) fn graph_animating(&self) -> bool {
        self.graph.is_animating()
            && self
                .workspace
                .as_ref()
                .is_some_and(|w| w.tabs().active_path() == Some(GRAPH_VIEW))
    }

    /// Plátno grafu `state` v barvách tématu; zprávy plátna jdou přes `route` (pohled Graf,
    /// widget plochy Domů).
    pub(crate) fn graph_canvas<'a>(
        &self,
        state: &'a GraphState,
        route: fn(GraphMessage) -> Message,
    ) -> Element<'a, Message> {
        let colors = &self.theme.colors;
        let palette = Palette {
            node: style::color(colors.fg),
            line: style::color(colors.border),
            text: style::color(colors.fg),
            accent: style::color(colors.accent),
            muted: style::color(colors.muted),
        };
        Shifted::new(
            state.pan_offset(),
            canvas::Canvas::new(GraphCanvas {
                state,
                palette,
                route,
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .into()
    }

    /// Odkaz v liště grafu v kruhu fokusu.
    fn graph_link<'a>(&self, label: &str, active: bool, message: Message) -> Element<'a, Message> {
        self.bare_stop(
            stop_id("graph", label),
            self.small_link(label, active, message.clone()),
        )
        .on_activate(Some(message))
        .untracked()
        .into()
    }

    /// Tab v grafu chodí mezi poli filtru a tlačítky nad ním.
    pub(super) fn graph_key(
        &self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Option<iced::Task<Message>> {
        use iced::keyboard::{Key, key::Named};
        let shown = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.tabs().active_path() == Some(GRAPH_VIEW));
        let tab = matches!(key, Key::Named(Named::Tab)) && super::focus_ring::plain(modifiers);
        (shown && tab && !self.overlay_open() && self.settings.is_none()).then(|| {
            iced::advanced::widget::operate(super::focus_ring::DialogFocus::step_in(
                controls_id(),
                modifiers.shift(),
            ))
        })
    }

    /// Legenda barev uzlů: řádek pod ovládáním, graf tím jen trochu zmenší.
    fn graph_legend(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let groups = self.graph.legend_groups();
        if groups.is_empty() {
            return self.label("Graf nemá žádné skupiny.", colors.muted);
        }
        let mut legend = row![].spacing(12).align_y(iced::Alignment::Center);
        for (name, group) in groups {
            let color = group_color(group, style::color(colors.fg));
            let dot =
                container(Space::new().width(10).height(10)).style(move |_| container::Style {
                    background: Some(color.into()),
                    border: iced::Border {
                        radius: 5.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                });
            legend = legend.push(
                row![dot, self.label(name, colors.fg)]
                    .spacing(5)
                    .align_y(iced::Alignment::Center),
            );
        }
        legend.wrap().vertical_spacing(4.0).into()
    }

    pub(crate) fn graph_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        if !self.module_on(super::modules::GRAPH) {
            return container(self.label("Modul Graf je vypnutý.", colors.muted))
                .padding(12)
                .into();
        }
        let state = &self.graph;
        let msg = Message::Graph;
        let mut modes = row![].spacing(12).align_y(iced::Alignment::Center);
        for (label, mode) in [
            ("Globální", Mode::Global),
            ("Lokální", Mode::Local),
            ("Radar", Mode::Radar),
        ] {
            modes = modes.push(self.graph_link(
                label,
                state.mode == mode,
                msg(GraphMessage::Mode(mode)),
            ));
        }
        let mut groups = row![self.label("Barvy:", colors.muted)]
            .spacing(10)
            .align_y(iced::Alignment::Center);
        for (label, group) in [
            ("tag", GroupBy::Tag),
            ("složka", GroupBy::Folder),
            ("žádné", GroupBy::None),
        ] {
            groups = groups.push(self.graph_link(
                label,
                state.group_by == group,
                msg(GraphMessage::Group(group)),
            ));
        }
        let input = |placeholder: &str, value: &str, on: fn(String) -> GraphMessage| {
            text_input(placeholder, value)
                .style(style::input(&self.theme))
                .font(self.ui_font.font)
                .size(self.theme.font.size)
                .padding([3, 6])
                .width(Length::Fixed(150.0))
                .on_input(move |v| Message::Graph(on(v)))
        };
        let mut header = row![
            self.label("Graf", colors.accent),
            Space::new().width(Length::Fixed(16.0)),
            modes,
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);
        header = header
            .push(Space::new().width(Length::Fixed(16.0)))
            .push(groups);
        let mut controls = row![].spacing(10).align_y(iced::Alignment::Center);
        match state.mode {
            Mode::Global => {
                controls = controls
                    .push(input("Složka", &state.filter.folder, GraphMessage::Folder))
                    .push(input("Tag", &state.filter.tag, GraphMessage::Tag))
                    .push(input("Název", &state.filter.text, GraphMessage::Text))
                    .push(
                        self.bare_stop(
                            stop_id("graph", "orphans"),
                            checkbox(state.filter.orphans)
                                .label("Bez odkazů")
                                .on_toggle(|on| Message::Graph(GraphMessage::Orphans(on)))
                                .text_size(self.theme.font.size),
                        )
                        .on_activate(Some(msg(GraphMessage::Orphans(!state.filter.orphans))))
                        .untracked(),
                    );
            }
            Mode::Local => {
                controls = controls.push(self.label("Hloubka:", colors.muted));
                for depth in 1..=4 {
                    controls = controls.push(self.graph_link(
                        &depth.to_string(),
                        state.depth == depth,
                        msg(GraphMessage::Depth(depth)),
                    ));
                }
                let center = state.center.as_deref().unwrap_or("žádná poznámka");
                controls = controls.push(self.label(
                    format!("Střed: {center}. Pravé tlačítko rozbalí sousedy uzlu."),
                    colors.muted,
                ));
            }
            Mode::Radar => {
                controls = controls.push(self.label(
                    format!(
                        "Téma z vlastnosti „{}“ (jinak první tag), priorita z „{}“.",
                        state.topic_key, state.priority_key
                    ),
                    colors.muted,
                ));
            }
        }
        controls = controls
            .push(self.graph_link(
                "Popisky",
                state.labels,
                msg(GraphMessage::Labels(!state.labels)),
            ))
            .push(self.graph_link(
                "Legenda",
                state.legend,
                msg(GraphMessage::Legend(!state.legend)),
            ))
            .push(self.graph_link("Vycentrovat", false, msg(GraphMessage::Reset)))
            .push(self.graph_link("Obnovit", false, msg(GraphMessage::Refresh)));
        let (nodes, edges) = state.counts();
        let status = if state.mode == Mode::Radar {
            format!(
                "{} na radaru",
                plural(nodes, "poznámka", "poznámky", "poznámek")
            )
        } else {
            format!(
                "{}, {}",
                plural(nodes, "poznámka", "poznámky", "poznámek"),
                plural(edges, "odkaz", "odkazy", "odkazů")
            )
        };
        let body: Element<'_, Message> = if !state.ready() {
            self.label("Načítám graf…", colors.muted)
        } else if state.counts().0 == 0 {
            let hint = match state.mode {
                Mode::Local => "V lokálním grafu není žádná poznámka (otevři poznámku a vrať se).",
                Mode::Radar => "Žádné poznámky pro radar.",
                Mode::Global => "Žádné poznámky nevyhovují filtru.",
            };
            self.label(hint, colors.muted)
        } else {
            self.graph_canvas(state, Message::Graph)
        };
        // V úzkém panelu se lišty zalomí po celých prvcích, ne uprostřed popisku.
        container(
            column![
                container(
                    column![
                        header.wrap().vertical_spacing(4.0),
                        controls.wrap().vertical_spacing(4.0),
                    ]
                    .spacing(8),
                )
                .id(controls_id()),
            ]
            .push(state.legend.then(|| self.graph_legend()))
            .push(body)
            .push(self.label(status, colors.muted))
            .spacing(8),
        )
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

/// Název poznámky jako ve stromu: jméno souboru bez `.md`.
fn note_name(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size::new(800.0, 600.0);

    #[test]
    fn camera_round_trips_and_zooms_around_the_cursor() {
        let mut camera = Camera {
            pan: Vector::new(30.0, -20.0),
            zoom: 1.5,
        };
        let world = [12.0, -7.0];
        let screen = camera.to_screen(world, SIZE);
        let back = camera.to_world(screen, SIZE);
        assert!((back[0] - world[0]).abs() < 1e-4 && (back[1] - world[1]).abs() < 1e-4);

        let at = Point::new(300.0, 200.0);
        let before = camera.to_world(at, SIZE);
        camera.zoom_at(2.0, at, SIZE);
        let after = camera.to_world(at, SIZE);
        assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
        assert!((camera.zoom - 3.0).abs() < 1e-6);
        camera.zoom_at(1000.0, at, SIZE);
        assert!(camera.zoom <= 8.0, "přiblížení je omezené");
    }

    #[test]
    fn fit_shows_all_points_inside_the_canvas() {
        let points = [[-400.0, -100.0], [500.0, 300.0], [0.0, 0.0]];
        let camera = Camera::fit(&points, SIZE);
        for p in points {
            let s = camera.to_screen(p, SIZE);
            assert!((0.0..=SIZE.width).contains(&s.x) && (0.0..=SIZE.height).contains(&s.y));
        }
        assert_eq!(Camera::fit(&[], SIZE), Camera::default());
    }

    #[test]
    fn the_nearest_node_under_the_pointer_is_hit() {
        let positions = [[0.0, 0.0], [10.0, 0.0], [200.0, 0.0]];
        let radii = [5.0; 3];
        let camera = Camera::default();
        let center = camera.to_screen([0.0, 0.0], SIZE);
        assert_eq!(node_at(&positions, &radii, camera, SIZE, center), Some(0));
        let near_second = camera.to_screen([9.0, 0.0], SIZE);
        assert_eq!(
            node_at(&positions, &radii, camera, SIZE, near_second),
            Some(1)
        );
        let empty = camera.to_screen([100.0, 100.0], SIZE);
        assert_eq!(node_at(&positions, &radii, camera, SIZE, empty), None);
    }

    fn page(path: &str, tags: &[&str], props: &[(&str, &str)]) -> PageInfo {
        PageInfo {
            path: path.into(),
            title: path.trim_end_matches(".md").into(),
            mtime_ns: 0,
            size: 1,
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            props: props
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }

    fn loaded() -> GraphState {
        let mut state = GraphState::default();
        state.set_pages(vec![
            page("A.md", &["projekt"], &[("priority", "high")]),
            page("B.md", &["projekt"], &[("topic", "web")]),
            page("C.md", &[], &[]),
            page("D.md", &["nápad"], &[]),
        ]);
        assert!(!state.ready(), "čeká se ještě na odkazy");
        state.set_links(
            [("A.md", "B.md"), ("B.md", "C.md"), ("C.md", "D.md")]
                .map(|(a, b)| (a.to_owned(), b.to_owned()))
                .to_vec(),
        );
        state
    }

    #[test]
    fn the_view_builds_after_both_answers_and_filters_rebuild_it() {
        let mut state = loaded();
        assert_eq!(state.counts(), (4, 3));
        assert!(state.is_animating() || state.layout.settled());
        state.update(GraphMessage::Tag("projekt".into()));
        assert_eq!(state.counts(), (2, 1));
        state.update(GraphMessage::Tag(String::new()));
        state.update(GraphMessage::Text("zzz".into()));
        assert_eq!(state.counts(), (0, 0));
    }

    #[test]
    fn local_mode_expands_and_collapses_neighbours() {
        let mut state = loaded();
        state.center = Some("A.md".into());
        state.update(GraphMessage::Depth(1));
        state.update(GraphMessage::Mode(Mode::Local));
        assert_eq!(state.counts().0, 2, "A a B");
        let b = state
            .graph
            .nodes
            .iter()
            .position(|n| n.path == "B.md")
            .expect("B");
        state.update(GraphMessage::Expand(b));
        assert_eq!(state.counts().0, 3, "přibyl C");
        let b = state
            .graph
            .nodes
            .iter()
            .position(|n| n.path == "B.md")
            .expect("B");
        state.update(GraphMessage::Expand(b));
        assert_eq!(state.counts().0, 2, "sbaleno zpět");
        // Poloha známého uzlu se při rozbalení zachová.
        let before = state.layout.positions()[b];
        state.update(GraphMessage::Expand(b));
        let b = state
            .graph
            .nodes
            .iter()
            .position(|n| n.path == "B.md")
            .expect("B");
        let after = state.layout.positions()[b];
        assert!((before[0] - after[0]).abs() < 1.0 || state.is_animating());
    }

    #[test]
    fn the_camera_follows_the_layout_until_the_user_moves_it() {
        let mut state = loaded();
        let size = Size::new(1000.0, 700.0);
        state.update(GraphMessage::CanvasSize(size));
        state.layout.wake();
        state.tick();
        assert_eq!(state.camera, state.fitted());
        state.update(GraphMessage::Pan(Vector::new(5.0, 0.0)));
        let moved = state.camera;
        state.layout.wake();
        state.tick();
        assert_eq!(state.camera, moved);
        state.update(GraphMessage::Reset);
        state.tick();
        assert_eq!(state.camera, state.fitted());
    }

    #[test]
    fn labels_at_the_edge_stay_inside_the_canvas() {
        // Vpravo je místo, u kraje se popisek překlopí vlevo, mimo plátno zůstane, kde byl.
        assert_eq!(label_left(100.0, 5.0, 80.0, 400.0), 109.0);
        assert_eq!(label_left(380.0, 5.0, 80.0, 400.0), 291.0);
        assert_eq!(label_left(500.0, 5.0, 80.0, 400.0), 509.0);
        assert_eq!(label_left(60.0, 5.0, 90.0, 100.0), 10.0);

        // Vycentrovaný graf má celé i popisky.
        let mut state = GraphState::default();
        state.set_pages(vec![
            page("A.md", &[], &[]),
            page("Hodně dlouhý název poznámky na kraji grafu.md", &[], &[]),
        ]);
        state.set_links(vec![(
            "A.md".into(),
            "Hodně dlouhý název poznámky na kraji grafu.md".into(),
        )]);
        let size = Size::new(700.0, 500.0);
        state.update(GraphMessage::CanvasSize(size));
        let camera = state.camera;
        assert!(camera.zoom >= LABEL_ZOOM);
        for (index, point) in state.layout.positions().iter().enumerate() {
            let at = camera.to_screen(*point, size);
            let r = state.radii[index] * camera.zoom.sqrt();
            let right = at.x + r + LABEL_GAP + state.label_widths[index];
            assert!(at.x - r >= 0.0 && right <= size.width, "{at:?} {right}");
            assert!((0.0..=size.height).contains(&at.y));
        }
    }

    #[test]
    fn the_legend_names_every_colour_in_the_graph() {
        let mut state = loaded();
        let names = |state: &GraphState| -> Vec<(String, Option<usize>)> { state.legend_groups() };
        assert_eq!(
            names(&state),
            [
                ("nápad".to_owned(), Some(0)),
                ("projekt".to_owned(), Some(1)),
                ("bez tagu".to_owned(), None),
            ]
        );
        state.update(GraphMessage::Group(GroupBy::None));
        assert_eq!(names(&state), [("poznámky".to_owned(), None)]);
        assert!(!state.legend);
        state.update(GraphMessage::Legend(true));
        assert!(state.legend);
    }

    #[test]
    fn panning_shifts_the_drawn_geometry_until_the_margin_or_the_release() {
        let mut state = loaded();
        let start = state.camera.pan;
        state.update(GraphMessage::Pan(Vector::new(40.0, -10.0)));
        state.update(GraphMessage::Pan(Vector::new(60.0, 0.0)));
        // Geometrie zůstává nakreslená pro původní posun, jen se přeloží.
        assert_eq!(state.drawn_pan, start);
        let offset = state.pan_offset();
        assert!((offset.x - 100.0).abs() < 0.01 && (offset.y + 10.0).abs() < 0.01);
        state.update(GraphMessage::PanEnd);
        assert_eq!(state.pan_offset(), Vector::ZERO);
        assert_eq!(state.drawn_pan, state.camera.pan);
        // Za okrajem se kreslí znovu hned.
        state.update(GraphMessage::Pan(Vector::new(PAN_MARGIN + 1.0, 0.0)));
        assert_eq!(state.pan_offset(), Vector::ZERO);
        // Radar se kamerou neposouvá.
        state.update(GraphMessage::Pan(Vector::new(50.0, 0.0)));
        state.update(GraphMessage::Mode(Mode::Radar));
        assert_eq!(state.pan_offset(), Vector::ZERO);
    }

    #[test]
    fn clicking_a_node_asks_to_open_its_note_and_dragging_pins_it() {
        let mut state = loaded();
        let effect = state.update(GraphMessage::Open(0));
        assert_eq!(effect, GraphEffect::Open("A.md".into()));
        assert_eq!(state.update(GraphMessage::Open(99)), GraphEffect::None);
        assert_eq!(state.update(GraphMessage::Refresh), GraphEffect::Reload);
        state.update(GraphMessage::DragNode {
            node: 1,
            at: Point::new(100.0, 100.0),
            size: SIZE,
        });
        assert!(!state.layout.settled());
        state.update(GraphMessage::DragEnd);
    }

    #[test]
    fn radar_uses_topic_and_priority_properties() {
        let mut state = loaded();
        state.update(GraphMessage::Mode(Mode::Radar));
        assert_eq!(state.counts().0, 4);
        // A: téma z prvního tagu (projekt), vysoká priorita; B: téma web.
        assert!(state.radar_topics.contains(&"web".to_owned()));
        assert!(state.radar_topics.contains(&"projekt".to_owned()));
        let a = state
            .radar_items
            .iter()
            .position(|i| i.path == "A.md")
            .expect("A");
        let point = state
            .radar_points
            .iter()
            .find(|p| p.item == a)
            .expect("bod");
        assert_eq!(point.ring, 0);
    }

    #[test]
    fn clicking_a_radar_point_opens_its_own_note() {
        let mut state = loaded();
        state.update(GraphMessage::Mode(Mode::Radar));
        // Bod radaru nese index do `radar_items`, ne do uzlů grafu (#137).
        for (item, entry) in state.radar_items.clone().iter().enumerate() {
            assert_eq!(
                state.update(GraphMessage::Open(item)),
                GraphEffect::Open(entry.path.clone())
            );
        }
    }
}
