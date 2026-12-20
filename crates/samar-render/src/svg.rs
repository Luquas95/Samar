//! Obrázky SVG z vaultu (`![[logo.svg]]`): bezpečné vykreslení do pixelů přes `resvg`.
//!
//! SVG je cizí obsah, proto se vykresluje bez přístupu ven:
//!
//! - skripty, animace ani odkazy `resvg` neprovádí (SVG je pro něj jen kresba);
//! - `<image>` smí jen vložená rastrová data (`data:image/png;base64,…`); odkaz na soubor nebo
//!   adresu (`file:`, `http:`, relativní cesta) se zahodí, takže SVG nic nenačte z disku ani sítě;
//! - písma jsou jen vestavěná (Liberation Sans), systémová ani webová se nenačítají;
//! - velikost souboru i výsledku je omezená (ochrana před zahlcením);
//! - před převodem `usvg` se spočítá, kolik prvků by vzniklo po rozbalení odkazů (`<use>`,
//!   `url(#…)`), a obrázek nad limitem prvků, filtrů nebo hloubky vnoření se odmítne; po převodu
//!   se prvky spočítají znovu (značky `marker` se rozbalí až v `usvg`). Komprimované SVGZ se
//!   nerozbaluje (mohlo by být „bomba“).

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use resvg::usvg::roxmltree;
use resvg::usvg::{ImageHrefResolver, ImageKind, Node, Options, Tree};

use crate::mermaid::{FONT_FAMILY, fontdb, unpremultiply};

/// Největší soubor SVG, který se vykreslí (bajty).
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
/// Nejvíc uzlů XML, které se vůbec načtou (prvky, text, komentáře).
const MAX_XML_NODES: u32 = 200_000;
/// Nejvíc prvků kresby po rozbalení odkazů (`<use>`, `url(#…)`) i ve stromu `usvg`.
pub const MAX_ELEMENTS: u64 = 50_000;
/// Nejvíc použití filtrů (`filter="url(#…)"`) po rozbalení odkazů; každý filtr je drahý.
pub const MAX_FILTERS: u64 = 32;
/// Nejhlubší vnoření prvků včetně řetězu odkazů (rekurzivní převod by jinak mohl přetéct zásobník).
pub const MAX_DEPTH: usize = 128;
/// Nejvíc různých cílů `url(#…)` v pravidlech `<style>`.
pub const MAX_STYLED_TARGETS: usize = 256;
/// Krokový rozpočet celé kontroly (navštívený uzel, vyhledání id): čas kontroly je shora
/// omezený bez ohledu na tvar vstupu.
pub const MAX_STEPS: u64 = 1_000_000;
/// Nejdelší strana výsledku v pixelech.
const MAX_SIDE: f32 = 4096.0;

/// Vykreslený obrázek: přirozená velikost v bodech a nepředmultiplikované RGBA pixely
/// (`pixel_width` × `pixel_height`, podle `scale` větší než přirozená velikost).
#[derive(Debug, Clone, PartialEq)]
pub struct SvgImage {
    pub width: f32,
    pub height: f32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub rgba: Vec<u8>,
}

/// Chyba vykreslení SVG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgError(pub String);

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SvgError {}

/// Volby `usvg` bez přístupu k souborům a síti (viz popis modulu).
fn options() -> Options<'static> {
    Options {
        resources_dir: None,
        fontdb: fontdb(),
        font_family: FONT_FAMILY.to_owned(),
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|mime: &str, data: Arc<Vec<u8>>, _: &Options| match mime {
                "image/png" => Some(ImageKind::PNG(data)),
                "image/jpg" | "image/jpeg" => Some(ImageKind::JPEG(data)),
                "image/gif" => Some(ImageKind::GIF(data)),
                "image/webp" => Some(ImageKind::WEBP(data)),
                // Vnořené SVG ani neznámý typ se nevkládá.
                _ => None,
            }),
            resolve_string: Box::new(|_: &str, _: &Options| None),
        },
        ..Options::default()
    }
}

fn error(message: &str) -> SvgError {
    SvgError(message.to_owned())
}

