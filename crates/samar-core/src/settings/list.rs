//! Seznamové volby po položkách: `[[editor.rule]]`, `[[tasks.status]]` (pole tabulek) nebo
//! `[extensions.název]` (tabulka tabulek).
//!
//! Každá operace změní v souboru jen svou položku; komentáře, pořadí klíčů a klíče, které
//! aplikace nezná, zůstanou. Položka se před zápisem porovná s tím, co volající viděl, takže
//! ruční úprava souboru mezitím se nepřepíše.

use std::path::Path;

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TableLike};

use super::{Value, edit_document, insert_path, lookup};

/// Kde v seznamu položka je.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Pořadí v poli.
    Index(usize),
    /// Klíč v tabulce tabulek.
    Name(String),
}

/// Položka seznamu, jak je v souboru.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub place: Place,
    pub value: toml::Value,
}

/// Změna jedné hodnoty položky; `None` = odebrat klíč.
pub type Change<'a> = (&'a str, Option<Value>);

/// Odebraná položka i s komentáři; [`restore`] ji vrátí na původní místo.
#[derive(Debug, Clone)]
pub struct Removed {
    place: Place,
    item: Item,
}

impl Removed {
    /// Kde položka byla.
    pub fn place(&self) -> &Place {
        &self.place
    }
}

/// Položky volby `key` v tabulce nastavení. `None` = volba v ní není, `Err` = není to seznam.
pub fn entries(table: &toml::Table, key: &str) -> Result<Option<Vec<Entry>>, String> {
    Ok(match lookup(table, key) {
        None => None,
        Some(toml::Value::Array(items)) => Some(
            items
                .iter()
                .enumerate()
                .map(|(index, value)| Entry {
                    place: Place::Index(index),
                    value: value.clone(),
                })
                .collect(),
        ),
        Some(toml::Value::Table(items)) => Some(
            items
                .iter()
                .map(|(name, value)| Entry {
                    place: Place::Name(name.clone()),
                    value: value.clone(),
                })
                .collect(),
        ),
        Some(_) => return Err(format!("„{key}“ v config.toml není seznam.")),
    })
}

