//! Náhledy embedů poznámek (#271). Obsah `![[Poznámka]]`, `![[Poznámka#Nadpis]]` a
//! `![[Poznámka^blok]]` se sází vnořeným stavem editoru v režimu čtení, tedy stejnou cestou
//! jako Live Preview: `Styler` (inline formátování, barvy, skryté značky), dekorace (odrážky,
//! citace, bloky kódu, callouty), obrázky, zaškrtávátka úkolů a tabulky. Widget náhled
//! nakreslí do plochy `Decor::Embed` pod titulkem panelu.
//!
//! - Obsah přijde z indexu ([`EditorState::set_embed`]); náhled se postaví jen při změně obsahu,
//!   šířky editoru, barev nebo písma, takže překreslení ani psaní mimo embed ho nesází znovu.
//! - Embedy uvnitř náhledu se načtou stejně (jejich klíče vrací [`EditorState::wanted_embeds`]
//!   editoru poznámky), nejvýš [`MAX_DEPTH`] úrovní; v nejhlubší úrovni jsou textem.
//! - Embed, který vede zpátky do poznámky nebo sekce v řetězu (A → B → A), se nesází
//!   ([`embeds::is_cycle`]) a panel ukáže varování. Řetěz drží cesty poznámek ve vaultu
//!   (z odpovědi indexu), takže stejný název v jiné složce cyklus není.
//! - Cíle embedů a odkazů uvnitř náhledu se hledají od vložené poznámky (`embed_owner`), ne od
//!   otevřené.

use std::collections::HashMap;
use std::sync::Arc;

use iced::{Point, Size};
use samar_core::EditorMode;

use super::super::embeds::{self, ChainLink, EmbedBody, EmbedKey, EmbedQuery, Embedded, MAX_DEPTH};
use super::super::links::LinkSpan;
use super::super::syntax::{EMBED_INSET, Styler};
use super::{Carried, Decor, EditorState, LINE_HEIGHT_FACTOR};

/// Mezera mezi náhledem a pravým okrajem panelu.
const RIGHT_PAD: f32 = 8.0;
/// Nejvyšší výška náhledu v řádcích textu; delší obsah se ořízne a pod ním je „…“.
const MAX_BODY_ROWS: f32 = 20.0;

/// Bloky, jejichž výsledek počítá aplikace jen pro otevřenou poznámku (skripty, dotazy do
/// indexu, mapy); v náhledu embedu zůstanou kódem, místo aby věčně čekaly na výsledek.
const COMPUTED_BLOCKS: [&str; 6] = ["samar-js", "dataview", "dataviewjs", "base", "map", "jira"];

/// Vysázený náhled jednoho embedu.
#[derive(Debug)]
pub(in crate::editor_view) struct EmbedPreview {
    state: Box<EditorState>,
    /// Výška plochy obsahu a zda se obsah nevešel celý.
    height: f32,
    truncated: bool,
}

impl EmbedPreview {
    fn body(&self) -> EmbedBody {
        EmbedBody::Preview {
            height: self.height,
            truncated: self.truncated,
        }
    }
}

impl EditorState {
    /// Šířka náhledu embedu v panelu (od odsazení za pruhem po pravý okraj).
    pub(super) fn embed_preview_width(&self) -> f32 {
        (self.viewport.width - EMBED_INSET - RIGHT_PAD).max(1.0)
    }

    fn embed_preview_height(&self) -> f32 {
        self.size * LINE_HEIGHT_FACTOR * MAX_BODY_ROWS
    }

    /// Vnořený editor, který kreslí obsah embedu `key` (klíč tak, jak je zapsaný v textu).
    pub(in crate::editor_view) fn embed_preview(&self, key: &EmbedKey) -> Option<&EditorState> {
        self.embed_previews
            .get(key)
            .map(|preview| preview.state.as_ref())
    }

    /// Řetěz embedů od otevřené poznámky po tento stav (u editoru poznámky jen ona sama).
    fn embed_lineage(&self) -> Vec<ChainLink> {
        if self.embed_chain.is_empty() {
            vec![ChainLink {
                note: ChainLink::note_path(self.note_path.as_deref().unwrap_or_default()),
                heading: None,
                block: None,
            }]
        } else {
            self.embed_chain.to_vec()
        }
    }

