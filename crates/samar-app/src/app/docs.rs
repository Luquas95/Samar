//! Dokumenty ve vaultu, které nejsou poznámky: plátno (`.canvas`), kresby Excalidraw, diagramy
//! draw.io, PDF a EPUB (fáze 8, ADR 0037).
//!
//! Kresby se po každé úpravě ukládají hned (soubory jsou malé a zápis je atomický), takže tu není
//! stav „neuloženo“. Změna z jiného programu se načte, jakmile se soubor liší od posledního
//! zápisu. Zpět a vpřed drží snímky zdrojového textu. Čtečka PDF vykresluje stranu na vlákně
//! pozadí; anotace čtečky se ukládají do Markdownu vedle dokumentu.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use iced::widget::{canvas, image};
use iced::{Point, Size, Task, Vector};
use samar_canvas::{CanvasDoc, DrawIoDoc, Drawing, ExcalidrawDoc, Scene, Tool};
use samar_core::{DocumentKind, EventKind, Vault, VaultEvent};
use samar_reader::{Annotations, Epub, Location, Pdf, RenderedPage, annotations_path};

use super::graph::Camera;
use super::{Message, Samar, modules};

/// Šířka PDF strany v pixelech při přiblížení 1,0.
pub(crate) const PDF_BASE_WIDTH: f32 = 900.0;
/// Nejvíc kroků zpět.
const UNDO_LIMIT: usize = 100;
/// Nejvíc bodů jednoho tahu tužkou po zjednodušení.
const MAX_STROKE_POINTS: usize = 400;

/// Volby z nastavení modulů.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DocOptions {
    /// Velikost mřížky přichytávání (0 = vypnuto).
    pub canvas_snap: u32,
    pub excalidraw_snap: u32,
    pub drawio_snap: u32,
    /// Velikost písma EPUBu.
    pub font_size: f32,
    /// Obrátit barvy stránek PDF (noční čtení).
    pub pdf_invert: bool,
}

impl Default for DocOptions {
    fn default() -> Self {
        Self {
            canvas_snap: 20,
            excalidraw_snap: 0,
            drawio_snap: 10,
            font_size: 16.0,
            pdf_invert: false,
        }
    }
}

impl DocOptions {
    fn snap(&self, kind: DocumentKind) -> f32 {
        (match kind {
            DocumentKind::Canvas => self.canvas_snap,
            DocumentKind::Excalidraw => self.excalidraw_snap,
            _ => self.drawio_snap,
        }) as f32
    }
}

/// Kresba: model, scéna a stav pohledu.
pub(crate) struct DrawingState {
    pub doc: Box<dyn Drawing>,
    pub kind: DocumentKind,
    pub scene: Scene,
    /// Text, který je naposledy na disku (zapsaný nebo načtený).
    last: String,
    pub tool: Tool,
    pub selected: Option<String>,
    pub camera: Camera,
    /// Dokud uživatel neposune ani nepřiblíží, kamera se přizpůsobuje obsahu.
    pub fit: bool,
    undo: Vec<String>,
    redo: Vec<String>,
    pub cache: canvas::Cache,
    previews: RefCell<HashMap<String, Option<String>>>,
}

impl std::fmt::Debug for DrawingState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrawingState")
            .field("kind", &self.kind)
            .field("shapes", &self.scene.shapes.len())
            .finish_non_exhaustive()
    }
}

impl DrawingState {
    fn new(doc: Box<dyn Drawing>, kind: DocumentKind, last: String) -> Self {
        Self {
            doc,
            kind,
            scene: Scene::default(),
            last,
            tool: Tool::Select,
            selected: None,
            camera: Camera::default(),
            fit: true,
            undo: Vec::new(),
            redo: Vec::new(),
            cache: canvas::Cache::default(),
            previews: RefCell::new(HashMap::new()),
        }
    }

    /// Znovu sestaví scénu z modelu.
    fn rebuild(&mut self, vault: Option<&Vault>) {
        let previews = &self.previews;
        let preview = |path: &str| -> Option<String> {
            previews
                .borrow_mut()
                .entry(path.to_owned())
                .or_insert_with(|| vault.and_then(|v| note_excerpt(v, path)))
                .clone()
        };
        self.scene = self.doc.scene(&preview);
        if self
            .selected
            .as_deref()
            .is_some_and(|id| self.scene.find(id).is_none())
        {
            self.selected = None;
        }
        self.cache.clear();
    }

    /// Kamera pro plátno dané velikosti.
    pub fn camera_for(&self, size: Size) -> Camera {
        if self.fit {
            self.fitted(size)
        } else {
            self.camera
        }
    }

    fn fitted(&self, size: Size) -> Camera {
        match self.scene.bounds() {
            Some(b) => Camera::fit(&[[b[0], b[1]], [b[2], b[3]]], size),
            None => Camera::default(),
        }
    }

    /// Přepne kameru na ruční, aby se dala měnit.
    fn manual(&mut self, size: Size) {
        if self.fit {
            self.camera = self.fitted(size);
            self.fit = false;
        }
    }

