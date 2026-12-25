//! Tabulka: šířky sloupců podle obsahu, řádky přes stránky s opakovaným záhlavím.

use parley::Alignment;

use super::flow::{Area, Flow, Kind, SLACK};
use super::text::{Item, LEADING, Look, Text};
use super::tree::{Cell, Inline, Table};

/// Vnitřní okraj buňky vedle textu a nad ním; vzdálenost od písmen je na všech stranách stejná.
const INSET: f32 = 5.0;
const INSET_Y: f32 = INSET - SLACK;
const BORDER: (f32, [u8; 3]) = (0.5, [160, 160, 160]);
/// Zmenšení písma tabulky, která by se jinak na šířku nevešla.
const SCALES: [f32; 5] = [1.0, 0.9, 0.8, 0.7, 0.6];
/// Obrázek v buňce se smí zúžit až sem, aby zbylo místo na text vedle.
const MIN_IMAGE: f32 = 40.0;

/// Společné míry celé tabulky.
struct Grid {
    x: f32,
    /// Šířky obsahu sloupců bez okrajů.
    widths: Vec<f32>,
    align: Vec<Alignment>,
    inset: f32,
    size: f32,
}

/// Řádek s vysázenými buňkami; prázdná buňka je `None`.
struct Row {
    cells: Vec<Option<Text>>,
    height: f32,
}

impl Row {
    /// Výška od daných řádků buněk do konce.
    fn height_from(&self, from: &[usize]) -> f32 {
        let heights = self.cells.iter().zip(from).filter_map(|(cell, from)| {
            let cell = cell.as_ref()?;
            Some(cell.height_from(*from))
        });
        heights.fold(0.0, f32::max)
    }
}