    /// Článek řetězu pro embed `key` s načteným obsahem `content`. Bez cesty z indexu se
    /// vezme cíl zápisu (prázdný cíl = poznámka, ve které embed je).
    fn embed_link(&self, key: &EmbedKey, content: &Embedded, lineage: &[ChainLink]) -> ChainLink {
        if !content.path.is_empty() {
            return ChainLink::at(&content.path, key);
        }
        let mut link = ChainLink::at(&key.target, key);
        if key.target.trim().is_empty() {
            link.note = lineage.last().map(|l| l.note.clone()).unwrap_or_default();
        }
        link
    }

    /// Vede embed `key` (s už načteným obsahem) do cyklu?
    fn embed_is_cycle(&self, key: &EmbedKey, lineage: &[ChainLink]) -> bool {
        match self.embeds.get(key) {
            Some(Some(content)) => {
                embeds::is_cycle(lineage, &self.embed_link(key, content, lineage))
            }
            _ => false,
        }
    }

    /// Dotaz, kterým se aplikace zeptá indexu: cíl se hledá od poznámky, ve které embed je.
    fn resolve_embed(&self, key: &EmbedKey) -> EmbedQuery {
        EmbedQuery {
            from: self.embed_owner.clone(),
            key: key.clone(),
        }
    }

    /// Embedy poznámek, na jejichž obsah se ještě nikdo nezeptal, včetně embedů uvnitř
    /// náhledů. Volající je načte z indexu a výsledek vrátí přes [`Self::set_embed`]. Cyklus se
    /// pozná až podle cesty v odpovědi; takový embed se pak nesází a dál nenačítá.
    pub fn wanted_embeds(&mut self) -> Vec<EmbedQuery> {
        let local: Vec<EmbedKey> = self.styler.note_embeds().collect();
        let mut fresh: Vec<EmbedQuery> = Vec::new();
        for key in local {
            if !self.embeds_requested.insert(key.clone()) {
                continue;
            }
            let global = self.resolve_embed(&key);
            if !fresh.contains(&global) {
                fresh.push(global);
            }
        }
        let mut nested_changed = false;
        for preview in self.embed_previews.values_mut() {
            let before = preview.state.embed_bodies.clone();
            for query in preview.state.wanted_embeds() {
                if !fresh.contains(&query) {
                    fresh.push(query);
                }
            }
            nested_changed |= preview.state.embed_bodies != before;
        }
        if nested_changed && self.sync_embed_bodies() {
            self.restyle();
        }
        fresh
    }

    /// Obsah embedu z indexu (`None`: cíl neexistuje). Řádky s embedem se znovu rozvrhnou,
    /// náhled se postaví jen při změně obsahu.
    pub fn set_embed(&mut self, query: impl Into<EmbedQuery>, embedded: Option<Embedded>) {
        if self.deliver_embed(&query.into(), &embedded, &mut HashMap::new()) {
            self.restyle();
        }
    }

    /// Při příští kontrole se obsah všech embedů (i v náhledech) načte znovu (poznámky se
    /// změnily); dosavadní obsah zůstává vidět, dokud nepřijde nový.
    pub fn refresh_embeds(&mut self) {
        self.embeds_requested.clear();
        for preview in self.embed_previews.values_mut() {
            preview.state.refresh_embeds();
        }
    }

    /// Předá obsah embedu `global` (klíč dotazu do indexu) tomuto stavu a náhledům v něm.
    /// `old`: dřívější náhledy podle klíče, jejichž načtené embedy se převezmou. Vrací `true`,
    /// když se má tento stav přestylovat.
    fn deliver_embed(
        &mut self,
        global: &EmbedQuery,
        embedded: &Option<Embedded>,
        old: &mut HashMap<EmbedKey, EmbedPreview>,
    ) -> bool {
        let mut local: Vec<EmbedKey> = Vec::new();
        for key in self.styler.note_embeds() {
            if self.resolve_embed(&key) == *global && !local.contains(&key) {
                local.push(key);
            }
        }
        let lineage = self.embed_lineage();
        let mut changed = false;
        for key in local {
            let same = self.embeds.get(&key) == Some(embedded);
            if !same {
                Arc::make_mut(&mut self.embeds).insert(key.clone(), embedded.clone());
                changed = true;
            }
            let cyclic = self.embed_is_cycle(&key, &lineage);
            let too_deep = lineage.len() > MAX_DEPTH;
            match embedded {
                Some(content) if !cyclic && !too_deep => {
                    if !same || !self.embed_previews.contains_key(&key) {
                        let previous = self
                            .embed_previews
                            .remove(&key)
                            .or_else(|| old.remove(&key));
                        let preview = self.build_embed_preview(&key, content, &lineage, previous);
                        self.embed_previews.insert(key, preview);
                        changed = true;
                    }
                }
                _ => {
                    if self.embed_previews.remove(&key).is_some() {
                        changed = true;
                    }
                }
            }
        }
        let mut nested = false;
        for preview in self.embed_previews.values_mut() {
            if preview
                .state
                .deliver_embed(global, embedded, &mut HashMap::new())
            {
                preview.state.restyle();
                nested = true;
            }
        }
        if changed || nested {
            changed |= self.sync_embed_bodies();
        }
        changed
    }