    /// Uloží stav před změnou, aby šel vrátit.
    fn begin(&mut self) {
        let snapshot = self.doc.serialize();
        if self.undo.last() != Some(&snapshot) {
            self.undo.push(snapshot);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }
}

/// Poznámky čtečky: anotace a rozepsaný text.
#[derive(Debug, Default)]
pub(crate) struct Notes {
    pub annotations: Annotations,
    pub quote: String,
    pub comment: String,
}

/// Vykreslená strana PDF.
#[derive(Debug, Clone)]
pub(crate) struct PdfImage {
    pub page: usize,
    pub zoom: f32,
    pub handle: image::Handle,
    pub size: Size,
}

#[derive(Debug)]
pub(crate) struct PdfState {
    pub pdf: Pdf,
    pub page: usize,
    pub zoom: f32,
    /// Stránka na šířku panelu (výchozí, UX-37); `−` a `+` přepnou na pevný zoom.
    pub fit: bool,
    pub image: Option<PdfImage>,
    pub loading: bool,
    pub notes: Notes,
}

#[derive(Debug)]
pub(crate) struct EpubState {
    pub epub: Epub,
    pub chapter: usize,
    pub notes: Notes,
}

/// Co je v otevřeném dokumentu.
#[derive(Debug)]
pub(crate) enum Content {
    Drawing(Box<DrawingState>),
    Pdf(Box<PdfState>),
    Epub(Box<EpubState>),
    Failed(String),
}

/// Co se právě píše do textového pole nad kresbou.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EditTarget {
    Existing(String),
    New([f32; 2]),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Editing {
    pub path: String,
    pub target: EditTarget,
    pub text: String,
}

/// Všechny otevřené dokumenty.
#[derive(Debug, Default)]
pub(crate) struct DocsState {
    pub docs: HashMap<String, Content>,
    pub editing: Option<Editing>,
    pub options: DocOptions,
}

/// Zprávy dokumentů; `path` se bere z aktivního tabu.
#[derive(Debug, Clone)]
pub(crate) enum DocMessage {
    Tool(Tool),
    Select(Option<String>),
    /// Posun vybraného prvku o `delta` (jednotky plátna).
    Move {
        id: String,
        delta: [f32; 2],
    },
    Resize {
        id: String,
        size: [f32; 2],
    },
    /// Konec tažení: přichytí k mřížce a uloží.
    Commit,
    Add {
        tool: Tool,
        points: Vec<[f32; 2]>,
    },
    Delete,
    Undo,
    Redo,
    Pan {
        delta: Vector,
        size: Size,
    },
    Zoom {
        factor: f32,
        at: Point,
        size: Size,
    },
    Fit,
    /// Dvojklik: upravit text prvku, nebo otevřít soubor karty.
    EditText(String),
    /// Klik nástrojem Text na prázdné místo.
    NewText([f32; 2]),
    EditInput(String),
    EditSubmit,
    EditCancel,
    /// Vybraný soubor se přidá jako karta na plátno.
    AddFile(String),
    // Čtečka.
    GoPage(usize),
    PdfZoom(f32),
    /// Stránka na šířku panelu.
    PdfFit,
    PdfRendered {
        path: String,
        page: usize,
        zoom: f32,
        result: Result<RenderedPage, String>,
    },
    GoChapter(usize),
    QuoteInput(String),
    CommentInput(String),
    /// Odstavec EPUBu se vezme jako citace nové anotace.
    QuoteBlock(String),
    AnnotationAdd,
    AnnotationRemove(usize),
    /// Přejde na místo anotace.
    AnnotationGo(usize),
    OpenAnnotations,
}

/// Úryvek poznámky pro kartu souboru na plátně: bez frontmatteru, nejvýš pár řádků.
fn note_excerpt(vault: &Vault, path: &str) -> Option<String> {
    if !path.to_lowercase().ends_with(".md") {
        return None;
    }
    let absolute = vault.resolve_note(path).ok()?;
    let text = samar_core::normalized(&std::fs::read_to_string(absolute).ok()?);
    let body = match text.strip_prefix("---\n") {
        Some(rest) => rest.split_once("\n---\n").map_or(rest, |(_, body)| body),
        None => &text,
    };
    let excerpt: String = body
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(8)
        .collect::<Vec<_>>()
        .join("\n");
    Some(excerpt.chars().take(500).collect())
}

fn parse_drawing(kind: DocumentKind, path: &str, bytes: &[u8]) -> Result<Box<dyn Drawing>, String> {
    let text = String::from_utf8(bytes.to_vec()).map_err(|_| "Soubor není v UTF-8.".to_owned())?;
    let lower = path.to_lowercase();
    Ok(match kind {
        DocumentKind::Canvas => Box::new(CanvasDoc::parse(&text).map_err(|e| e.to_string())?),
        DocumentKind::Excalidraw => Box::new(
            ExcalidrawDoc::parse(&text, lower.ends_with(".md")).map_err(|e| e.to_string())?,
        ),
        DocumentKind::DrawIo => {
            Box::new(DrawIoDoc::parse(&text, lower.ends_with(".svg")).map_err(|e| e.to_string())?)
        }
        DocumentKind::Pdf | DocumentKind::Epub => return Err("Není to kresba.".to_owned()),
    })
}

/// Načte dokument; chyba se vrátí jako obsah, který ji ukáže místo kresby.
fn load_content(vault: &Vault, path: &str) -> Content {
    let Some(kind) = DocumentKind::of(path) else {
        return Content::Failed("Neznámý druh souboru.".to_owned());
    };
    let bytes = match vault.read_document(path) {
        Ok(bytes) => bytes,
        Err(error) => return Content::Failed(error.to_string()),
    };
    let notes = || load_notes(vault, path);
    match kind {
        DocumentKind::Pdf => match Pdf::open(bytes) {
            Ok(pdf) => Content::Pdf(Box::new(PdfState {
                pdf,
                page: 0,
                zoom: 1.0,
                fit: true,
                image: None,
                loading: false,
                notes: notes(),
            })),
            Err(error) => Content::Failed(error.to_string()),
        },
        DocumentKind::Epub => match Epub::open(&bytes) {
            Ok(epub) => Content::Epub(Box::new(EpubState {
                epub,
                chapter: 0,
                notes: notes(),
            })),
            Err(error) => Content::Failed(error.to_string()),
        },
        _ => match parse_drawing(kind, path, &bytes) {
            Ok(doc) => {
                let last = String::from_utf8_lossy(&bytes).into_owned();
                let mut state = DrawingState::new(doc, kind, last);
                state.rebuild(Some(vault));
                Content::Drawing(Box::new(state))
            }
            Err(message) => Content::Failed(message),
        },
    }
}

fn load_notes(vault: &Vault, document: &str) -> Notes {
    let text = vault
        .resolve_note(&annotations_path(document))
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    Notes {
        annotations: Annotations::parse(&text),
        ..Notes::default()
    }
}

/// Zjednoduší tah tužkou: zahodí body těsně u sebe a omezí jejich počet.
fn simplify(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(points.len().min(MAX_STROKE_POINTS));
    for p in points {
        if out
            .last()
            .is_none_or(|l| (l[0] - p[0]).abs() + (l[1] - p[1]).abs() >= 2.0)
        {
            out.push(*p);
        }
    }
    // Konec tahu se zachová vždy, i když leží těsně u předchozího bodu.
    if let (Some(last), Some(kept)) = (points.last(), out.last())
        && last != kept
    {
        out.push(*last);
    }
    if out.len() > MAX_STROKE_POINTS {
        let step = out.len().div_ceil(MAX_STROKE_POINTS);
        let last = out[out.len() - 1];
        out = out.into_iter().step_by(step).collect();
        out.push(last);
    }
    out
}

fn round_to(value: f32, grid: f32) -> f32 {
    (value / grid).round() * grid
}

impl Samar {
    /// Cesta aktivního tabu, je-li to dokument.
    pub(crate) fn active_document(&self) -> Option<&str> {
        let workspace = self.workspace.as_ref()?;
        if workspace.note().is_some() {
            return None;
        }
        workspace
            .tabs()
            .active_path()
            .filter(|path| DocumentKind::of(path).is_some())
    }

