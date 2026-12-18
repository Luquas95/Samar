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
//!   ([`embeds::is_cycle`]) a panel ukáže varování.

use std::collections::HashMap;
use std::sync::Arc;

use iced::{Point, Size};
use samar_core::EditorMode;

use super::super::embeds::{self, ChainLink, EmbedBody, EmbedKey, Embedded, MAX_DEPTH};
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
            let note = self
                .note_path
                .as_deref()
                .map(ChainLink::note_name)
                .unwrap_or_default();
            vec![ChainLink {
                note,
                heading: None,
                block: None,
            }]
        } else {
            self.embed_chain.to_vec()
        }
    }

    fn embed_link(&self, key: &EmbedKey, lineage: &[ChainLink]) -> ChainLink {
        let own = lineage.last().map_or("", |link| link.note.as_str());
        ChainLink::of(key, own)
    }

    /// Klíč, na který se aplikace zeptá indexu: prázdný cíl v náhledu míří do poznámky náhledu.
    fn resolve_embed(&self, key: &EmbedKey) -> EmbedKey {
        let mut key = key.clone();
        if key.target.trim().is_empty() {
            key.target = self.embed_owner.clone();
        }
        key
    }

    /// Embedy poznámek, na jejichž obsah se ještě nikdo nezeptal, včetně embedů uvnitř
    /// náhledů. Volající je načte z indexu a výsledek vrátí přes [`Self::set_embed`]. Embed,
    /// který vede do cyklu, se nenačítá.
    pub fn wanted_embeds(&mut self) -> Vec<EmbedKey> {
        let lineage = self.embed_lineage();
        let local: Vec<EmbedKey> = self.styler.note_embeds().collect();
        let mut fresh: Vec<EmbedKey> = Vec::new();
        let mut cycles = false;
        for key in local {
            if !self.embeds_requested.insert(key.clone()) {
                continue;
            }
            if embeds::is_cycle(&lineage, &self.embed_link(&key, &lineage)) {
                cycles = true;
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
            for key in preview.state.wanted_embeds() {
                if !fresh.contains(&key) {
                    fresh.push(key);
                }
            }
            nested_changed |= preview.state.embed_bodies != before;
        }
        if (cycles || nested_changed) && self.sync_embed_bodies() {
            self.restyle();
        }
        fresh
    }

    /// Obsah embedu z indexu (`None`: cíl neexistuje). Řádky s embedem se znovu rozvrhnou,
    /// náhled se postaví jen při změně obsahu.
    pub fn set_embed(&mut self, key: EmbedKey, embedded: Option<Embedded>) {
        if self.deliver_embed(&key, &embedded, &mut HashMap::new()) {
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
        global: &EmbedKey,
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
            let cyclic = embeds::is_cycle(&lineage, &self.embed_link(&key, &lineage));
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
        let mut chain = lineage.to_vec();
        chain.push(self.embed_link(key, lineage));
        state.embed_chain = Arc::new(chain);
        state.embed_owner = self.resolve_embed(key).target;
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
        let bottom = self
            .buffer
            .layout_runs()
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
            if embeds::is_cycle(&lineage, &self.embed_link(&key, &lineage)) {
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

    /// Odkaz pod bodem ve vysázeném embedu (i vnořeném); klik na něj ho otevře.
    pub(crate) fn embed_link_at(&self, point: Point) -> Option<LinkSpan> {
        if self.embed_previews.is_empty() {
            return None;
        }
        self.block_decorations()
            .into_iter()
            .find_map(|decor| match decor {
                Decor::Embed { rect, key } if rect.contains(point) => {
                    let preview = self.embed_previews.get(&key)?;
                    let local = Point::new(point.x - rect.x, point.y - rect.y);
                    preview
                        .state
                        .embed_link_at(local)
                        .or_else(|| preview.state.link_at_point(local))
                }
                _ => None,
            })
    }
}