    /// Postaví náhled embedu `key` s obsahem `content`. Z dřívějšího náhledu `previous` se
    /// převezmou načtené embedy, aby se nemusely načítat znovu.
    fn build_embed_preview(
        &self,
        key: &EmbedKey,
        content: &Embedded,
        lineage: &[ChainLink],
        previous: Option<EmbedPreview>,
    ) -> EmbedPreview {
        let title = key.heading.as_deref().unwrap_or(&content.title);
        let source = embeds::preview_source(&content.text, title);
        let first_line = content.line + embeds::preview_offset(&content.text, title);
        let mut styler = Styler::new(self.styler.colors(), EditorMode::Reading);
        styler.set_tables(self.styler.tables());
        let mut blocks = (*self.blocks).clone();
        for language in COMPUTED_BLOCKS
            .iter()
            .copied()
            .chain(samar_script::DECLARATIVE.iter().copied())
        {
            blocks.remove(language);
        }
        let mut state = EditorState::with_family(
            &source,
            self.family,
            self.size,
            styler,
            Carried {
                images: self.images.clone(),
                tasks: self.tasks.clone(),
                note_path: None,
                blocks: Arc::new(blocks),
                scripts: Arc::default(),
                extensions: self.extensions.clone(),
            },
        );
        let link = self.embed_link(key, content, lineage);
        let mut chain = lineage.to_vec();
        chain.push(link);
        state.embed_chain = Arc::new(chain);
        // Cíle embedů a odkazů v náhledu se hledají od vložené poznámky.
        state.embed_owner = if content.path.is_empty() {
            if key.target.trim().is_empty() {
                self.embed_owner.clone()
            } else {
                key.target.clone()
            }
        } else {
            content.path.clone()
        };
        state.embed_source = (!content.path.is_empty()).then(|| (content.path.clone(), first_line));
        state.resize(Size::new(
            self.embed_preview_width(),
            self.embed_preview_height(),
        ));
        if let Some(previous) = previous {
            state.adopt_embeds(*previous.state);
        }
        // Cyklické embedy v náhledu ukáže varování hned, ne až po dotazu do indexu.
        if state.sync_embed_bodies() {
            state.restyle();
        }
        let (height, truncated) = state.embed_content_height();
        EmbedPreview {
            state: Box::new(state),
            height,
            truncated,
        }
    }

    /// Převezme načtené embedy (a jejich náhledy) ze starší verze téhož náhledu.
    fn adopt_embeds(&mut self, mut old: EditorState) {
        let mut previous = std::mem::take(&mut old.embed_previews);
        let store = old.embeds.clone();
        let mut changed = false;
        for (local, value) in store.iter() {
            let global = self.resolve_embed(local);
            changed |= self.deliver_embed(&global, value, &mut previous);
            self.embeds_requested.insert(local.clone());
        }
        if changed {
            self.restyle();
        }
    }

    /// Výška vysázeného obsahu (nejvýš výška náhledu) a zda se obsah nevešel celý.
    fn embed_content_height(&self) -> (f32, bool) {
        if self.editor.text().trim().is_empty() {
            return (0.0, false);
        }
        let bottom = super::visible_runs(&self.buffer)
            .map(|run| run.line_top + run.line_height)
            .fold(0.0_f32, f32::max);
        (
            bottom.clamp(0.0, self.viewport.height),
            !self.at_document_end(),
        )
    }