/// Změní hodnoty položky `entry`, případně i její název (`rename`, jen v tabulce tabulek).
pub fn update(
    path: &Path,
    key: &str,
    entry: &Entry,
    rename: Option<&str>,
    changes: &[Change<'_>],
) -> Result<(), String> {
    edit_document(path, |document| {
        let list = checked(document, key, entry)?;
        change(item_at(list, &entry.place)?, changes);
        if let (Some(new), Place::Name(old)) = (rename, &entry.place)
            && new != old
        {
            let table = named(list, key)?;
            if table.contains_key(new) {
                return Err(format!("Položka „{new}“ už v seznamu je."));
            }
            if let Some(item) = table.remove(old) {
                table.insert(new, item);
            }
        }
        Ok(())
    })
}

/// Přidá položku na konec seznamu; `name` = její klíč v tabulce tabulek.
pub fn add(
    path: &Path,
    key: &str,
    name: Option<&str>,
    values: &[Change<'_>],
) -> Result<(), String> {
    edit_document(path, |document| {
        let mut table = Table::new();
        change(&mut table, values);
        match name {
            Some(name) => {
                if find(document.as_item_mut(), key).is_none() {
                    let mut empty = Table::new();
                    empty.set_implicit(true);
                    insert_path(document.as_table_mut(), key, Item::Table(empty))?;
                }
                let list = named(existing(document, key)?, key)?;
                if list.contains_key(name) {
                    return Err(format!("Položka „{name}“ už v seznamu je."));
                }
                list.insert(name, Item::Table(table));
                Ok(())
            }
            None => insert_table(document, key, usize::MAX, table),
        }
    })
}

/// Odebere položku. Po poslední zmizí celá volba; s `keep_empty` zůstane prázdné pole, aby ve
/// vaultu nezačal místo něj platit společný seznam.
pub fn remove(path: &Path, key: &str, entry: &Entry, keep_empty: bool) -> Result<Removed, String> {
    let mut removed = None;
    edit_document(path, |document| {
        let list = checked(document, key, entry)?;
        let item = match (&entry.place, &mut *list) {
            (Place::Index(index), Item::ArrayOfTables(tables)) => {
                Item::Table(tables.remove(*index))
            }
            (Place::Index(index), Item::Value(toml_edit::Value::Array(array))) => {
                Item::Value(array.remove(*index))
            }
            (Place::Name(name), list) => named(list, key)?.remove(name).ok_or_else(changed)?,
            _ => return Err(changed()),
        };
        let empty = match &*list {
            Item::ArrayOfTables(tables) => tables.is_empty(),
            Item::Value(toml_edit::Value::Array(array)) => array.is_empty(),
            _ => false,
        };
        if empty {
            if keep_empty {
                insert_path(document.as_table_mut(), key, toml_edit::value(Array::new()))?;
            } else {
                super::remove_path(document.as_table_mut(), key)?;
            }
        }
        removed = Some(Removed {
            place: entry.place.clone(),
            item,
        });
        Ok(())
    })?;
    removed.ok_or_else(changed)
}

/// Vrátí odebranou položku na její místo (kratší seznam = na konec).
pub fn restore(path: &Path, key: &str, removed: &Removed) -> Result<(), String> {
    edit_document(path, |document| match (&removed.place, &removed.item) {
        (Place::Name(name), item) => {
            if find(document.as_item_mut(), key).is_none() {
                let mut empty = Table::new();
                empty.set_implicit(true);
                insert_path(document.as_table_mut(), key, Item::Table(empty))?;
            }
            let list = named(existing(document, key)?, key)?;
            if list.contains_key(name) {
                return Err(format!("Položka „{name}“ už v seznamu je."));
            }
            list.insert(name, item.clone());
            Ok(())
        }
        (Place::Index(index), Item::Table(table)) => {
            insert_table(document, key, *index, table.clone())
        }
        (Place::Index(index), Item::Value(value)) => {
            if find(document.as_item_mut(), key).is_none() {
                insert_path(document.as_table_mut(), key, toml_edit::value(Array::new()))?;
            }
            match existing(document, key)? {
                Item::Value(toml_edit::Value::Array(array)) => {
                    array.insert_formatted((*index).min(array.len()), value.clone());
                    Ok(())
                }
                Item::ArrayOfTables(tables) => {
                    let table = value.as_inline_table().ok_or_else(changed)?;
                    insert_into(tables, *index, table.clone().into_table());
                    Ok(())
                }
                _ => Err(changed()),
            }
        }
        _ => Err(changed()),
    })
}

/// Prohodí položku `entry` s předchozí (`up`), nebo s následující.
pub fn shift(path: &Path, key: &str, entry: &Entry, up: bool) -> Result<(), String> {
    edit_document(path, |document| {
        let list = checked(document, key, entry)?;
        let Place::Index(index) = entry.place else {
            return Err(changed());
        };
        let first = if up {
            index.checked_sub(1).ok_or_else(changed)?
        } else {
            index
        };
        match list {
            Item::ArrayOfTables(tables) if first + 1 < tables.len() => {
                swap_tables(tables, first);
                Ok(())
            }
            Item::Value(toml_edit::Value::Array(array)) if first + 1 < array.len() => {
                swap_values(array, first);
                Ok(())
            }
            _ => Err(changed()),
        }
    })
}

fn changed() -> String {
    "Seznam se mezitím změnil jinde, zkus to znovu.".to_owned()
}

/// Volba `key` v dokumentu.
fn find<'a>(root: &'a mut Item, key: &str) -> Option<&'a mut Item> {
    key.split('.')
        .try_fold(root, |item, part| item.as_table_like_mut()?.get_mut(part))
}

fn existing<'a>(document: &'a mut DocumentMut, key: &str) -> Result<&'a mut Item, String> {
    find(document.as_item_mut(), key).ok_or_else(changed)
}

/// Volba `key`, pokud v ní je na svém místě položka `entry` beze změny.
fn checked<'a>(
    document: &'a mut DocumentMut,
    key: &str,
    entry: &Entry,
) -> Result<&'a mut Item, String> {
    let now: toml::Table = toml::from_str(&document.to_string()).map_err(|e| e.to_string())?;
    if !entries(&now, key)?.is_some_and(|list| list.contains(entry)) {
        return Err(changed());
    }
    existing(document, key)
}

/// Seznam jako tabulka tabulek.
fn named<'a>(list: &'a mut Item, key: &str) -> Result<&'a mut dyn TableLike, String> {
    list.as_table_like_mut()
        .ok_or_else(|| format!("„{key}“ v config.toml není tabulka."))
}