fn parse(data: &[u8]) -> Result<Tree, SvgError> {
    if data.len() > MAX_BYTES {
        return Err(error("obrázek SVG je příliš velký (víc než 5 MB)"));
    }
    if data.starts_with(&[0x1f, 0x8b]) {
        return Err(error("komprimované SVG (SVGZ) se nezobrazuje"));
    }
    let text = std::str::from_utf8(data).map_err(|_| error("SVG není text v UTF-8"))?;
    let xml = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_XML_NODES,
        ..roxmltree::ParsingOptions::default()
    };
    let doc = roxmltree::Document::parse_with_options(text, xml).map_err(|e| match e {
        roxmltree::Error::NodesLimitReached => error("SVG má příliš mnoho prvků"),
        e => SvgError(format!("neplatné SVG: {e}")),
    })?;
    let budget = Budget::new();
    check_expansion(&doc, &budget)?;
    let tree =
        Tree::from_xmltree(&doc, &options()).map_err(|e| SvgError(format!("neplatné SVG: {e}")))?;
    check_tree(&tree, &budget)?;
    Ok(tree)
}

/// Krokový rozpočet sdílený všemi průchody kontroly ([`MAX_STEPS`]).
struct Budget(std::cell::Cell<u64>);

impl Budget {
    fn new() -> Self {
        Self(std::cell::Cell::new(MAX_STEPS))
    }

    fn step(&self) -> Result<(), SvgError> {
        let left = self.0.get();
        if left == 0 {
            return Err(error("SVG je na kontrolu příliš složité"));
        }
        self.0.set(left - 1);
        Ok(())
    }
}

/// Odhad práce po rozbalení: počet prvků, použití filtrů a nejdelší řetěz vnoření a odkazů
/// pod prvkem (výška, list má 1).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Cost {
    elements: u64,
    filters: u64,
    depth: u64,
}

impl Cost {
    /// Přičte práci vedle sebe: prvky a filtry se sčítají, hloubka je ta větší.
    fn add(&mut self, other: Cost) {
        self.elements = self.elements.saturating_add(other.elements);
        self.filters = self.filters.saturating_add(other.filters);
        self.depth = self.depth.max(other.depth);
    }

    fn over(self) -> bool {
        self.elements > MAX_ELEMENTS || self.filters > MAX_FILTERS || self.depth > MAX_DEPTH as u64
    }

    fn refuse(self) -> SvgError {
        if self.depth > MAX_DEPTH as u64 {
            error("SVG je příliš hluboko vnořené")
        } else if self.filters > MAX_FILTERS {
            error("SVG používá příliš mnoho filtrů")
        } else {
            error("SVG má po rozbalení odkazů příliš mnoho prvků")
        }
    }
}

/// Id cílů odkazů prvku: `href="#id"` (`<use>`, přechody, vzory) a `url(#id)` v atributech
/// a ve `style` (výplň, obrys, filtr, ořez, maska, značky).
fn references<'a>(node: roxmltree::Node<'a, '_>) -> Vec<&'a str> {
    let mut ids = Vec::new();
    for attribute in node.attributes() {
        let value = attribute.value();
        if attribute.name() == "href" {
            if let Some(id) = value.trim().strip_prefix('#') {
                ids.push(id);
            }
            continue;
        }
        url_ids(value, &mut ids);
    }
    ids
}

/// Id ze všech `url(#id)` v textu (atribut, `style`, obsah `<style>`).
fn url_ids<'a>(value: &'a str, ids: &mut Vec<&'a str>) {
    let mut rest = value;
    while let Some(at) = rest.find("url(") {
        rest = &rest[at + 4..];
        let inner = rest.trim_start().trim_start_matches(['\'', '"']);
        if let Some(id) = inner.strip_prefix('#') {
            let end = id.find([')', '\'', '"']).unwrap_or(id.len());
            ids.push(id[..end].trim());
        }
    }
}

fn uses_filter(node: roxmltree::Node<'_, '_>) -> bool {
    node.attribute("filter").is_some_and(|f| f.contains("url("))
        || node
            .attribute("style")
            .is_some_and(|s| s.contains("filter") && s.contains("url("))
}

/// Prvky, které samy kreslí nebo obsahují kreslené prvky; jen k nim se přičítá cena odkazů
/// z pravidel `<style>` (zarážka přechodu ani primitivum filtru výplň nekreslí).
fn can_draw(node: roxmltree::Node<'_, '_>) -> bool {
    matches!(
        node.tag_name().name(),
        "svg"
            | "g"
            | "a"
            | "switch"
            | "use"
            | "image"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "path"
            | "text"
            | "tspan"
            | "textPath"
    )
}