    /// Modul, který dokument obsluhuje.
    pub(crate) fn document_module(kind: DocumentKind) -> &'static str {
        match kind {
            DocumentKind::Canvas => modules::CANVAS,
            DocumentKind::Excalidraw => modules::EXCALIDRAW,
            DocumentKind::DrawIo => modules::DRAWIO,
            DocumentKind::Pdf | DocumentKind::Epub => modules::READER,
        }
    }

    /// Načte volby z nastavení.
    pub(super) fn load_doc_options(&mut self) {
        use samar_core::settings::{Setting, Value};
        let Some(workspace) = &self.workspace else {
            return;
        };
        let layers = workspace.layers();
        let int = |setting: &Setting| match layers.value(setting).0 {
            Value::Int(n) => n,
            _ => 0,
        };
        let defaults = DocOptions::default();
        let first_int = |settings: Vec<Setting>, fallback: u32| {
            settings.first().map_or(fallback, |s| int(s).max(0) as u32)
        };
        let reader = modules::reader_settings();
        self.docs.options = DocOptions {
            canvas_snap: first_int(modules::canvas_settings(), defaults.canvas_snap),
            excalidraw_snap: first_int(modules::excalidraw_settings(), defaults.excalidraw_snap),
            drawio_snap: first_int(modules::drawio_settings(), defaults.drawio_snap),
            font_size: reader
                .first()
                .map_or(defaults.font_size, |s| int(s).clamp(10, 40) as f32),
            pdf_invert: reader
                .get(1)
                .is_some_and(|s| layers.value(s).0 == Value::Bool(true)),
        };
        for content in self.docs.docs.values_mut() {
            if let Content::Drawing(state) = content {
                state.cache.clear();
            }
        }
    }

    /// Po každé změně: načte dokument aktivního tabu a zahodí ty, které už nejsou otevřené.
    pub(super) fn sync_docs(&mut self) -> Task<Message> {
        // Nejčastější případ: žádný dokument není otevřený ani se neotevírá.
        if self.docs.docs.is_empty() && self.active_document().is_none() {
            return Task::none();
        }
        let Some(workspace) = &self.workspace else {
            self.docs.docs.clear();
            return Task::none();
        };
        let mut open: HashSet<String> = workspace.tabs().paths().map(str::to_owned).collect();
        if let Some(group) = workspace.parked() {
            open.extend(group.tabs().paths().map(str::to_owned));
        }
        self.docs.docs.retain(|path, _| open.contains(path));
        if self
            .docs
            .editing
            .as_ref()
            .is_some_and(|e| !self.docs.docs.contains_key(&e.path))
        {
            self.docs.editing = None;
        }
        let Some(path) = self.active_document().map(str::to_owned) else {
            return Task::none();
        };
        let Some(kind) = DocumentKind::of(&path) else {
            return Task::none();
        };
        if !self.module_on(Self::document_module(kind)) {
            return Task::none();
        }
        if !self.docs.docs.contains_key(&path) {
            self.load_doc_options();
            if let Some(workspace) = &self.workspace {
                let content = load_content(workspace.vault(), &path);
                self.docs.docs.insert(path.clone(), content);
            }
        }
        self.render_pdf(&path)
    }