    /// Znovu postaví náhledy (změna barev, písma, obrázků, modulů); načtený obsah zůstává.
    pub(super) fn rebuild_embed_previews(&mut self) {
        if self.embed_previews.is_empty() {
            return;
        }
        let previous = std::mem::take(&mut self.embed_previews);
        let lineage = self.embed_lineage();
        for (key, preview) in previous {
            let Some(Some(content)) = self.embeds.get(&key).cloned() else {
                continue;
            };
            let fresh = self.build_embed_preview(&key, &content, &lineage, Some(preview));
            self.embed_previews.insert(key, fresh);
        }
        self.sync_embed_bodies();
    }

    /// Šířka editoru se změnila: náhledy se přesázejí na novou šířku.
    pub(super) fn resize_embed_previews(&mut self) {
        if self.embed_previews.is_empty() {
            return;
        }
        let size = Size::new(self.embed_preview_width(), self.embed_preview_height());
        for preview in self.embed_previews.values_mut() {
            preview.state.resize(size);
        }
        self.sync_embed_bodies();
    }

    /// Přepočítá výšky náhledů a to, jak se kreslí obsah každého embedu. Vrací `true`, když
    /// se něco změnilo (řádky s embedy se mají přestylovat).
    fn sync_embed_bodies(&mut self) -> bool {
        for preview in self.embed_previews.values_mut() {
            let (height, truncated) = preview.state.embed_content_height();
            preview.height = height;
            preview.truncated = truncated;
        }
        let lineage = self.embed_lineage();
        let mut bodies = HashMap::new();
        for key in self.styler.note_embeds() {
            if self.embed_is_cycle(&key, &lineage) {
                bodies.insert(key, EmbedBody::Cycle);
            } else if let Some(preview) = self.embed_previews.get(&key) {
                bodies.insert(key, preview.body());
            }
        }
        let changed = *self.embed_bodies != bodies;
        if changed {
            self.embed_bodies = Arc::new(bodies);
        }
        changed
    }

    /// Zaškrtávátko úkolu pod bodem ve vysázeném embedu (i vnořeném): poznámka, ve které úkol
    /// je (cesta ve vaultu), číslo řádku v jejím souboru a text řádku (kontrola, že se soubor
    /// mezitím nezměnil). Klik na něj úkol přepne ve zdrojové poznámce (#281).
    pub(crate) fn embed_task_at(&self, point: Point) -> Option<(String, usize, String)> {
        if self.embed_previews.is_empty() {
            return None;
        }
        // Zaškrtávátko u levého okraje panelu může kousek přesahovat vlevo (`draw_embedded`).
        let margin = self.size;
        self.block_decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::Embed { rect, key }
                    if point.y >= rect.y
                        && point.y < rect.y + rect.height
                        && point.x >= rect.x - margin
                        && point.x < rect.x + rect.width =>
                {
                    let preview = self.embed_previews.get(&key)?;
                    let local = Point::new(point.x - rect.x, point.y - rect.y);
                    preview.state.embed_task_at(local).or_else(|| {
                        let task = preview
                            .state
                            .task_boxes()
                            .into_iter()
                            .find(|task| task.rect.contains(local))?;
                        let (path, first) = preview.state.embed_source.clone()?;
                        let buffer = preview.state.editor.buffer();
                        let line = buffer.line_of(task.index);
                        let text = buffer.line_text(line).trim().to_owned();
                        Some((path, first + line, text))
                    })
                }
                _ => None,
            })
    }

    /// Odkaz pod bodem ve vysázeném embedu (i vnořeném) a poznámka, ve které je (cesta ve
    /// vaultu, od ní se hledá cíl); klik na něj ho otevře.
    pub(crate) fn embed_link_at(&self, point: Point) -> Option<(LinkSpan, String)> {
        if self.embed_previews.is_empty() {
            return None;
        }
        self.block_decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::Embed { rect, key } if rect.contains(point) => {
                    let preview = self.embed_previews.get(&key)?;
                    let local = Point::new(point.x - rect.x, point.y - rect.y);
                    preview.state.embed_link_at(local).or_else(|| {
                        let span = preview.state.link_at_point(local)?;
                        Some((span, preview.state.embed_owner.clone()))
                    })
                }
                _ => None,
            })
    }
}