/// Přechod nerozbaluje žádnou geometrii: odkaz na něj ze stylu nic nestojí.
fn is_gradient(node: roxmltree::Node<'_, '_>) -> bool {
    matches!(node.tag_name().name(), "linearGradient" | "radialGradient")
}

/// Spočítá prvky, filtry a hloubku po rozbalení odkazů (s pamětí pro každý prvek, takže
/// i řetěz `<use>` s exponenciálním rozbalením se spočítá lineárně) a odmítne obrázek nad
/// limity.
///
/// Model hrozby: vstupem je libovolný soubor z vaultu (třeba stažený nebo synchronizovaný),
/// který může být sestavený tak, aby `usvg` nebo `resvg` rozbalily obří strom, zacyklily se
/// nebo přetekly zásobník. Kontrola je proto *horní odhad* a smí odmítnout i neškodný soubor
/// (ten pak zůstane v poznámce jako zdroj); nikdy nesmí propustit soubor nad limity. Celý
/// průchod má krokový rozpočet [`MAX_STEPS`], takže je časově omezený pro každý tvar vstupu.
/// Vykreslení běží mimo vlákno UI ve frontě s omezeným souběhem, takže zbytkové riziko je
/// zaměstnané pracovní vlákno, ne zaseknuté okno.
///
/// Pravidla v `<style>` můžou přes selektory dát `url(#…)` libovolnému prvku a tady se
/// nezjišťuje, kterému. Cena *obsahových* stylových cílů (vzor, maska, ořez, značka, filtr,
/// symbol, cokoli kromě přechodu) se proto přičte ke každému kreslicímu prvku a počítá se
/// k pevnému bodu: `styled₀ = 0`, `styledₖ₊₁ = Σ cena(cíl, styledₖ)`, nejvýš [`MAX_DEPTH`]
/// kol, každé kolo prodlouží řetěz o jednu úroveň. Obsahový cíl, který sám obsahuje kreslicí
/// prvek, tak dostane vlastní cenu znovu, hodnota v každém kole roste a SVG se odmítne.
/// Je to záměrně přísné: z pravidel se nedá bez vyhodnocení selektorů poznat, že řetěz končí,
/// a takové soubory (vzor nebo maska přes třídu) jsou v exportech poznámek vzácné. Běžný
/// případ, přechod přes třídu, nic nestojí.
fn check_expansion(doc: &roxmltree::Document<'_>, budget: &Budget) -> Result<(), SvgError> {
    let ids: HashMap<&str, roxmltree::NodeId> = doc
        .descendants()
        .filter_map(|node| Some((node.attribute("id")?, node.id())))
        .collect();
    let mut styled = Vec::new();
    for style in doc.descendants().filter(|n| n.has_tag_name("style")) {
        for text in style.descendants().filter_map(|n| n.text()) {
            url_ids(text, &mut styled);
        }
    }
    styled.retain(|id| ids.contains_key(id));
    styled.sort_unstable();
    styled.dedup();
    if styled.len() > MAX_STYLED_TARGETS {
        return Err(error("SVG má ve stylech příliš mnoho odkazů"));
    }
    let targets: Vec<roxmltree::Node<'_, '_>> = styled
        .iter()
        .filter_map(|id| ids.get(id).and_then(|id| doc.get_node(*id)))
        .filter(|node| !is_gradient(*node))
        .collect();
    let mut context = Context {
        doc,
        ids: &ids,
        styled: Cost::default(),
        budget,
    };
    let mut memo: HashMap<roxmltree::NodeId, Option<Cost>> = HashMap::new();
    let mut converged = targets.is_empty();
    for _ in 0..MAX_DEPTH {
        if converged {
            break;
        }
        memo.clear();
        let mut next = Cost::default();
        for target in &targets {
            budget.step()?;
            next.add(expanded_cost(&context, *target, &mut memo, 1)?);
            if next.over() {
                return Err(next.refuse());
            }
        }
        // Odkaz ze stylu je o úroveň hlouběji než prvek, který ho má.
        next.depth = next.depth.saturating_add(1);
        if next.over() {
            return Err(next.refuse());
        }
        converged = next == context.styled;
        context.styled = next;
    }
    if !converged {
        return Err(error("SVG má ve stylech odkazy bez konce"));
    }
    memo.clear();
    let cost = expanded_cost(&context, doc.root_element(), &mut memo, 0)?;
    if cost.over() {
        return Err(cost.refuse());
    }
    Ok(())
}