impl Flow<'_> {
    pub(super) fn table(&mut self, table: &Table, area: Area) {
        let columns = table.head.len().max(table.align.len()).max(1);
        // Tabulka s desítkami sloupců by na okraje buněk spotřebovala celou šířku.
        let inset = INSET.min(area.width / (4.0 * columns as f32));
        let available = area.width - 2.0 * inset * columns as f32;
        let (min, max) = self.measure(table, columns, area.size, available);
        let total: f32 = min.iter().sum();
        let scale = SCALES
            .into_iter()
            .find(|scale| total * scale <= available)
            .unwrap_or(SCALES[SCALES.len() - 1]);
        let scaled = |widths: &[f32]| widths.iter().map(|width| width * scale).collect();
        let grid = Grid {
            x: area.x,
            widths: column_widths(scaled(&min), scaled(&max), available),
            align: (0..columns)
                .map(|column| match table.align.get(column) {
                    Some(pulldown_cmark::Alignment::Center) => Alignment::Center,
                    Some(pulldown_cmark::Alignment::Right) => Alignment::Right,
                    _ => Alignment::Left,
                })
                .collect(),
            inset,
            size: area.size * scale,
        };
        let node = self.node(Kind::Table, area.node);
        let head = self.row(&table.head, &grid);
        let first = table.rows.first().map(|row| self.row(row, &grid).height);
        self.ensure(head.height + first.unwrap_or(0.0));
        self.place_row(&head, None, &grid, Some((node, Kind::HeadCell)));
        for cells in &table.rows {
            let row = self.row(cells, &grid);
            self.place_row(&row, Some(&head), &grid, Some((node, Kind::Cell)));
        }
    }

    /// Nejmenší a přirozená šířka obsahu sloupců.
    fn measure(
        &mut self,
        table: &Table,
        columns: usize,
        size: f32,
        available: f32,
    ) -> (Vec<f32>, Vec<f32>) {
        let (mut min, mut max) = (vec![0.0f32; columns], vec![0.0f32; columns]);
        let pictures = &self.note.pictures;
        for row in std::iter::once(&table.head).chain(&table.rows) {
            for (column, cell) in row.iter().enumerate().take(columns) {
                if cell.is_empty() {
                    continue;
                }
                let look = Look::plain(size);
                let text = self.type_.text(cell, pictures, look, None, available);
                let (narrow, wide) = text.content_widths();
                let narrow = if cell.iter().any(|i| matches!(i, Inline::Image { .. })) {
                    let text = self.type_.text(cell, pictures, look, None, MIN_IMAGE);
                    text.content_widths().0
                } else {
                    narrow
                };
                // Rezerva na zaokrouhlení, jinak by se přesně široký text zalomil.
                min[column] = min[column].max(narrow + 0.1);
                max[column] = max[column].max(wide + 0.1);
            }
        }
        (min, max)
    }

    fn row(&mut self, cells: &[Cell], grid: &Grid) -> Row {
        let cells: Vec<Option<Text>> = (0..grid.widths.len())
            .map(|column| {
                let cell = cells.get(column).filter(|cell| !cell.is_empty())?;
                let look = Look {
                    align: grid.align[column],
                    ..Look::plain(grid.size)
                };
                Some(self.typeset(cell, look, grid.widths[column]))
            })
            .collect();
        let mut row = Row { cells, height: 0.0 };
        let content = row.height_from(&vec![0; grid.widths.len()]);
        row.height = content.max(grid.size * LEADING) + 2.0 * INSET_Y;
        row
    }

    /// Umístí řádek; když se na stránku nevejde, přejde na další i se záhlavím `head`. Řádek
    /// vyšší než stránka se rozdělí. `tag` je uzel tabulky a druh buňky, bez něj je řádek jen
    /// opakované záhlaví.
    fn place_row(
        &mut self,
        row: &Row,
        head: Option<&Row>,
        grid: &Grid,
        tag: Option<(usize, Kind)>,
    ) {
        let columns = grid.widths.len();
        let nodes: Vec<Option<usize>> = match tag {
            Some((table, kind)) => {
                let row = self.node(Kind::Row, Some(table));
                (0..columns)
                    .map(|_| Some(self.node(kind.clone(), Some(row))))
                    .collect()
            }
            None => vec![None; columns],
        };
        // Záhlaví přes půl stránky by nenechalo místo na obsah, neopakuje se.
        let head = head.filter(|head| head.height < self.capacity() / 2.0);
        let capacity = self.capacity() - head.map_or(0.0, |head| head.height) + 0.01;
        let mut fresh = !self.placed;
        let mut next = vec![0usize; columns];
        loop {
            let whole = if next.iter().all(|line| *line == 0) {
                row.height
            } else {
                row.height_from(&next) + 2.0 * INSET_Y
            };
            let available = self.bottom - self.y + 0.01;
            let fits = whole <= available;
            if !fits && !fresh && whole <= capacity {
                self.break_row(head, grid);
                fresh = true;
                continue;
            }
            let mut end = next.clone();
            let mut used = 0.0f32;
            for (column, cell) in row.cells.iter().enumerate() {
                let Some(cell) = cell else { continue };
                let mut height = 0.0;
                while end[column] < cell.len() {
                    let line = cell.line_height(end[column]);
                    if !fits && height + line + 2.0 * INSET_Y > available {
                        break;
                    }
                    height += line;
                    end[column] += 1;
                }
                used = used.max(height);
            }
            if end == next && !fits {
                if !fresh {
                    self.break_row(head, grid);
                    fresh = true;
                    continue;
                }
                // Ani na prázdné stránce se nevejde řádek textu: vloží se i s přesahem.
                for (column, cell) in row.cells.iter().enumerate() {
                    if let Some(cell) = cell.as_ref().filter(|cell| next[column] < cell.len()) {
                        used = used.max(cell.line_height(next[column]));
                        end[column] += 1;
                    }
                }
            }
            let height = if fits { whole } else { used + 2.0 * INSET_Y };
            self.row_part(row, &next, &end, height, grid, &nodes);
            next = end;
            let done = row
                .cells
                .iter()
                .zip(&next)
                .all(|(cell, next)| cell.as_ref().is_none_or(|cell| *next >= cell.len()));
            if done {
                break;
            }
            self.break_row(head, grid);
            fresh = true;
        }
    }

    fn break_row(&mut self, head: Option<&Row>, grid: &Grid) {
        self.new_page();
        if let Some(head) = head {
            let columns = grid.widths.len();
            let end: Vec<usize> = head
                .cells
                .iter()
                .map(|cell| cell.as_ref().map_or(0, Text::len))
                .collect();
            self.row_part(
                head,
                &vec![0; columns],
                &end,
                head.height,
                grid,
                &vec![None; columns],
            );
        }
    }

    /// Nakreslí řádky buněk `from..to` a rámečky o výšce `height`.
    fn row_part(
        &mut self,
        row: &Row,
        from: &[usize],
        to: &[usize],
        height: f32,
        grid: &Grid,
        nodes: &[Option<usize>],
    ) {
        let mut x = grid.x;
        for (column, cell) in row.cells.iter().enumerate() {
            let width = grid.widths[column] + 2.0 * grid.inset;
            let frame = Item::Rect {
                x,
                y: self.y,
                width,
                height,
                radius: 0.0,
                fill: None,
                stroke: Some(BORDER),
            };
            self.place(frame, None);
            if let Some(cell) = cell {
                let mut y = self.y + INSET_Y;
                for index in from[column]..to[column] {
                    if let Some(line) = cell.line(index) {
                        let height = line.height;
                        self.place_line(line, x + grid.inset, y, nodes[column]);
                        y += height;
                    }
                }
            }
            x += width;
        }
        self.y += height;
        self.placed = true;
    }
}