    /// Spustí vykreslení strany PDF na vlákně pozadí, je-li potřeba.
    fn render_pdf(&mut self, path: &str) -> Task<Message> {
        let invert = self.docs.options.pdf_invert;
        let Some(Content::Pdf(state)) = self.docs.docs.get_mut(path) else {
            return Task::none();
        };
        let fresh = state
            .image
            .as_ref()
            .is_some_and(|i| i.page == state.page && (i.zoom - state.zoom).abs() < 1e-3);
        if state.loading || fresh {
            return Task::none();
        }
        state.loading = true;
        let (pdf, page, zoom) = (state.pdf.clone(), state.page, state.zoom);
        let path = path.to_owned();
        Task::perform(
            async move {
                pdf.render(page, PDF_BASE_WIDTH * zoom)
                    .map(|mut rendered| {
                        if invert {
                            for pixel in rendered.rgba.as_chunks_mut::<4>().0.iter_mut() {
                                pixel[0] = 255 - pixel[0];
                                pixel[1] = 255 - pixel[1];
                                pixel[2] = 255 - pixel[2];
                            }
                        }
                        rendered
                    })
                    .map_err(|e| e.0)
            },
            move |result| {
                Message::Doc(DocMessage::PdfRendered {
                    path: path.clone(),
                    page,
                    zoom,
                    result,
                })
            },
        )
    }