fn item_at<'a>(list: &'a mut Item, place: &Place) -> Result<&'a mut dyn TableLike, String> {
    match (place, list) {
        (Place::Index(index), Item::ArrayOfTables(tables)) => tables
            .get_mut(*index)
            .map(|table| table as &mut dyn TableLike),
        (Place::Index(index), Item::Value(toml_edit::Value::Array(array))) => array
            .get_mut(*index)
            .and_then(toml_edit::Value::as_inline_table_mut)
            .map(|table| table as &mut dyn TableLike),
        (Place::Name(name), list) => list
            .as_table_like_mut()
            .and_then(|table| table.get_mut(name))
            .and_then(Item::as_table_like_mut),
        _ => None,
    }
    .ok_or_else(changed)
}

/// Zapíše změny do položky; hodnotě, která v ní už je, zůstane komentář na řádku.
fn change(table: &mut dyn TableLike, changes: &[Change<'_>]) {
    for (key, value) in changes {
        let Some(value) = value else {
            table.remove(key);
            continue;
        };
        let mut new = value.to_toml();
        match table.get_mut(key) {
            Some(item) => {
                if let Some(old) = item.as_value() {
                    *new.decor_mut() = old.decor().clone();
                }
                *item = Item::Value(new);
            }
            None => {
                table.insert(key, Item::Value(new));
            }
        }
    }
}

/// Vloží tabulku do pole na místo `index` (nejdál na konec). Prázdné pole na řádku se změní na
/// pole tabulek, jinak si zápis pole nechá tvar.
fn insert_table(
    document: &mut DocumentMut,
    key: &str,
    index: usize,
    table: Table,
) -> Result<(), String> {
    match find(document.as_item_mut(), key) {
        Some(Item::ArrayOfTables(tables)) => {
            insert_into(tables, index, table);
            Ok(())
        }
        Some(Item::Value(toml_edit::Value::Array(array))) if !array.is_empty() => {
            let index = index.min(array.len());
            array.insert(index, table.into_inline_table());
            Ok(())
        }
        Some(Item::Value(toml_edit::Value::Array(_))) | None => {
            let mut tables = ArrayOfTables::new();
            tables.push(table);
            super::remove_path(document.as_table_mut(), key)?;
            insert_path(document.as_table_mut(), key, Item::ArrayOfTables(tables))
        }
        Some(_) => Err(format!("„{key}“ v config.toml není seznam.")),
    }
}

fn insert_into(tables: &mut ArrayOfTables, index: usize, table: Table) {
    if index < tables.len() {
        tables.insert(index, table);
    } else {
        tables.push(table);
    }
}

/// Prohodí tabulky `first` a `first + 1`. Místo v souboru a prázdné řádky před tabulkou patří
/// pořadí, komentáře nad tabulkou jdou s ní.
fn swap_tables(tables: &mut ArrayOfTables, first: usize) {
    let mut order: Vec<Table> = tables.iter().cloned().collect();
    let (Some(a), Some(b)) = (order.get(first), order.get(first + 1)) else {
        return;
    };
    let slot = |table: &Table| {
        let prefix = prefix(table);
        let blank = prefix.len() - prefix.trim_start_matches(['\n', '\r']).len();
        (table.position(), prefix[..blank].to_owned())
    };
    let slots = [slot(a), slot(b)];
    order.swap(first, first + 1);
    for (table, (position, blank)) in order.iter_mut().skip(first).zip(slots) {
        // Vnořené tabulky se vypíšou hned za svou položkou.
        loosen(table);
        table.set_position(position);
        let comment = prefix(table).trim_start_matches(['\n', '\r']).to_owned();
        table.decor_mut().set_prefix(blank + &comment);
    }
    tables.clear();
    for table in order {
        tables.push(table);
    }
}

/// Mezery a komentáře nad hlavičkou tabulky; nová tabulka má před sebou prázdný řádek.
fn prefix(table: &Table) -> String {
    match table.decor().prefix() {
        Some(raw) => raw.as_str().unwrap_or_default().to_owned(),
        None => "\n".to_owned(),
    }
}

/// Zruší pevná místa vnořených tabulek v souboru.
fn loosen(table: &mut Table) {
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(inner) => {
                inner.set_position(None);
                loosen(inner);
            }
            Item::ArrayOfTables(inner) => {
                for table in inner.iter_mut() {
                    table.set_position(None);
                    loosen(table);
                }
            }
            _ => {}
        }
    }
}