/// Co [`expanded_cost`] potřebuje o celém dokumentu.
struct Context<'d, 'i> {
    doc: &'d roxmltree::Document<'i>,
    ids: &'d HashMap<&'d str, roxmltree::NodeId>,
    /// Cena obsahových cílů `url(#…)` z pravidel `<style>`, přičítá se ke každému kreslicímu
    /// prvku. Filtry přidané stylem spočítá až [`check_tree`].
    styled: Cost,
    budget: &'d Budget,
}

/// Cena prvku na hloubce `depth` (počet úrovní nad ním). Rekurze nejde hlouběji než
/// [`MAX_DEPTH`]: hloubka se kontroluje i u prvku z paměti, protože tam nese výšku podstromu.
fn expanded_cost(
    context: &Context<'_, '_>,
    node: roxmltree::Node<'_, '_>,
    memo: &mut HashMap<roxmltree::NodeId, Option<Cost>>,
    depth: usize,
) -> Result<Cost, SvgError> {
    context.budget.step()?;
    if depth > MAX_DEPTH {
        return Err(error("SVG je příliš hluboko vnořené"));
    }
    let too_deep = |cost: Cost| (depth as u64).saturating_add(cost.depth) > MAX_DEPTH as u64 + 1;
    match memo.get(&node.id()) {
        Some(Some(cost)) => {
            if too_deep(*cost) {
                return Err(error("SVG je příliš hluboko vnořené"));
            }
            return Ok(*cost);
        }
        // Odkaz sám na sebe (cyklus) `usvg` vynechá.
        Some(None) => return Ok(Cost::default()),
        None => {}
    }
    memo.insert(node.id(), None);
    let mut inner = Cost::default();
    if can_draw(node) {
        inner.add(context.styled);
    }
    for child in node.children().filter(roxmltree::Node::is_element) {
        if inner.over() {
            break;
        }
        inner.add(expanded_cost(context, child, memo, depth + 1)?);
    }
    for id in references(node) {
        if inner.over() {
            break;
        }
        context.budget.step()?;
        let target = context.ids.get(id).and_then(|id| context.doc.get_node(*id));
        if let Some(target) = target {
            inner.add(expanded_cost(context, target, memo, depth + 1)?);
        }
    }
    let cost = Cost {
        elements: inner.elements.saturating_add(1),
        filters: inner.filters.saturating_add(u64::from(uses_filter(node))),
        depth: inner.depth.saturating_add(1),
    };
    if too_deep(cost) {
        return Err(error("SVG je příliš hluboko vnořené"));
    }
    memo.insert(node.id(), Some(cost));
    Ok(cost)
}

/// Kontrola stromu po převodu `usvg`: počet uzlů a filtrů včetně ořezů, masek, vzorů ve výplni
/// a obrysu (každé použití vzoru se počítá znovu, tak jak se kreslí) a zploštělého textu.
/// Průchod skončí, jakmile překročí limit, takže i vnořené vzory se projdou nejvýš
/// [`MAX_ELEMENTS`]krát.
fn check_tree(tree: &Tree, budget: &Budget) -> Result<(), SvgError> {
    let mut cost = Cost::default();
    let mut stack: Vec<&resvg::usvg::Group> = vec![tree.root()];
    while let Some(group) = stack.pop() {
        budget.step()?;
        cost.elements = cost.elements.saturating_add(1);
        cost.filters = cost.filters.saturating_add(group.filters().len() as u64);
        for filter in group.filters() {
            cost.elements = cost
                .elements
                .saturating_add(filter.primitives().len() as u64);
        }
        if let Some(clip) = group.clip_path() {
            stack.push(clip.root());
        }
        if let Some(mask) = group.mask() {
            stack.push(mask.root());
        }
        for child in group.children() {
            budget.step()?;
            match child {
                Node::Group(group) => stack.push(group),
                Node::Path(path) => {
                    cost.elements = cost.elements.saturating_add(1);
                    stack.extend(pattern_roots(path));
                }
                Node::Text(text) => {
                    cost.elements = cost.elements.saturating_add(1);
                    stack.push(text.flattened());
                }
                Node::Image(_) => cost.elements = cost.elements.saturating_add(1),
            }
        }
        if cost.over() {
            return Err(if cost.filters > MAX_FILTERS {
                error("SVG používá příliš mnoho filtrů")
            } else {
                error("SVG má příliš mnoho prvků")
            });
        }
    }
    Ok(())
}