    /// Zapíše kresbu na disk, pokud se změnila.
    fn save_drawing(&mut self, path: &str) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let Some(Content::Drawing(state)) = self.docs.docs.get_mut(path) else {
            return;
        };
        let text = state.doc.serialize();
        if text == state.last {
            return;
        }
        match workspace.vault().write_document(path, text.as_bytes()) {
            Ok(()) => state.last = text,
            Err(error) => self.notice = Some(format!("Kresbu se nepodařilo uložit: {error}")),
        }
    }

    /// Po změně modelu: přestaví scénu a uloží.
    fn changed(&mut self, path: &str) {
        let vault = self.workspace.as_ref().map(|w| w.vault().clone());
        if let Some(Content::Drawing(state)) = self.docs.docs.get_mut(path) {
            state.rebuild(vault.as_ref());
        }
        self.save_drawing(path);
    }

    fn drawing_mut(&mut self, path: &str) -> Option<&mut DrawingState> {
        match self.docs.docs.get_mut(path) {
            Some(Content::Drawing(state)) => Some(state),
            _ => None,
        }
    }

    pub(super) fn doc_message(&mut self, message: DocMessage) -> Task<Message> {
        let Some(path) = self.active_document().map(str::to_owned) else {
            return Task::none();
        };
        match message {
            DocMessage::Tool(tool) => {
                if let Some(state) = self.drawing_mut(&path) {
                    state.tool = tool;
                    state.cache.clear();
                }
                self.docs.editing = None;
            }
            DocMessage::Select(id) => {
                if let Some(state) = self.drawing_mut(&path) {
                    // Výběr je začátek možného tažení, proto se uloží stav pro krok zpět.
                    if id.is_some() {
                        state.begin();
                    }
                    state.selected = id;
                    state.cache.clear();
                }
            }
            DocMessage::Move { id, delta } => {
                let vault = self.workspace.as_ref().map(|w| w.vault().clone());
                if let Some(state) = self.drawing_mut(&path)
                    && state.doc.move_by(&id, delta)
                {
                    state.rebuild(vault.as_ref());
                }
            }
            DocMessage::Resize { id, size } => {
                let vault = self.workspace.as_ref().map(|w| w.vault().clone());
                if let Some(state) = self.drawing_mut(&path)
                    && state.doc.resize(&id, size)
                {
                    state.rebuild(vault.as_ref());
                }
            }
            DocMessage::Commit => {
                let options = self.docs.options;
                if let Some(state) = self.drawing_mut(&path) {
                    let snap = options.snap(state.kind);
                    if snap > 0.0
                        && let Some(id) = state.selected.clone()
                        && let Some(b) = state.scene.find(&id).map(|s| s.bounds())
                    {
                        let delta = [round_to(b[0], snap) - b[0], round_to(b[1], snap) - b[1]];
                        if delta != [0.0, 0.0] {
                            state.doc.move_by(&id, delta);
                        }
                    }
                }
                self.changed(&path);
            }
            DocMessage::Add { tool, points } => {
                let points = if tool == Tool::Draw {
                    simplify(&points)
                } else {
                    points
                };
                if let Some(state) = self.drawing_mut(&path) {
                    state.begin();
                    match state.doc.add(tool, &points, "") {
                        Some(id) => {
                            state.selected = Some(id);
                            state.tool = Tool::Select;
                        }
                        None => {
                            state.undo.pop();
                        }
                    }
                }
                self.changed(&path);
            }
            DocMessage::Delete => {
                if let Some(state) = self.drawing_mut(&path)
                    && let Some(id) = state.selected.take()
                {
                    state.begin();
                    state.doc.delete(&id);
                }
                self.changed(&path);
            }
            DocMessage::Undo => self.undo_redo(&path, true),
            DocMessage::Redo => self.undo_redo(&path, false),
            DocMessage::Pan { delta, size } => {
                if let Some(state) = self.drawing_mut(&path) {
                    state.manual(size);
                    state.camera.pan += delta;
                    state.cache.clear();
                }
            }
            DocMessage::Zoom { factor, at, size } => {
                if let Some(state) = self.drawing_mut(&path) {
                    state.manual(size);
                    state.camera.zoom_at(factor, at, size);
                    state.cache.clear();
                }
            }
            DocMessage::Fit => {
                if let Some(state) = self.drawing_mut(&path) {
                    state.fit = true;
                    state.cache.clear();
                }
            }
            DocMessage::EditText(id) => self.edit_text(&path, &id),
            DocMessage::NewText(at) => {
                self.docs.editing = Some(Editing {
                    path,
                    target: EditTarget::New(at),
                    text: String::new(),
                });
                return iced::widget::operation::focus(super::docs_view::edit_id());
            }
            DocMessage::EditInput(text) => {
                if let Some(editing) = &mut self.docs.editing {
                    editing.text = text;
                }
            }
            DocMessage::EditSubmit => self.finish_edit(&path),
            DocMessage::EditCancel => self.docs.editing = None,
            DocMessage::AddFile(file) => {
                let vault = self.workspace.as_ref().map(|w| w.vault().clone());
                if let Some(state) = self.drawing_mut(&path) {
                    // Nová karta se položí pod stávající obsah.
                    let at = state
                        .scene
                        .bounds()
                        .map_or([0.0, 0.0], |b| [b[0], b[3] + 40.0]);
                    state.begin();
                    match state.doc.add_file_card(&file, at) {
                        Some(id) => {
                            state.selected = Some(id);
                            state.rebuild(vault.as_ref());
                        }
                        None => {
                            state.undo.pop();
                        }
                    }
                }
                self.save_drawing(&path);
            }
            DocMessage::GoPage(page) => {
                if let Some(Content::Pdf(state)) = self.docs.docs.get_mut(&path) {
                    state.page = page.min(state.pdf.page_count().saturating_sub(1));
                }
                return self.render_pdf(&path);
            }
            DocMessage::PdfZoom(zoom) => {
                if let Some(Content::Pdf(state)) = self.docs.docs.get_mut(&path) {
                    state.zoom = zoom.clamp(0.4, 3.0);
                    state.fit = false;
                }
                return self.render_pdf(&path);
            }
            DocMessage::PdfFit => {
                if let Some(Content::Pdf(state)) = self.docs.docs.get_mut(&path) {
                    state.fit = true;
                    state.zoom = 1.0;
                }
                return self.render_pdf(&path);
            }
            DocMessage::PdfRendered {
                path: rendered_path,
                page,
                zoom,
                result,
            } => {
                if let Some(Content::Pdf(state)) = self.docs.docs.get_mut(&rendered_path) {
                    state.loading = false;
                    match result {
                        Ok(rendered) => {
                            state.image = Some(PdfImage {
                                page,
                                zoom,
                                size: Size::new(rendered.width as f32, rendered.height as f32),
                                handle: image::Handle::from_rgba(
                                    rendered.width,
                                    rendered.height,
                                    rendered.rgba,
                                ),
                            });
                        }
                        Err(error) => self.notice = Some(error),
                    }
                }
                // Mezitím se mohla změnit strana nebo přiblížení.
                return self.render_pdf(&rendered_path);
            }
            DocMessage::GoChapter(chapter) => {
                if let Some(Content::Epub(state)) = self.docs.docs.get_mut(&path) {
                    state.chapter = chapter.min(state.epub.chapters.len().saturating_sub(1));
                }
            }
            DocMessage::QuoteInput(text) => {
                if let Some(notes) = self.notes_mut(&path) {
                    notes.quote = text;
                }
            }
            DocMessage::CommentInput(text) => {
                if let Some(notes) = self.notes_mut(&path) {
                    notes.comment = text;
                }
            }
            DocMessage::QuoteBlock(text) => {
                if let Some(notes) = self.notes_mut(&path) {
                    notes.quote = text;
                }
            }
            DocMessage::AnnotationAdd => self.annotation_add(&path),
            DocMessage::AnnotationRemove(index) => {
                if let Some(notes) = self.notes_mut(&path) {
                    notes.annotations.remove(index);
                }
                self.save_annotations(&path);
            }
            DocMessage::AnnotationGo(index) => {
                let target = match self.docs.docs.get(&path) {
                    Some(Content::Pdf(s)) => s.notes.annotations.entries().get(index),
                    Some(Content::Epub(s)) => s.notes.annotations.entries().get(index),
                    _ => None,
                }
                .map(|a| a.location);
                match target {
                    Some(Location::Page(page)) => {
                        return self.update(Message::Doc(DocMessage::GoPage(
                            (page as usize).saturating_sub(1),
                        )));
                    }
                    Some(Location::Chapter(chapter)) => {
                        return self.update(Message::Doc(DocMessage::GoChapter(
                            (chapter as usize).saturating_sub(1),
                        )));
                    }
                    None => {}
                }
            }
            DocMessage::OpenAnnotations => {
                let note = annotations_path(&path);
                if self
                    .notes_mut(&path)
                    .is_some_and(|n| n.annotations.is_empty())
                {
                    self.inform("Dokument zatím nemá žádné anotace.");
                } else {
                    self.open_note(&note);
                }
            }
        }
        Task::none()
    }

    fn notes_mut(&mut self, path: &str) -> Option<&mut Notes> {
        match self.docs.docs.get_mut(path) {
            Some(Content::Pdf(state)) => Some(&mut state.notes),
            Some(Content::Epub(state)) => Some(&mut state.notes),
            _ => None,
        }
    }

    fn undo_redo(&mut self, path: &str, undo: bool) {
        let vault = self.workspace.as_ref().map(|w| w.vault().clone());
        let Some(state) = self.drawing_mut(path) else {
            return;
        };
        let current = state.doc.serialize();
        // Snímky shodné se současným stavem (z kliknutí bez změny) se přeskočí.
        let snapshot = loop {
            let Some(snapshot) = (if undo {
                state.undo.pop()
            } else {
                state.redo.pop()
            }) else {
                return;
            };
            if snapshot != current {
                break snapshot;
            }
        };
        match parse_drawing(state.kind, path, snapshot.as_bytes()) {
            Ok(doc) => {
                if undo {
                    state.redo.push(current);
                } else {
                    state.undo.push(current);
                }
                state.doc = doc;
                state.rebuild(vault.as_ref());
            }
            Err(error) => self.notice = Some(error),
        }
        self.save_drawing(path);
    }

    /// Dvojklik: upraví text prvku, nebo otevře soubor, který karta odkazuje.
    fn edit_text(&mut self, path: &str, id: &str) {
        let (text, target) = match self.drawing_mut(path) {
            Some(state) => (state.doc.text_of(id), state.doc.open_target(id)),
            None => return,
        };
        if let Some(text) = text {
            self.docs.editing = Some(Editing {
                path: path.to_owned(),
                target: EditTarget::Existing(id.to_owned()),
                text,
            });
        } else if let Some(target) = target {
            if target.starts_with("http://") || target.starts_with("https://") {
                self.notice = Some(format!("Odkaz: {target}"));
            } else {
                self.open_note(&target);
            }
        }
    }

    fn finish_edit(&mut self, path: &str) {
        let Some(editing) = self.docs.editing.take() else {
            return;
        };
        if editing.path != path {
            return;
        }
        if let Some(state) = self.drawing_mut(path) {
            state.begin();
            match editing.target {
                EditTarget::Existing(id) => {
                    state.doc.set_text(&id, &editing.text);
                }
                EditTarget::New(at) => {
                    if let Some(id) = state.doc.add(Tool::Text, &[at], &editing.text) {
                        state.selected = Some(id);
                        state.tool = Tool::Select;
                    }
                }
            }
        }
        self.changed(path);
    }

    /// Přidá anotaci na aktuální stranu nebo do aktuální kapitoly.
    fn annotation_add(&mut self, path: &str) {
        let (location, notes) = match self.docs.docs.get_mut(path) {
            Some(Content::Pdf(state)) => (Location::Page(state.page as u32 + 1), &mut state.notes),
            Some(Content::Epub(state)) => (
                Location::Chapter(state.chapter as u32 + 1),
                &mut state.notes,
            ),
            _ => return,
        };
        if notes.quote.trim().is_empty() && notes.comment.trim().is_empty() {
            return;
        }
        let (quote, comment) = (
            std::mem::take(&mut notes.quote),
            std::mem::take(&mut notes.comment),
        );
        notes.annotations.add(location, &quote, &comment);
        self.save_annotations(path);
    }

    /// Zapíše poznámku s anotacemi vedle dokumentu.
    fn save_annotations(&mut self, path: &str) {
        let text = match self.docs.docs.get(path) {
            Some(Content::Pdf(state)) => state.notes.annotations.render(path),
            Some(Content::Epub(state)) => state.notes.annotations.render(path),
            _ => return,
        };
        let note = annotations_path(path);
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if let Err(error) = workspace.write_note(&note, &text, &mut self.editor) {
            self.notice = Some(format!("Anotace se nepodařilo uložit: {error}"));
        }
    }

    /// Nový prázdný dokument ve složce otevřené poznámky (nebo v kořeni vaultu).
    pub(super) fn new_document(&mut self, kind: DocumentKind) {
        let module = Self::document_module(kind);
        if !self.module_on(module) {
            self.inform("Modul tohoto dokumentu je vypnutý.");
            return;
        }
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let (base, extension, content): (&str, &str, String) = match kind {
            DocumentKind::Canvas => ("Plátno", "canvas", CanvasDoc::empty().serialize()),
            DocumentKind::Excalidraw => (
                "Kresba",
                "excalidraw.md",
                ExcalidrawDoc::empty(true).serialize(),
            ),
            DocumentKind::DrawIo => ("Diagram", "drawio", DrawIoDoc::empty(false).serialize()),
            DocumentKind::Pdf | DocumentKind::Epub => return,
        };
        let folder = workspace
            .note()
            .map(|n| crate::workspace::parent_of(n.relative()).to_owned())
            .or_else(|| {
                workspace
                    .tabs()
                    .active_path()
                    .filter(|p| DocumentKind::of(p).is_some())
                    .map(|p| crate::workspace::parent_of(p).to_owned())
            })
            .unwrap_or_default();
        let join = |name: &str| {
            if folder.is_empty() {
                name.to_owned()
            } else {
                format!("{folder}/{name}")
            }
        };
        let mut index = 1;
        let path = loop {
            let name = if index == 1 {
                format!("{base}.{extension}")
            } else {
                format!("{base} {index}.{extension}")
            };
            let candidate = join(&name);
            let exists = workspace
                .vault()
                .resolve_document(&candidate)
                .map(|p| p.exists())
                .unwrap_or(true);
            if !exists {
                break candidate;
            }
            index += 1;
            if index > 999 {
                self.notice = Some("Nepodařilo se vymyslet volný název.".to_owned());
                return;
            }
        };
        if let Err(error) = workspace.vault().write_document(&path, content.as_bytes()) {
            self.notice = Some(error.to_string());
            return;
        }
        workspace.refresh_tree();
        self.open_note(&path);
    }

    /// Změna souboru z jiného programu: otevřený dokument se načte znovu.
    pub(super) fn docs_vault_events(&mut self, events: &[VaultEvent]) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let vault = workspace.vault().clone();
        let mut problem = None;
        for event in events {
            if !matches!(event.kind, EventKind::Modified | EventKind::Created) {
                continue;
            }
            let Some(Content::Drawing(state)) = self.docs.docs.get_mut(&event.path) else {
                continue;
            };
            let Ok(bytes) = vault.read_document(&event.path) else {
                continue;
            };
            if String::from_utf8_lossy(&bytes) == state.last {
                continue;
            }
            let Ok(doc) = parse_drawing(state.kind, &event.path, &bytes) else {
                problem = Some(format!("{}: změněný soubor nejde přečíst.", event.path));
                continue;
            };
            state.doc = doc;
            state.last = String::from_utf8_lossy(&bytes).into_owned();
            state.undo.clear();
            state.redo.clear();
            state.rebuild(Some(&vault));
        }
        if problem.is_some() {
            self.notice = problem;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_are_thinned_and_capped() {
        let dense: Vec<[f32; 2]> = (0..5000).map(|i| [i as f32 * 0.1, 0.0]).collect();
        let thin = simplify(&dense);
        assert!(thin.len() <= MAX_STROKE_POINTS + 1);
        assert_eq!(thin.last(), dense.last());
        let tiny = simplify(&[[0.0, 0.0], [0.5, 0.5], [10.0, 10.0]]);
        assert_eq!(tiny, [[0.0, 0.0], [10.0, 10.0]]);
        assert!(simplify(&[]).is_empty());
    }

    #[test]
    fn rounds_to_the_grid() {
        assert_eq!(round_to(31.0, 20.0), 40.0);
        assert_eq!(round_to(29.0, 20.0), 20.0);
        assert_eq!(round_to(-31.0, 20.0), -40.0);
    }

    #[test]
    fn undo_restores_the_previous_drawing() {
        let mut state = DrawingState::new(
            Box::new(CanvasDoc::empty()),
            DocumentKind::Canvas,
            String::new(),
        );
        state.begin();
        state.doc.add(Tool::Text, &[[0.0, 0.0]], "A");
        assert_eq!(state.undo.len(), 1);
        let restored = state.undo.pop().expect("snímek");
        let doc =
            parse_drawing(DocumentKind::Canvas, "a.canvas", restored.as_bytes()).expect("platné");
        state.doc = doc;
        state.rebuild(None);
        assert!(state.scene.shapes.is_empty());
    }

    #[test]
    fn excerpts_skip_front_matter() {
        let dir = tempfile::tempdir().expect("složka");
        let vault = Vault::open(dir.path()).expect("vault");
        std::fs::write(
            dir.path().join("a.md"),
            "---\ntags: [x]\n---\n# Nadpis\n\nPrvní odstavec.\n",
        )
        .expect("zápis");
        let excerpt = note_excerpt(&vault, "a.md").expect("úryvek");
        assert_eq!(excerpt, "# Nadpis\nPrvní odstavec.");
        assert!(note_excerpt(&vault, "obrazek.png").is_none());
        assert!(note_excerpt(&vault, "chybi.md").is_none());
    }

    #[test]
    fn loads_documents_and_reports_broken_ones() {
        let dir = tempfile::tempdir().expect("složka");
        let vault = Vault::open(dir.path()).expect("vault");
        vault
            .write_document("a.canvas", br#"{"nodes":[{"id":"1","type":"text","text":"x","x":0,"y":0,"width":100,"height":50}],"edges":[]}"#)
            .expect("zápis");
        vault.write_document("b.canvas", b"{").expect("zápis");
        vault.write_document("c.pdf", b"nejsem pdf").expect("zápis");
        assert!(
            matches!(load_content(&vault, "a.canvas"), Content::Drawing(s) if !s.scene.shapes.is_empty())
        );
        assert!(matches!(
            load_content(&vault, "b.canvas"),
            Content::Failed(_)
        ));
        assert!(matches!(load_content(&vault, "c.pdf"), Content::Failed(_)));
        assert!(matches!(
            load_content(&vault, "chybi.canvas"),
            Content::Failed(_)
        ));
    }

    use crate::app::tests::{app, vault_dir};

    fn open(files: &[(&str, &[u8])]) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(&[]);
        for (name, bytes) in files {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().expect("složka")).expect("složka");
            std::fs::write(path, bytes).expect("zápis");
        }
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        (dir, app)
    }

    fn doc(app: &mut Samar, message: DocMessage) {
        let _ = app.update(Message::Doc(message));
    }

    fn on_disk(dir: &tempfile::TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(name)).expect("čtení")
    }

    #[test]
    fn a_canvas_opens_as_a_tab_and_every_edit_is_saved_and_undoable() {
        let (dir, mut app) = open(&[("Plán.canvas", br#"{"nodes":[],"edges":[]}"#)]);
        let _ = app.update(Message::OpenNote("Plán.canvas".into()));
        assert_eq!(app.active_document(), Some("Plán.canvas"));
        assert!(matches!(
            app.docs.docs.get("Plán.canvas"),
            Some(Content::Drawing(_))
        ));
        let rows = app.workspace.as_ref().expect("vault").rows().to_vec();
        assert!(rows.iter().any(|r| r.path == "Plán.canvas"));

        doc(
            &mut app,
            DocMessage::Add {
                tool: Tool::Rect,
                points: vec![[0.0, 0.0], [200.0, 100.0]],
            },
        );
        assert_eq!(
            on_disk(&dir, "Plán.canvas")
                .matches("\"type\": \"text\"")
                .count(),
            1
        );
        doc(&mut app, DocMessage::Undo);
        assert_eq!(on_disk(&dir, "Plán.canvas").matches("\"type\"").count(), 0);
        doc(&mut app, DocMessage::Redo);
        assert_eq!(
            on_disk(&dir, "Plán.canvas")
                .matches("\"type\": \"text\"")
                .count(),
            1
        );

        // Text karty: dvojklik otevře úpravu, potvrzení ho zapíše.
        let id = match app.docs.docs.get("Plán.canvas") {
            Some(Content::Drawing(state)) => state.scene.shapes[0].id.clone(),
            _ => panic!("kresba"),
        };
        doc(&mut app, DocMessage::EditText(id));
        doc(&mut app, DocMessage::EditInput("Nápad".into()));
        doc(&mut app, DocMessage::EditSubmit);
        assert!(on_disk(&dir, "Plán.canvas").contains("Nápad"));
        // Smazání vybrané karty.
        let id = match app.docs.docs.get("Plán.canvas") {
            Some(Content::Drawing(state)) => state.scene.shapes[0].id.clone(),
            _ => panic!("kresba"),
        };
        doc(&mut app, DocMessage::Select(Some(id)));
        doc(&mut app, DocMessage::Delete);
        assert!(!on_disk(&dir, "Plán.canvas").contains("Nápad"));
    }

    #[test]
    fn an_excalidraw_note_is_a_drawing_not_a_note() {
        let md = "---\n\nexcalidraw-plugin: parsed\n---\n# Excalidraw Data\n\n## Text Elements\n%%\n## Drawing\n```json\n{\"type\":\"excalidraw\",\"elements\":[],\"appState\":{},\"files\":{}}\n```\n%%\n";
        let (dir, mut app) = open(&[("Kresba.excalidraw.md", md.as_bytes())]);
        let _ = app.update(Message::OpenNote("Kresba.excalidraw.md".into()));
        assert_eq!(app.active_document(), Some("Kresba.excalidraw.md"));
        doc(
            &mut app,
            DocMessage::Add {
                tool: Tool::Ellipse,
                points: vec![[0.0, 0.0], [50.0, 50.0]],
            },
        );
        doc(
            &mut app,
            DocMessage::Add {
                tool: Tool::Draw,
                points: vec![[0.0, 0.0], [10.0, 9.0], [30.0, 4.0]],
            },
        );
        let saved = on_disk(&dir, "Kresba.excalidraw.md");
        assert!(saved.contains("\"type\":\"ellipse\"") && saved.contains("\"type\":\"freedraw\""));
        assert!(saved.starts_with("---\n\nexcalidraw-plugin: parsed"));
    }

    #[test]
    fn new_documents_are_created_and_opened() {
        let (dir, mut app) = open(&[]);
        let _ = app.update(Message::NewDocument(DocumentKind::Canvas));
        let _ = app.update(Message::NewDocument(DocumentKind::Excalidraw));
        let _ = app.update(Message::NewDocument(DocumentKind::DrawIo));
        let _ = app.update(Message::NewDocument(DocumentKind::Canvas));
        for name in [
            "Plátno.canvas",
            "Plátno 2.canvas",
            "Kresba.excalidraw.md",
            "Diagram.drawio",
        ] {
            assert!(dir.path().join(name).is_file(), "{name}");
        }
        assert_eq!(app.active_document(), Some("Plátno 2.canvas"));
    }

    #[test]
    fn a_broken_document_shows_an_error_instead_of_a_drawing() {
        let (_dir, mut app) = open(&[("Rozbité.canvas", b"{")]);
        let _ = app.update(Message::OpenNote("Rozbité.canvas".into()));
        assert!(matches!(
            app.docs.docs.get("Rozbité.canvas"),
            Some(Content::Failed(_))
        ));
    }

    #[test]
    fn a_disabled_module_does_not_load_its_documents() {
        let (_dir, mut app) = open(&[("a.canvas", br#"{}"#)]);
        let _ = app.update(Message::ToggleModule(modules::ModuleToggle {
            id: modules::CANVAS,
            enable: false,
        }));
        let _ = app.update(Message::OpenNote("a.canvas".into()));
        assert!(app.docs.docs.is_empty());
    }

    #[test]
    fn epub_annotations_are_saved_as_markdown_beside_the_book() {
        let book = include_bytes!("../../../../fixtures/vault/Dokumenty/Ukázka.epub");
        let (dir, mut app) = open(&[("Dokumenty/Ukázka.epub", book)]);
        let _ = app.update(Message::OpenNote("Dokumenty/Ukázka.epub".into()));
        assert!(matches!(
            app.docs.docs.get("Dokumenty/Ukázka.epub"),
            Some(Content::Epub(s)) if s.epub.chapters.len() == 2
        ));
        doc(&mut app, DocMessage::GoChapter(1));
        doc(
            &mut app,
            DocMessage::QuoteBlock("Odstavec lze citovat.".into()),
        );
        doc(&mut app, DocMessage::CommentInput("Důležité".into()));
        doc(&mut app, DocMessage::AnnotationAdd);
        let note = on_disk(&dir, "Dokumenty/Ukázka.epub.anotace.md");
        assert!(
            note.contains("## Kapitola 2")
                && note.contains("> Odstavec lze citovat.")
                && note.contains("Důležité")
        );
        doc(&mut app, DocMessage::AnnotationRemove(0));
        assert!(!on_disk(&dir, "Dokumenty/Ukázka.epub.anotace.md").contains("Důležité"));
    }

    #[test]
    fn a_pdf_opens_and_requests_its_first_page() {
        let pdf = include_bytes!("../../../../fixtures/vault/Dokumenty/Ukazka.pdf");
        let (_dir, mut app) = open(&[("Dokumenty/Ukazka.pdf", pdf)]);
        let _ = app.update(Message::OpenNote("Dokumenty/Ukazka.pdf".into()));
        match app.docs.docs.get("Dokumenty/Ukazka.pdf") {
            Some(Content::Pdf(state)) => {
                assert_eq!(state.pdf.page_count(), 3);
                assert!(state.loading, "první strana se vykresluje");
            }
            other => panic!("{other:?}"),
        }
    }
}