/// Prohodí hodnoty `first` a `first + 1` pole na řádku. Mezery patří pořadí, komentáře položce.
fn swap_values(array: &mut Array, first: usize) {
    let (Some(a), Some(b)) = (array.get(first).cloned(), array.get(first + 1).cloned()) else {
        return;
    };
    let commented = [&a, &b].into_iter().any(|value| {
        [value.decor().prefix(), value.decor().suffix()]
            .into_iter()
            .flatten()
            .any(|raw| raw.as_str().is_some_and(|text| text.contains('#')))
    });
    let (mut upper, mut lower) = (b.clone(), a.clone());
    if !commented {
        *upper.decor_mut() = a.decor().clone();
        *lower.decor_mut() = b.decor().clone();
    }
    array.replace_formatted(first, upper);
    array.replace_formatted(first + 1, lower);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    const RULES: &str = "# nahoře\nhomepage = \"a\"\n\n[editor]\nwrap = true\n\n# první\n[[editor.rule]]\nfolder = \"A\" # složka\nmode = \"reading\"\nmoje = 1\n\n# druhé\n[[editor.rule]]\npattern = \"*.md\"\nmode = \"source\"\n\n[tasks]\ndone-date = true # konec\n";

    fn file(text: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, text).unwrap();
        (dir, path)
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    fn list(path: &Path, key: &str) -> Vec<Entry> {
        let table = super::super::read_table(path).unwrap();
        entries(&table, key).unwrap().unwrap_or_default()
    }

    fn text(value: &str) -> Option<Value> {
        Some(Value::Text(value.to_owned()))
    }

    #[test]
    fn one_value_changes_and_the_rest_of_the_file_stays() {
        let (_dir, path) = file(RULES);
        let rules = list(&path, "editor.rule");
        let changes = [("folder", text("B")), ("pattern", text("x/*"))];
        update(&path, "editor.rule", &rules[0], None, &changes).unwrap();
        assert_eq!(
            read(&path),
            RULES.replace(
                "\"A\" # složka\nmode = \"reading\"\nmoje = 1\n",
                "\"B\" # složka\nmode = \"reading\"\nmoje = 1\npattern = \"x/*\"\n"
            )
        );
        let now = list(&path, "editor.rule");
        update(&path, "editor.rule", &now[0], None, &[("pattern", None)]).unwrap();
        assert_eq!(read(&path), RULES.replace("\"A\"", "\"B\""));
        // Položka, kterou volající viděl jinak, se nepřepíše.
        assert!(update(&path, "editor.rule", &rules[0], None, &changes).is_err());
        assert!(remove(&path, "editor.rule", &rules[0], false).is_err());
        assert!(shift(&path, "editor.rule", &rules[0], false).is_err());
    }

    #[test]
    fn a_removed_item_returns_exactly_where_it_was() {
        for index in 0..2 {
            let (_dir, path) = file(RULES);
            let rules = list(&path, "editor.rule");
            let removed = remove(&path, "editor.rule", &rules[index], false).unwrap();
            assert_eq!(list(&path, "editor.rule").len(), 1);
            restore(&path, "editor.rule", &removed).unwrap();
            assert_eq!(read(&path), RULES);
        }
    }

    #[test]
    fn the_last_item_removes_the_list_or_leaves_it_empty() {
        let source = "[tasks]\ndone-date = true\n\n# můj\n[[tasks.status]]\nsymbol = \"/\"\n";
        let (_dir, path) = file(source);
        let first = list(&path, "tasks.status").remove(0);
        let removed = remove(&path, "tasks.status", &first, false).unwrap();
        assert_eq!(read(&path), "[tasks]\ndone-date = true\n");
        restore(&path, "tasks.status", &removed).unwrap();
        assert_eq!(read(&path), source);
        let removed = remove(&path, "tasks.status", &first, true).unwrap();
        assert_eq!(read(&path), "[tasks]\ndone-date = true\nstatus = []\n");
        let table = super::super::read_table(&path).unwrap();
        assert_eq!(entries(&table, "tasks.status").unwrap(), Some(Vec::new()));
        restore(&path, "tasks.status", &removed).unwrap();
        assert_eq!(read(&path), source);
    }

    #[test]
    fn neighbours_swap_with_their_comments_and_nested_tables() {
        let (_dir, path) = file(RULES);
        let rules = list(&path, "editor.rule");
        shift(&path, "editor.rule", &rules[0], false).unwrap();
        let swapped = read(&path);
        let at = |what: &str| swapped.find(what).unwrap();
        assert!(at("# druhé") < at("*.md") && at("*.md") < at("# první"));
        assert!(at("moje = 1") < at("[tasks]") && at("wrap") < at("# druhé"));
        let rules = list(&path, "editor.rule");
        shift(&path, "editor.rule", &rules[1], true).unwrap();
        assert_eq!(read(&path), RULES);
        assert!(shift(&path, "editor.rule", &rules[0], true).is_err());

        let nested = "[[a.b]]\nx = 1\n[a.b.sub]\ny = 1\n\n[[a.b]]\nx = 2\n[a.b.sub]\ny = 2\n";
        let (_dir, path) = file(nested);
        let before = list(&path, "a.b");
        shift(&path, "a.b", &before[1], true).unwrap();
        let after = list(&path, "a.b");
        assert_eq!(
            (&after[0].value, &after[1].value),
            (&before[1].value, &before[0].value)
        );
        assert!(read(&path).starts_with("[[a.b]]"), "{}", read(&path));
    }

    #[test]
    fn items_are_added_to_every_way_of_writing_a_list() {
        let new = [("symbol", text("/")), ("name", None)];
        for (source, expected) in [
            ("", "[[tasks.status]]\nsymbol = \"/\"\n"),
            (
                "[tasks]\nstatus = []\n",
                "[tasks]\n\n[[tasks.status]]\nsymbol = \"/\"\n",
            ),
            (
                "[tasks]\nstatus = [{ symbol = \"-\" }]\n",
                "[tasks]\nstatus = [{ symbol = \"-\" }, { symbol = \"/\" }]\n",
            ),
            (
                "[[tasks.status]]\nsymbol = \"-\"\n\n[z]\na = 1\n",
                "[[tasks.status]]\nsymbol = \"-\"\n\n[[tasks.status]]\nsymbol = \"/\"\n\n[z]\na = 1\n",
            ),
        ] {
            let (_dir, path) = file(source);
            add(&path, "tasks.status", None, &new).unwrap();
            assert_eq!(read(&path), expected);
        }
    }

    #[test]
    fn a_list_on_one_line_keeps_its_shape() {
        let source = "[tasks]\nstatus = [{ symbol = \"/\", x = 1 }, { symbol = \"-\" }]\n";
        let (_dir, path) = file(source);
        let items = list(&path, "tasks.status");
        shift(&path, "tasks.status", &items[0], false).unwrap();
        assert_eq!(
            read(&path),
            "[tasks]\nstatus = [{ symbol = \"-\" }, { symbol = \"/\", x = 1 }]\n"
        );
        let items = list(&path, "tasks.status");
        let change = [("symbol", text("!"))];
        update(&path, "tasks.status", &items[1], None, &change).unwrap();
        assert!(read(&path).contains("{ symbol = \"!\", x = 1 }"));
        let before = read(&path);
        let items = list(&path, "tasks.status");
        let removed = remove(&path, "tasks.status", &items[1], false).unwrap();
        restore(&path, "tasks.status", &removed).unwrap();
        assert_eq!(read(&path), before);
    }

    #[test]
    fn named_items_are_added_renamed_removed_and_returned() {
        let key = "extensions";
        let (_dir, path) = file("a = 1\n");
        let on = |value| Some(Value::Bool(value));
        add(&path, key, Some("slova"), &[("read", on(true))]).unwrap();
        assert_eq!(read(&path), "a = 1\n\n[extensions.slova]\nread = true\n");
        assert!(add(&path, key, Some("slova"), &[]).is_err());
        add(&path, key, Some("mapy"), &[("enabled", on(false))]).unwrap();
        let find = |name: &str| {
            let place = Place::Name(name.to_owned());
            list(&path, key).into_iter().find(|e| e.place == place)
        };
        let slova = find("slova").unwrap();
        assert!(update(&path, key, &slova, Some("mapy"), &[]).is_err());
        update(
            &path,
            key,
            &slova,
            Some("nová slova"),
            &[("write", on(true))],
        )
        .unwrap();
        assert!(read(&path).contains("[extensions.\"nová slova\"]\nread = true\nwrite = true\n"));
        let before = read(&path);
        for name in ["nová slova", "mapy"] {
            let entry = find(name).unwrap();
            let removed = remove(&path, key, &entry, false).unwrap();
            assert!(find(name).is_none());
            restore(&path, key, &removed).unwrap();
            assert_eq!(find(name), Some(entry));
        }
        assert_eq!(read(&path), before);
    }

    #[test]
    fn a_value_that_is_not_a_list_is_reported_and_kept() {
        let (_dir, path) = file("[tasks]\nstatus = \"x\"\n");
        let table = super::super::read_table(&path).unwrap();
        assert!(entries(&table, "tasks.status").is_err());
        assert!(add(&path, "tasks.status", None, &[]).is_err());
        assert_eq!(read(&path), "[tasks]\nstatus = \"x\"\n");
    }
}