/// Rozdělí šířku mezi sloupce. Co se vejde, dostane přirozenou šířku; jinak se úzké sloupce
/// nechají a zbytek se rozdělí rovným dílem mezi široké, nejméně však na nejdelší slovo.
fn column_widths(min: Vec<f32>, max: Vec<f32>, available: f32) -> Vec<f32> {
    if max.iter().sum::<f32>() <= available {
        return max;
    }
    let mut widths = max.clone();
    let mut open: Vec<usize> = (0..max.len()).collect();
    let mut left = available;
    let share = loop {
        let share = left / open.len().max(1) as f32;
        let count = open.len();
        open.retain(|column| {
            let keep = max[*column] > share;
            if !keep {
                left -= max[*column];
            }
            keep
        });
        if open.len() == count || open.is_empty() {
            break share;
        }
    };
    for column in open {
        widths[column] = share;
    }
    let least: f32 = min.iter().sum();
    let broken = widths.iter().zip(&min).any(|(width, min)| width < min);
    if broken && least <= available {
        // Rovný díl by rozdělil slovo: každý sloupec má nejdelší slovo a zbytek podle obsahu.
        let extra: f32 = max.iter().zip(&min).map(|(max, min)| max - min).sum();
        let ratio = (available - least) / extra.max(0.1);
        return min
            .iter()
            .zip(&max)
            .map(|(min, max)| min + (max - min) * ratio)
            .collect();
    }
    widths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_columns_share_what_the_narrow_ones_leave() {
        let widths = |min: &[f32], max: &[f32]| column_widths(min.to_vec(), max.to_vec(), 100.0);
        assert_eq!(widths(&[5.0, 5.0], &[30.0, 40.0]), [30.0, 40.0]);
        assert_eq!(widths(&[5.0; 3], &[20.0, 300.0, 90.0]), [20.0, 40.0, 40.0]);
        // Dlouhé slovo dostane víc než rovný díl.
        let words = widths(&[70.0, 5.0], &[200.0, 200.0]);
        assert!(words[0] >= 70.0 && (words[0] + words[1] - 100.0).abs() < 0.01);
        // Když se nevejdou ani slova, zůstane rovný díl a slova se rozdělí.
        assert_eq!(widths(&[90.0, 90.0], &[90.0, 90.0]), [50.0, 50.0]);
    }
}