/// Kořeny vzorů ve výplni a obrysu cesty.
fn pattern_roots(path: &resvg::usvg::Path) -> impl Iterator<Item = &resvg::usvg::Group> {
    let fill = path.fill().map(resvg::usvg::Fill::paint);
    let stroke = path.stroke().map(resvg::usvg::Stroke::paint);
    [fill, stroke]
        .into_iter()
        .flatten()
        .filter_map(|paint| match paint {
            resvg::usvg::Paint::Pattern(pattern) => Some(pattern.root()),
            _ => None,
        })
}

/// Přirozená velikost obrázku v bodech (podle `width`/`height`, jinak `viewBox`).
pub fn size(data: &[u8]) -> Result<(f32, f32), SvgError> {
    let tree = parse(data)?;
    Ok((tree.size().width(), tree.size().height()))
}

/// Vykreslí SVG do pixelů; `scale` je počet pixelů na bod (HiDPI, ostrost při zvětšení).
/// Nejdelší strana výsledku je nejvýš 4096 px.
pub fn rasterize(data: &[u8], scale: f32) -> Result<SvgImage, SvgError> {
    let tree = parse(data)?;
    let (width, height) = (tree.size().width(), tree.size().height());
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return Err(error("SVG nemá rozměry"));
    }
    // NaN ani nekonečno z volajícího neprojdou: `max` NaN zahodí, `min` srazí na strop.
    let scale = scale.max(0.25).min(MAX_SIDE / width.max(height));
    if !scale.is_finite() || scale <= 0.0 {
        return Err(error("neplatný rozměr obrázku"));
    }
    let pixel_width = (width * scale).ceil().max(1.0) as u32;
    let pixel_height = (height * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pixel_width, pixel_height)
        .ok_or_else(|| error("neplatný rozměr obrázku"))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(SvgImage {
        width,
        height,
        pixel_width,
        pixel_height,
        rgba: unpremultiply(pixmap.data()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
        <rect width="20" height="10" fill="#00ff00"/></svg>"##;

    fn pixel(image: &SvgImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * image.pixel_width + x) * 4) as usize;
        [
            image.rgba[i],
            image.rgba[i + 1],
            image.rgba[i + 2],
            image.rgba[i + 3],
        ]
    }

    #[test]
    fn renders_at_natural_size_times_scale() {
        let image = rasterize(SQUARE.as_bytes(), 2.0).unwrap();
        assert_eq!((image.width, image.height), (20.0, 10.0));
        assert_eq!((image.pixel_width, image.pixel_height), (40, 20));
        assert_eq!(pixel(&image, 5, 5), [0, 255, 0, 255]);
        assert_eq!(size(SQUARE.as_bytes()).unwrap(), (20.0, 10.0));
    }

    #[test]
    fn huge_drawings_are_capped_and_garbage_is_an_error() {
        let big = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="50000"/>"#;
        let image = rasterize(big.as_bytes(), 2.0).unwrap();
        assert_eq!((image.pixel_width, image.pixel_height), (4096, 2048));
        assert!(rasterize(b"neni svg", 1.0).is_err());
        assert!(rasterize(&vec![b' '; MAX_BYTES + 1], 1.0).is_err());
    }

    /// Spustí `f` a ověří, že skončil rychle (ochrana před zahlcením).
    fn quick<T>(what: &str, f: impl FnOnce() -> T) -> T {
        let start = std::time::Instant::now();
        let out = f();
        let took = start.elapsed();
        // Ladicí sestavení je pomalé; i tak musí odmítnutí trvat jen zlomek sekundy.
        assert!(
            took < std::time::Duration::from_millis(800),
            "{what}: {took:?}"
        );
        out
    }

    const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100">"#;

    #[test]
    fn millions_of_elements_are_refused() {
        // 60 000 prvků se do 5 MB vejde, ale přesáhne strop prvků.
        let mut svg = HEAD.to_owned();
        for _ in 0..60_000 {
            svg.push_str("<rect width='1' height='1'/>");
        }
        svg.push_str("</svg>");
        assert!(svg.len() < MAX_BYTES);
        let error = quick("prvky", || rasterize(svg.as_bytes(), 2.0)).unwrap_err();
        assert!(error.0.contains("příliš mnoho prvků"), "{error}");
        // Pod stropem se kreslí.
        let mut ok = HEAD.to_owned();
        for _ in 0..1_000 {
            ok.push_str("<rect width='1' height='1'/>");
        }
        ok.push_str("</svg>");
        assert!(quick("1000 prvků", || rasterize(ok.as_bytes(), 2.0)).is_ok());
    }

    #[test]
    fn exponentially_nested_use_is_refused_quickly() {
        // Každá úroveň použije předchozí desetkrát: 10^12 prvků po rozbalení.
        let mut svg = HEAD.to_owned();
        svg.push_str("<defs><rect id='l0' width='1' height='1'/>");
        for level in 1..=12 {
            svg.push_str(&format!("<g id='l{level}'>"));
            for _ in 0..10 {
                svg.push_str(&format!("<use xlink:href='#l{}'/>", level - 1));
            }
            svg.push_str("</g>");
        }
        svg.push_str("</defs><use xlink:href='#l12'/></svg>");
        let error = quick("use", || rasterize(svg.as_bytes(), 2.0)).unwrap_err();
        assert!(error.0.contains("po rozbalení"), "{error}");
        // Odkaz sám na sebe nic nerozbalí ani nezacyklí.
        let cycle = format!("{HEAD}<g id='a'><use href='#a'/></g></svg>");
        assert!(quick("cyklus", || rasterize(cycle.as_bytes(), 1.0)).is_ok());
    }

    /// Vzor se 100 čtverci a `n` obdélníků, které ho použijí přes `style` v `<style>`.
    fn styled_pattern(n: usize) -> String {
        let mut svg = format!(
            "{HEAD}<style>rect.u {{ fill: url(#p) }}</style>\
             <defs><pattern id='p' width='10' height='10' patternUnits='userSpaceOnUse'>"
        );
        for _ in 0..100 {
            svg.push_str("<rect width='1' height='1' fill='black'/>");
        }
        svg.push_str("</pattern></defs>");
        for _ in 0..n {
            svg.push_str("<rect class='u' width='100' height='100'/>");
        }
        svg.push_str("</svg>");
        svg
    }

    #[test]
    fn references_from_style_sheets_count_too() {
        // 1000 použití vzoru o 100 prvcích přes pravidlo v `<style>`: 100 000 prvků ke kreslení.
        let error = quick("style", || rasterize(styled_pattern(1000).as_bytes(), 1.0)).unwrap_err();
        assert!(error.0.contains("příliš mnoho prvků"), "{error}");
        // Vzor s tvarem přes `<style>` se odmítne vždy (záměrně přísné, viz `check_expansion`).
        assert!(
            quick("style málo", || rasterize(
                styled_pattern(3).as_bytes(),
                1.0
            ))
            .is_err()
        );
    }

    #[test]
    fn gradients_from_style_sheets_render() {
        // Běžný export: třídy s přechodem v `<style>`, stovky tvarů.
        let mut svg = format!(
            "{HEAD}<style>.a {{ fill: url(#g1) }} .b {{ stroke: url('#g2') }}</style><defs>\
             <linearGradient id='g1'><stop offset='0' stop-color='#00aa00'/>\
             <stop offset='1' stop-color='#000'/></linearGradient>\
             <radialGradient id='g2'><stop offset='0' stop-color='#fff'/></radialGradient></defs>"
        );
        for i in 0..500 {
            svg.push_str(&format!(
                "<rect class='{}' x='{}' y='{}' width='5' height='5'/>",
                if i % 2 == 0 { "a" } else { "b" },
                i % 20 * 5,
                i / 20 * 4
            ));
        }
        svg.push_str("</svg>");
        let image = quick("přechody", || rasterize(svg.as_bytes(), 1.0)).unwrap();
        assert_eq!((image.width, image.height), (100.0, 100.0));
    }

    #[test]
    fn chains_of_styled_patterns_are_refused_quickly() {
        // Vzor p1 obsahuje tvar s třídou, která odkazuje na vzor p2 atd.
        let chain = |n: usize| {
            let mut svg = format!("{HEAD}<style>");
            for i in 0..n {
                svg.push_str(&format!(".c{i} {{ fill: url(#p{}) }} ", i + 1));
            }
            svg.push_str("</style><defs>");
            for i in 1..=n {
                svg.push_str(&format!(
                    "<pattern id='p{i}' width='4' height='4' patternUnits='userSpaceOnUse'>\
                     <rect class='c{i}' width='2' height='2'/></pattern>"
                ));
            }
            svg.push_str("</defs><rect class='c0' width='100' height='100'/></svg>");
            svg
        };
        assert!(quick("řetěz", || rasterize(chain(2).as_bytes(), 1.0)).is_err());
        // Hluboký řetěz: odmítne se bez přetečení zásobníku (test běží na malém zásobníku).
        let deep = chain(255);
        let error = std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(move || quick("hluboký řetěz", || rasterize(deep.as_bytes(), 1.0)))
            .unwrap()
            .join()
            .unwrap()
            .unwrap_err();
        assert!(!error.0.is_empty());
    }

    #[test]
    fn thousands_of_style_references_are_checked_quickly() {
        // Tisíce prvků i tisíce stylových odkazů: kontrola nesmí mít složitost prvky × odkazy.
        let mut svg = HEAD.to_owned();
        svg.push_str("<style>");
        for i in 0..3000 {
            svg.push_str(&format!(".c{i} {{ fill: url(#g{i}) }} "));
        }
        svg.push_str("</style><defs>");
        for i in 0..3000 {
            svg.push_str(&format!("<linearGradient id='g{i}'/>"));
        }
        svg.push_str("</defs>");
        for i in 0..3000 {
            svg.push_str(&format!("<rect class='c{i}' width='1' height='1'/>"));
        }
        svg.push_str("</svg>");
        let start = std::time::Instant::now();
        let error = rasterize(svg.as_bytes(), 1.0).unwrap_err();
        assert!(
            start.elapsed() < std::time::Duration::from_millis(100),
            "{:?}",
            start.elapsed()
        );
        assert!(error.0.contains("ve stylech"), "{error}");
        // Pod limitem cílů, ale s mnoha prvky: projde rychle, nebo se odmítne rychle.
        let mut svg = HEAD.to_owned();
        svg.push_str("<style>");
        for i in 0..200 {
            svg.push_str(&format!(".c{i} {{ fill: url(#g{i}) }} "));
        }
        svg.push_str("</style><defs>");
        for i in 0..200 {
            svg.push_str(&format!("<linearGradient id='g{i}'/>"));
        }
        svg.push_str("</defs>");
        for _ in 0..5000 {
            svg.push_str("<rect class='c1' width='1' height='1'/>");
        }
        svg.push_str("</svg>");
        let start = std::time::Instant::now();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let _ = check_expansion(&doc, &Budget::new());
        assert!(
            start.elapsed() < std::time::Duration::from_millis(100),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn the_step_budget_bounds_the_whole_check() {
        let budget = Budget::new();
        for _ in 0..MAX_STEPS {
            budget.step().unwrap();
        }
        assert!(budget.step().unwrap_err().0.contains("příliš složité"));
    }

    #[test]
    fn the_usvg_tree_check_counts_every_pattern_use_and_text() {
        // Strom z `usvg` bez předběžné kontroly: vzory ve výplni se počítají při každém použití.
        let tree = Tree::from_str(&styled_pattern(1000), &options()).unwrap();
        let error = check_tree(&tree, &Budget::new()).unwrap_err();
        assert!(error.0.contains("příliš mnoho prvků"), "{error}");
        let tree = Tree::from_str(&styled_pattern(3), &options()).unwrap();
        assert!(check_tree(&tree, &Budget::new()).is_ok());
        // Text se počítá i se zploštělými glyfy.
        let mut svg = HEAD.to_owned();
        for _ in 0..200 {
            svg.push_str(
                "<text x='1' y='10' font-size='4'>dlouhý text s mnoha písmeny a glyfy</text>",
            );
        }
        svg.push_str("</svg>");
        let tree = Tree::from_str(&svg, &options()).unwrap();
        let _ = quick("text", || check_tree(&tree, &Budget::new()));
    }

    #[test]
    fn deep_nesting_and_many_filters_are_refused() {
        let depth = MAX_DEPTH + 10;
        let svg = format!(
            "{HEAD}{}{}</svg>",
            "<g>".repeat(depth),
            "</g>".repeat(depth)
        );
        let error = quick("vnoření", || rasterize(svg.as_bytes(), 1.0)).unwrap_err();
        assert!(error.0.contains("hluboko"), "{error}");
        let mut svg = format!(
            "{HEAD}<defs><filter id='f'><feGaussianBlur stdDeviation='50'/></filter></defs>"
        );
        for _ in 0..(MAX_FILTERS + 1) {
            svg.push_str("<rect width='100' height='100' filter='url(#f)'/>");
        }
        svg.push_str("</svg>");
        let error = quick("filtry", || rasterize(svg.as_bytes(), 2.0)).unwrap_err();
        assert!(error.0.contains("filtrů"), "{error}");
    }

    #[test]
    fn extreme_sizes_stay_within_the_pixel_limit() {
        for (w, h) in [
            ("1000000000", "1"),
            ("1", "1000000000"),
            ("0.0001", "0.0001"),
        ] {
            let svg =
                format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"/>"#);
            let image = quick("rozměr", || rasterize(svg.as_bytes(), 2.0)).unwrap();
            assert!(image.pixel_width <= 4096 && image.pixel_height <= 4096);
            assert!(image.pixel_width >= 1 && image.pixel_height >= 1);
        }
        for scale in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            let image = rasterize(SQUARE.as_bytes(), scale).unwrap();
            assert!(
                image.pixel_width <= 4096 && image.pixel_height <= 4096,
                "{scale}"
            );
        }
        // Nulové a záporné rozměry: chyba, ne pád.
        for size in [
            r#"width="0" height="0""#,
            r#"width="-5" height="10""#,
            r#"width="NaN" height="NaN""#,
        ] {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {size}/>"#);
            let _ = quick("nulový rozměr", || rasterize(svg.as_bytes(), 1.0));
        }
    }

    #[test]
    fn empty_broken_and_compressed_files_are_errors() {
        for data in [
            &b""[..],
            b"<svg",
            b"<svg xmlns='http://www.w3.org/2000/svg'><g></svg>",
            b"\xff\xfe<svg/>",
            b"\x1f\x8b\x08\x00",
        ] {
            assert!(quick("poškozené", || rasterize(data, 1.0)).is_err());
        }
    }

    #[test]
    fn the_fixture_logo_renders() {
        let logo = include_bytes!("../../../fixtures/vault/Přílohy/samar.svg");
        let image = rasterize(logo, 1.0).unwrap();
        assert!(image.width > 0.0 && image.height > 0.0);
        assert!(
            image.rgba.chunks(4).any(|px| px[3] > 0),
            "logo není prázdné"
        );
    }

    #[test]
    fn external_files_and_addresses_are_never_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("tajne.png");
        image_png(&png);
        // Absolutní cesta, `file:` i adresa: nic z toho se nenačte, obrázek zůstane průhledný.
        for href in [
            png.to_string_lossy().into_owned(),
            format!("file://{}", png.to_string_lossy()),
            "https://example.com/a.png".to_owned(),
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="{href}"/></svg>"#
            );
            let image = rasterize(svg.as_bytes(), 1.0).unwrap();
            assert!(
                image.rgba.chunks(4).all(|px| px[3] == 0),
                "načetlo se {href}"
            );
        }
        // Vložená data (`data:`) se vykreslí.
        let data = std::fs::read(&png).unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="data:image/png;base64,{}"/></svg>"#,
            base64(&data)
        );
        let image = rasterize(svg.as_bytes(), 1.0).unwrap();
        assert!(image.rgba.chunks(4).any(|px| px[3] > 0));
    }

    /// Neprůhledné PNG 4×4 (červené), zapsané bez knihovny obrázků.
    fn image_png(path: &std::path::Path) {
        let mut pixmap = resvg::tiny_skia::Pixmap::new(4, 4).unwrap();
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        pixmap.save_png(path).unwrap();
    }

    fn base64(data: &[u8]) -> String {
        const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(ABC[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }
}
