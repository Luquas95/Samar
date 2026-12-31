//! Synchronizace úkolů z poznámek s kolekcí na serveru. Úkol s termínem má na serveru položku
//! `VTODO`; vazba (`UID`, cesta položky, `ETag`, soubor a poslední společný stav polí) je ve
//! stavovém souboru `.samar/caldav-state.json`, takže řádky v poznámkách zůstávají čisté.
//!
//! Změny se slučují po polích proti poslednímu společnému stavu. Když se stejné pole změnilo
//! na obou stranách, platí novější změna. Mazání v obou směrech hlídá pojistka.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use samar_md::{Recurrence, TaskFields, TaskStatuses, ToggleOptions, set_task_status};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::client::{Calendar, Condition, Outcome};
use super::ical::Todo;
use super::item::{Item, State as TaskState};
use crate::engine::{safe_local, write_atomic};

const STATE_FILE: &str = ".samar/caldav-state.json";
/// Kolik smazání projde bez potvrzení.
const UNCONFIRMED_DELETES: usize = 3;
/// Největší poznámka, ve které se úkoly hledají.
const MAX_NOTE: u64 = 8 * 1024 * 1024;

/// Nastavení jednoho běhu.
pub struct Options<'a> {
    pub statuses: TaskStatuses,
    /// Dnešní datum a chování při dokončení (datum `✅`, nová instance opakovaného úkolu).
    pub toggle: ToggleOptions,
    /// Čas běhu v sekundách od roku 1970 (UTC).
    pub now: u64,
    /// Mazání, která uživatel potvrdil: cesty položek z [`Report::held_deletes`] minulého
    /// běhu. Potvrzení platí jen pro ně; jiná mazání pojistka posoudí znovu.
    pub confirmed_deletes: &'a [String],
    /// Jen spočítat, co by se stalo; nic nezapsat.
    pub dry_run: bool,
    /// Poznámka (cesta ve vaultu) pro úkol, který vznikl ve službě. Volající ji případně
    /// založí; úkol se připíše na její konec.
    pub place: &'a dyn Fn(&Item) -> Result<String, String>,
    /// Zavolá se s cestou poznámky před přepsáním řádku, jehož místní změna prohrála konflikt,
    /// aby si volající uložil dosavadní verzi do historie.
    pub keep: &'a dyn Fn(&str),
}

impl std::fmt::Debug for Options<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("now", &self.now)
            .field("confirmed_deletes", &self.confirmed_deletes.len())
            .field("dry_run", &self.dry_run)
            .finish_non_exhaustive()
    }
}

/// Mazání, které čeká na potvrzení: co a kde by zmizelo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// Název úkolu.
    pub summary: String,
    /// Které pole se změnilo na obou stranách (česky: „termín“, „název“…).
    pub field: &'static str,
    /// Hodnota, která zůstala, a hodnota, která se zahodila (prázdná = pole bez hodnoty).
    pub kept: String,
    pub dropped: String,
    /// Zůstala hodnota z poznámky (`true`), nebo z kalendáře (`false`).
    pub note_won: bool,
}

/// Mazání, které čeká na potvrzení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldDelete {
    /// Cesta položky na serveru; tou se mazání potvrzuje ([`Options::confirmed_deletes`]).
    pub href: String,
    /// Název úkolu při poslední synchronizaci.
    pub summary: String,
    /// `true` = úkol se označí jako zrušený v poznámce, `false` = položka se smaže v kalendáři.
    pub local: bool,
}

/// Co běh udělal (při `dry_run` co by udělal).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// Nové položky na serveru.
    pub uploaded: usize,
    /// Změněné položky na serveru.
    pub changed_remote: usize,
    pub deleted_remote: usize,
    /// Nové úkoly v poznámkách.
    pub added_local: usize,
    /// Změněné řádky v poznámkách.
    pub changed_local: usize,
    /// Úkoly označené jako zrušené, protože je někdo ve službě smazal.
    pub cancelled_local: usize,
    /// Pole změněná na obou stranách.
    pub conflicts: Vec<Conflict>,
    /// Mazání, která čekají na potvrzení.
    pub held_deletes: Vec<HeldDelete>,
    /// Co se tentokrát nepodařilo a proč.
    pub errors: Vec<String>,
}

impl Report {
    /// Běh nic nezměnil a nic nečeká.
    pub fn is_quiet(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Link {
    uid: String,
    href: String,
    etag: String,
    file: String,
    line: usize,
    base: Item,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    remote: String,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    links: Vec<Link>,
    /// Položky, jejichž mazání už jednou čekalo na potvrzení. Čekají dál, i když jich
    /// ubude pod práh pojistky: bez souhlasu se neprovede ani zbytek.
    #[serde(default)]
    held: Vec<String>,
    /// Čekající změny jen ruší úkoly v poznámkách (ve službě se nic nemaže); pro text po
    /// spuštění aplikace, než proběhne další běh.
    #[serde(default)]
    held_cancels: bool,
}

/// Úkol nalezený v poznámce.
#[derive(Debug, Clone)]
struct Local {
    file: String,
    line: usize,
    text: String,
    item: Item,
    taken: bool,
}

/// Čas `RRRRMMDDTHHMMSSZ` ze sekund od roku 1970.
fn stamp(now: u64) -> String {
    let days = now / 86_400;
    let rest = now % 86_400;
    // Převod počtu dní na datum (algoritmus „civil from days“).
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// Sekundy od roku 1970 z času `RRRRMMDDTHHMMSS` (pásmo se nebere v úvahu; rozdíl několika
/// hodin u rozhodování „co je novější“ nevadí).
fn seconds(value: &str) -> Option<u64> {
    let digits = |range: std::ops::Range<usize>| value.get(range)?.parse::<u64>().ok();
    let (year, month, day) = (digits(0..4)?, digits(4..6)?, digits(6..8)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return None;
    }
    let time = match value.as_bytes().get(8) {
        Some(b'T') => digits(9..11)? * 3_600 + digits(11..13)? * 60 + digits(13..15)?,
        _ => 0,
    };
    let y = if month <= 2 { year - 1 } else { year };
    let era = y / 400;
    let yoe = y % 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe)
        .checked_sub(719_468)
        .map(|d| d * 86_400 + time)
}

fn load(root: &Path, remote: &str) -> State {
    let state: State = fs::read(root.join(STATE_FILE))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    // Jiná kolekce: vazby na položky té staré neplatí.
    if state.remote == remote {
        state
    } else {
        State {
            remote: remote.to_owned(),
            ..State::default()
        }
    }
}

/// Co o minulých bězích říká stavový soubor vaultu: kdy se naposledy zapsal a kolik mazání
/// v něm čeká na potvrzení a jestli jen ruší úkoly v poznámkách. `None` = vault se ještě
/// nesynchronizoval.
pub fn earlier(root: &Path) -> Option<(std::time::SystemTime, usize, bool)> {
    let path = root.join(STATE_FILE);
    let at = fs::metadata(&path).ok()?.modified().ok()?;
    let state: State = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    Some((at, state.held.len(), state.held_cancels))
}

/// Ještě se vault s kolekcí `remote` ([`Calendar::id`]) nesynchronizoval? Stav chybí, nejde
/// přečíst, nebo patří jiné kolekci. První běh má volající nejdřív ukázat jako plán.
pub fn is_first_run(root: &Path, remote: &str) -> bool {
    let known = fs::read(root.join(STATE_FILE))
        .ok()
        .and_then(|data| serde_json::from_slice::<State>(&data).ok())
        .map(|state| state.remote);
    known.as_deref() != Some(remote)
}

fn save(root: &Path, state: &State) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
    write_atomic(&root.join(STATE_FILE), &data)
}

/// Řádky textu bez zakončení.
fn lines_of(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

/// Výsledek čtení poznámek.
#[derive(Default)]
struct Scan {
    tasks: Vec<Local>,
    /// Poznámky a složky (s `/` na konci), které nejde přečíst. Úkoly z nich se nesmí brát jako
    /// smazané.
    unreadable: Vec<String>,
}

impl Scan {
    fn excludes(&self, file: &str) -> bool {
        self.unreadable
            .iter()
            // `/` je kořen vaultu: nepřečetlo se nic.
            .any(|u| u == "/" || file == u || (u.ends_with('/') && file.starts_with(u.as_str())))
    }
}

fn scan(
    dir: &Path,
    prefix: &str,
    linked: &BTreeSet<&str>,
    statuses: &TaskStatuses,
    out: &mut Scan,
) {
    // Složka, kterou nejde přečíst celou, se bere jako nepřečtená: bez toho by úkoly z ní
    // vypadaly jako smazané a smazaly by se i ve službě.
    let listing: Result<Vec<_>, _> = fs::read_dir(dir).and_then(Iterator::collect);
    let Ok(mut entries) = listing else {
        out.unreadable.push(format!("{prefix}/"));
        return;
    };
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let relative = match prefix {
            "" => name.clone(),
            _ => format!("{prefix}/{name}"),
        };
        let Ok(kind) = entry.file_type() else {
            out.unreadable.push(relative);
            continue;
        };
        if kind.is_dir() {
            scan(&entry.path(), &relative, linked, statuses, out);
        } else if kind.is_file() && name.to_lowercase().ends_with(".md") {
            if entry.metadata().is_ok_and(|m| m.len() > MAX_NOTE) {
                out.unreadable.push(relative);
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                out.unreadable.push(relative);
                continue;
            };
            // Bez termínu a bez vazby v poznámce není co synchronizovat.
            if !text.contains('📅') && !linked.contains(relative.as_str()) {
                continue;
            }
            let lines = lines_of(&text);
            for task in samar_md::parse(&text).tasks {
                let Some(line) = lines.get(task.line) else {
                    continue;
                };
                let Some((_, fields)) = TaskFields::from_line(line) else {
                    continue;
                };
                out.tasks.push(Local {
                    file: relative.clone(),
                    line: task.line,
                    text: (*line).to_owned(),
                    item: Item::from_fields(&fields, statuses),
                    taken: false,
                });
            }
        }
    }
}

fn open(item: &Item) -> bool {
    matches!(item.state, TaskState::Open | TaskState::InProgress)
}

/// Najde k vazbám úkoly v poznámkách: nejdřív beze změny, pak se stejným názvem, pak
/// přesunuté do jiné poznámky a nakonec přejmenovaný řádek ve stejné poznámce (stejný termín).
/// Vazba, jejíž smazání čeká na potvrzení (`held`), se neodhaduje: nový úkol v poznámce by
/// jinak položku ve službě přepsal bez souhlasu.
fn match_links(links: &[Link], locals: &mut [Local], held: &[String]) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = vec![None; links.len()];
    type Rule = fn(&Link, &Local) -> bool;
    let rules: [Rule; 5] = [
        |link, local| local.file == link.file && local.item == link.base,
        |link, local| local.file == link.file && local.item.summary == link.base.summary,
        |link, local| local.item == link.base,
        |link, local| local.item.summary == link.base.summary && open(&local.item),
        |link, local| {
            local.file == link.file
                && open(&local.item)
                && local.item.due.is_some()
                && local.item.due == link.base.due
        },
    ];
    for (pass, rule) in rules.iter().enumerate() {
        for (n, link) in links.iter().enumerate() {
            if found[n].is_some() || (pass == 4 && held.contains(&link.href)) {
                continue;
            }
            let best = locals
                .iter()
                .enumerate()
                .filter(|(_, local)| !local.taken && rule(link, local))
                // Otevřený úkol s termínem má přednost (po dokončení opakovaného úkolu nese
                // vazbu jeho nový výskyt), pak nejbližší řádek.
                .min_by_key(|(_, local)| {
                    (
                        !(open(&local.item) && local.item.due.is_some()),
                        local.file != link.file,
                        local.line.abs_diff(link.line),
                    )
                })
                .map(|(at, _)| at);
            // Poslední pravidlo je odhad: smí jen tehdy, když úkol v poznámce jinak chybí
            // a kandidát nepatří k jiné vazbě se stejným názvem.
            if pass == 4
                && let Some(at) = best
                && links
                    .iter()
                    .any(|other| other.base.summary == locals[at].item.summary)
            {
                continue;
            }
            if let Some(at) = best {
                locals[at].taken = true;
                found[n] = Some(at);
            }
        }
    }
    found
}

/// Hodnota pole pro člověka (v hlášce o konfliktu).
trait Shown {
    fn shown(&self) -> String;
}

impl Shown for String {
    fn shown(&self) -> String {
        self.clone()
    }
}

impl Shown for Option<String> {
    fn shown(&self) -> String {
        self.clone().unwrap_or_default()
    }
}

impl Shown for Option<u8> {
    fn shown(&self) -> String {
        match self {
            Some(1) => "nejvyšší",
            Some(2) => "vysoká",
            Some(3) => "střední",
            Some(4) => "nízká",
            Some(_) => "nejnižší",
            None => "",
        }
        .to_owned()
    }
}

impl Shown for TaskState {
    fn shown(&self) -> String {
        match self {
            TaskState::Open => "otevřený",
            TaskState::InProgress => "rozpracovaný",
            TaskState::Done => "hotový",
            TaskState::Cancelled => "zrušený",
        }
        .to_owned()
    }
}

/// Sloučí pole po jednom. Vrací výsledek, pole změněná na obou stranách a jestli v některém
/// z nich prohrála místní změna.
fn merge(
    base: &Item,
    local: &Item,
    remote: &Item,
    local_newer: bool,
) -> (Item, Vec<Conflict>, bool) {
    let mut conflicts = Vec::new();
    macro_rules! field {
        ($name:ident, $label:literal) => {{
            let remote_changed = remote.$name != base.$name;
            let local_changed = local.$name != base.$name;
            if local.$name == remote.$name || !remote_changed {
                local.$name.clone()
            } else if !local_changed {
                remote.$name.clone()
            } else {
                let (kept, dropped) = if local_newer {
                    (&local.$name, &remote.$name)
                } else {
                    (&remote.$name, &local.$name)
                };
                conflicts.push(Conflict {
                    summary: String::new(),
                    field: $label,
                    kept: kept.shown(),
                    dropped: dropped.shown(),
                    note_won: local_newer,
                });
                kept.clone()
            }
        }};
    }
    let mut merged = Item {
        summary: field!(summary, "název"),
        state: field!(state, "stav"),
        due: field!(due, "termín"),
        start: field!(start, "začátek"),
        scheduled: field!(scheduled, "plánované datum"),
        done: field!(done, "datum dokončení"),
        priority: field!(priority, "priorita"),
        recurrence: field!(recurrence, "opakování"),
    };
    // Datum dokončení patří jen hotovému úkolu.
    if merged.state != TaskState::Done {
        merged.done = None;
    }
    for conflict in &mut conflicts {
        conflict.summary.clone_from(&merged.summary);
    }
    let local_lost = conflicts.iter().any(|c| !c.note_won);
    (merged, conflicts, local_lost)
}

/// Přepíše řádek `old` (hledá se od `line`, nejbližší shodný) textem `new`, který smí mít víc
/// řádků. Vrací číslo prvního řádku nového textu.
fn rewrite(root: &Path, file: &str, line: usize, old: &str, new: &str) -> Result<usize, String> {
    let path = safe_local(root, file, false)?;
    let text = fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = lines_of(&text).into_iter().map(str::to_owned).collect();
    let at = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.as_str() == old)
        .min_by_key(|(n, _)| n.abs_diff(line))
        .map(|(n, _)| n)
        .ok_or_else(|| format!("{file}: úkol se mezitím změnil, zkusí se příště."))?;
    lines.splice(at..=at, new.split('\n').map(str::to_owned));
    write_atomic(&path, lines.join(ending).as_bytes())?;
    Ok(at)
}

/// Připíše řádek na konec poznámky; vrací jeho číslo.
fn append(root: &Path, file: &str, line: &str) -> Result<usize, String> {
    let path = safe_local(root, file, false)?;
    let mut text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("{file}: {error}")),
    };
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push_str(ending);
    }
    let at = lines_of(&text).len().saturating_sub(1);
    text.push_str(line);
    text.push_str(ending);
    write_atomic(&path, text.as_bytes())?;
    Ok(at)
}

fn uid(remote: &str, local: &Local, now: u64, counter: usize) -> String {
    let mut hash = Sha256::new();
    for part in [remote, &local.file, &local.text] {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    hash.update(now.to_le_bytes());
    hash.update(counter.to_le_bytes());
    let digest = hash.finalize();
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("{hex}-samar")
}

/// Co se s vazbou stane.
enum Plan {
    /// Obě strany existují: sloučit.
    Merge(usize),
    /// Ve službě smazáno, v poznámce beze změny: označit jako zrušené.
    CancelLocal(usize),
    /// Ve službě smazáno, v poznámce změněno: nahrát znovu.
    Recreate(usize),
    /// V poznámce smazáno nebo bez termínu, ve službě beze změny: smazat ve službě.
    DeleteRemote,
    /// V poznámce smazáno, ve službě změněno: vrátit do poznámek.
    Restore,
    /// Zmizelo na obou stranách.
    Forget,
    /// Poznámku nejde přečíst nebo položku stáhnout: tentokrát nechat být.
    Skip,
}

struct Run<'a> {
    root: &'a Path,
    calendar: &'a dyn Calendar,
    options: &'a Options<'a>,
    stamp: String,
    report: Report,
}

impl Run<'_> {
    fn fail(&mut self, error: String) {
        if !self.report.errors.contains(&error) {
            self.report.errors.push(error);
        }
    }

    /// Řádek úkolu s poli `item`; `None`, když `text` není úkol.
    fn line_with(&self, text: &str, item: &Item) -> Option<String> {
        let (prefix, mut fields) = TaskFields::from_line(text)?;
        item.apply_to_fields(&mut fields, &self.options.statuses);
        Some(fields.render(&prefix))
    }

    /// Zapíše do poznámky pole `merged`. Dokončení opakovaného úkolu založí další výskyt;
    /// vrací řádek, který dál nese vazbu, a jeho pole.
    fn write_local(&self, local: &Local, merged: &Item) -> Result<(usize, Item), String> {
        let statuses = &self.options.statuses;
        let completes = merged.state == TaskState::Done && local.item.state != TaskState::Done;
        let recurring = merged
            .recurrence
            .as_deref()
            .is_some_and(|rule| Recurrence::parse(rule).is_some());
        if completes && recurring {
            // Nejdřív ostatní pole, potom dokončení stejnou cestou jako klik v aplikaci.
            let mut open_item = merged.clone();
            open_item.state = local.item.state;
            open_item.done = None;
            let edited = self
                .line_with(&local.text, &open_item)
                .ok_or("Řádek není úkol.")?;
            let done = set_task_status(&edited, 'x', statuses, &self.options.toggle)
                .ok_or("Řádek není úkol.")?;
            let at = rewrite(self.root, &local.file, local.line, &local.text, &done)?;
            let next = done.split('\n').enumerate().find_map(|(n, line)| {
                let (_, fields) = TaskFields::from_line(line)?;
                let item = Item::from_fields(&fields, statuses);
                open(&item).then_some((at + n, item))
            });
            return Ok(next.unwrap_or((at, merged.clone())));
        }
        let new = self
            .line_with(&local.text, merged)
            .ok_or("Řádek není úkol.")?;
        let at = rewrite(self.root, &local.file, local.line, &local.text, &new)?;
        let written = TaskFields::from_line(&new)
            .map_or_else(|| merged.clone(), |(_, f)| Item::from_fields(&f, statuses));
        Ok((at, written))
    }

    /// Nahraje položku; vrací nový `ETag` (prázdný, když ho server neposlal a položka se
    /// příště stáhne znovu), nebo `None` při kolizi.
    fn upload(&mut self, href: &str, todo: &Todo, condition: Condition<'_>) -> Option<String> {
        match self.calendar.put(href, &todo.render(), condition) {
            Ok(Outcome::Done(etag)) => Some(etag.unwrap_or_default()),
            Ok(Outcome::Conflict) => None,
            Err(error) => {
                self.fail(error);
                None
            }
        }
    }
}

/// Synchronizuje úkoly ve vaultu `root` s kolekcí `calendar`.
pub fn run(root: &Path, calendar: &dyn Calendar, options: &Options<'_>) -> Result<Report, String> {
    let remote_id = calendar.id();
    let mut state = load(root, &remote_id);
    let mut run = Run {
        root,
        calendar,
        options,
        stamp: stamp(options.now),
        report: Report::default(),
    };

    // 1. Úkoly v poznámkách a jejich vazby.
    let linked: BTreeSet<&str> = state.links.iter().map(|l| l.file.as_str()).collect();
    let mut scanned = Scan::default();
    scan(root, "", &linked, &options.statuses, &mut scanned);
    if scanned.excludes("") {
        return Err("Složku vaultu nejde přečíst, úkoly se nesynchronizovaly.".to_owned());
    }
    for path in &scanned.unreadable {
        run.fail(format!(
            "{path}: nejde přečíst, úkoly z ní se tentokrát nesynchronizují."
        ));
    }
    let matched = match_links(&state.links, &mut scanned.tasks, &state.held);
    let locals = scanned.tasks.clone();

    // 2. Změny na serveru. Stahují se položky se změněným `ETag`, neznámé a ty, které se budou
    //    měnit kvůli místní úpravě.
    let changes = calendar.changes(state.token.as_deref())?;
    let listed: BTreeMap<&str, &str> = changes
        .changed
        .iter()
        .map(|l| (l.href.as_str(), l.etag.as_str()))
        .collect();
    let known: BTreeMap<&str, usize> = state
        .links
        .iter()
        .enumerate()
        .map(|(n, l)| (l.href.as_str(), n))
        .collect();
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    for (href, etag) in &listed {
        if known
            .get(href)
            .is_none_or(|n| state.links[*n].etag != *etag)
        {
            wanted.insert((*href).to_owned());
        }
    }
    for (n, link) in state.links.iter().enumerate() {
        let changed = matched[n].is_none_or(|at| locals[at].item != link.base);
        if changed || link.etag.is_empty() {
            wanted.insert(link.href.clone());
        }
    }
    let wanted: Vec<String> = wanted.into_iter().collect();
    let mut todos: BTreeMap<String, (String, Todo)> = BTreeMap::new();
    for fetched in calendar.fetch(&wanted)? {
        if let Some(todo) = Todo::parse(&fetched.data) {
            todos.insert(fetched.href, (fetched.etag, todo));
        }
    }
    let gone = |link: &Link| {
        if changes.full {
            !listed.contains_key(link.href.as_str())
        } else {
            changes.removed.contains(&link.href)
        }
    };

    // 3. Plán pro každou vazbu.
    let mut plans: Vec<Plan> = Vec::with_capacity(state.links.len());
    for (n, link) in state.links.iter().enumerate() {
        let remote_item = todos.get(&link.href).map(|(_, todo)| Item::from_todo(todo));
        let remote_changed = remote_item.as_ref().is_some_and(|item| *item != link.base);
        let missing_download = wanted.contains(&link.href) && remote_item.is_none();
        plans.push(match (matched[n], gone(link)) {
            _ if scanned.excludes(&link.file) => Plan::Skip,
            // Uzavřený úkol, jehož položku někdo ve službě uklidil, zůstane, jak je.
            (Some(at), true) if !open(&locals[at].item) => Plan::Forget,
            (Some(at), true) if locals[at].item == link.base => Plan::CancelLocal(at),
            (Some(at), true) => Plan::Recreate(at),
            (None, true) => Plan::Forget,
            (_, false) if missing_download => Plan::Skip,
            (Some(at), false) => {
                let local = &locals[at].item;
                let dropped_due = local.due.is_none()
                    && link.base.due.is_some()
                    && remote_item.as_ref().is_none_or(|r| r.due.is_some());
                if dropped_due {
                    Plan::DeleteRemote
                } else {
                    Plan::Merge(at)
                }
            }
            (None, false) if remote_changed => Plan::Restore,
            (None, false) => Plan::DeleteRemote,
        });
    }

    // 4. Pojistka: hromadné mazání je skoro vždy chyba (přesunutá složka, vyprázdněný kalendář).
    //    Potvrzení platí jen pro položky, které uživatel viděl; ostatní se posoudí znovu.
    let confirmed = |link: &Link| options.confirmed_deletes.contains(&link.href);
    let waiting: Vec<HeldDelete> = state
        .links
        .iter()
        .zip(&plans)
        .filter(|(link, plan)| {
            matches!(plan, Plan::DeleteRemote | Plan::CancelLocal(_)) && !confirmed(link)
        })
        .map(|(link, plan)| HeldDelete {
            href: link.href.clone(),
            summary: link.base.summary.clone(),
            local: matches!(plan, Plan::CancelLocal(_)),
        })
        .collect();
    let unconfirmed: Vec<String> = waiting.iter().map(|held| held.href.clone()).collect();
    let many =
        unconfirmed.len() > UNCONFIRMED_DELETES || unconfirmed.len() * 4 > state.links.len().max(4);
    // Co jednou čekalo, čeká dál, dokud to uživatel nepotvrdí nebo důvod nepomine.
    let waiting: Vec<HeldDelete> = waiting
        .into_iter()
        .filter(|held| many || state.held.contains(&held.href))
        .collect();
    let unconfirmed: Vec<String> = waiting.iter().map(|held| held.href.clone()).collect();
    let hold = !waiting.is_empty();
    if !options.dry_run {
        state.held.clone_from(&unconfirmed);
        state.held_cancels = hold && waiting.iter().all(|held| held.local);
    }
    run.report.held_deletes = waiting;

    // 5. Provedení.
    let mut kept: Vec<Link> = Vec::new();
    // Položky smazané tímto během se nesmí vrátit do poznámek jako nové.
    let mut deleted: BTreeSet<String> = BTreeSet::new();
    // Přírůstkový výpis řekne každou změnu jen jednou. Dokud něco z něj čeká (mazání na
    // potvrzení, přeskočená vazba), značka se neposune a příští běh ji uvidí znovu.
    let mut incomplete = hold;
    let links = std::mem::take(&mut state.links);
    for (link, plan) in links.into_iter().zip(plans) {
        let dry = options.dry_run;
        match plan {
            Plan::Skip => {
                incomplete = true;
                kept.push(link);
            }
            Plan::Forget => {}
            Plan::DeleteRemote | Plan::CancelLocal(_)
                if hold && unconfirmed.contains(&link.href) =>
            {
                kept.push(link);
            }
            Plan::DeleteRemote => {
                run.report.deleted_remote += 1;
                if dry {
                    kept.push(link);
                    continue;
                }
                let etag = todos
                    .get(&link.href)
                    .map_or(link.etag.as_str(), |t| t.0.as_str());
                match calendar.delete(&link.href, etag) {
                    Ok(Outcome::Done(_)) => {
                        deleted.insert(link.href);
                    }
                    Ok(Outcome::Conflict) => {
                        run.report.deleted_remote -= 1;
                        // Položka se mezitím změnila: příště se stáhne a rozhodne znovu.
                        kept.push(Link {
                            etag: String::new(),
                            ..link
                        });
                    }
                    Err(error) => {
                        run.report.deleted_remote -= 1;
                        run.fail(error);
                        kept.push(link);
                    }
                }
            }
            Plan::CancelLocal(at) => {
                run.report.cancelled_local += 1;
                if dry {
                    kept.push(link);
                    continue;
                }
                let local = &locals[at];
                let cancelled =
                    set_task_status(&local.text, '-', &options.statuses, &options.toggle);
                let result = cancelled
                    .ok_or_else(|| "Řádek není úkol.".to_owned())
                    .and_then(|new| rewrite(root, &local.file, local.line, &local.text, &new));
                if let Err(error) = result {
                    run.report.cancelled_local -= 1;
                    run.fail(error);
                    kept.push(link);
                }
            }
            Plan::Recreate(at) => {
                run.report.uploaded += 1;
                if dry {
                    kept.push(link);
                    continue;
                }
                let local = &locals[at];
                let mut todo = Todo::new(&link.uid, &run.stamp);
                local.item.apply_to_todo(&mut todo, &run.stamp);
                match run.upload(&link.href, &todo, Condition::New) {
                    Some(etag) => kept.push(Link {
                        etag,
                        file: local.file.clone(),
                        line: local.line,
                        base: local.item.clone(),
                        ..link
                    }),
                    None => {
                        run.report.uploaded -= 1;
                        kept.push(link);
                    }
                }
            }
            Plan::Restore => {
                run.report.added_local += 1;
                if dry {
                    kept.push(link);
                    continue;
                }
                let Some((etag, todo)) = todos.get(&link.href) else {
                    kept.push(link);
                    continue;
                };
                let item = Item::from_todo(todo);
                match add_local(&run, &item) {
                    Ok((file, line, base)) => kept.push(Link {
                        etag: etag.clone(),
                        file,
                        line,
                        base,
                        ..link
                    }),
                    Err(error) => {
                        run.report.added_local -= 1;
                        run.fail(error);
                        kept.push(link);
                    }
                }
            }
            Plan::Merge(at) => {
                let local = &locals[at];
                let fetched = todos.get(&link.href);
                let remote_item =
                    fetched.map_or_else(|| link.base.clone(), |(_, t)| Item::from_todo(t));
                let modified = fetched
                    .and_then(|(_, t)| t.get("LAST-MODIFIED"))
                    .and_then(|p| seconds(&p.value));
                let file_time = fs::metadata(root.join(&local.file))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());
                // Bez údaje o čase platí poznámka: je zdrojem pravdy.
                let local_newer = match (file_time, modified) {
                    (Some(file), Some(remote)) => file >= remote,
                    _ => true,
                };
                let (merged, conflicts, local_lost) =
                    merge(&link.base, &local.item, &remote_item, local_newer);
                run.report.conflicts.extend(conflicts);
                let to_local = merged != local.item;
                let to_remote = merged != remote_item;
                if !to_local && !to_remote {
                    kept.push(Link {
                        etag: fetched.map_or(link.etag.clone(), |(etag, _)| etag.clone()),
                        file: local.file.clone(),
                        line: local.line,
                        base: merged,
                        ..link
                    });
                    continue;
                }
                run.report.changed_local += usize::from(to_local);
                run.report.changed_remote += usize::from(to_remote);
                if dry {
                    kept.push(link);
                    continue;
                }
                let mut line = local.line;
                let mut carried = merged.clone();
                if to_local {
                    if local_lost {
                        (options.keep)(&local.file);
                    }
                    match run.write_local(local, &merged) {
                        Ok((at, item)) => {
                            line = at;
                            carried = item;
                        }
                        Err(error) => {
                            run.report.changed_local -= 1;
                            run.report.changed_remote -= usize::from(to_remote);
                            run.fail(error);
                            kept.push(link);
                            continue;
                        }
                    }
                }
                let mut etag = fetched.map_or(link.etag.clone(), |(etag, _)| etag.clone());
                // Po dokončení opakovaného úkolu nese vazbu jeho nový výskyt.
                if carried != remote_item {
                    let Some((old_etag, todo)) = fetched else {
                        kept.push(link);
                        continue;
                    };
                    let mut todo = todo.clone();
                    carried.apply_to_todo(&mut todo, &run.stamp);
                    match run.upload(&link.href, &todo, Condition::Unchanged(old_etag)) {
                        Some(new) => etag = new,
                        None => {
                            // Kolize na serveru: poznámka už je zapsaná, položka se příště
                            // stáhne a sloučí znovu proti původnímu společnému stavu.
                            run.report.changed_remote -= usize::from(to_remote);
                            kept.push(Link {
                                etag: String::new(),
                                file: local.file.clone(),
                                line,
                                ..link
                            });
                            continue;
                        }
                    }
                }
                kept.push(Link {
                    etag,
                    file: local.file.clone(),
                    line,
                    base: carried,
                    ..link
                });
            }
        }
    }

    // 6. Položky, které vznikly ve službě: otevřené úkoly se připíšou do poznámek.
    let linked_hrefs: BTreeSet<String> = kept.iter().map(|l| l.href.clone()).collect();
    for (href, (etag, todo)) in &todos {
        if linked_hrefs.contains(href) || deleted.contains(href) {
            continue;
        }
        let item = Item::from_todo(todo);
        let Some(uid) = todo.text("UID").filter(|u| !u.trim().is_empty()) else {
            continue;
        };
        if item.summary.is_empty() {
            continue;
        }
        // Úkol, který už v poznámkách je (jiné zařízení ho nahrálo, nebo se ztratil stav),
        // se jen sváže; jinak by vznikl podruhé na obou stranách. Rozdíl v ostatních polích
        // se příště vyřeší jako místní změna: poznámka je zdrojem pravdy.
        // Svazuje se jen jednoznačná shoda: stejný název i termín. Shoda jen podle názvu by
        // mohla svázat úkol bez termínu a ten by pak položku ve službě smazal.
        let twin = scanned
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                !l.taken
                    && l.item.summary == item.summary
                    && l.item.due.is_some()
                    && l.item.due == item.due
            })
            .min_by_key(|(_, l)| l.item != item)
            .map(|(at, _)| at);
        if let Some(at) = twin {
            let local = &mut scanned.tasks[at];
            local.taken = true;
            if !options.dry_run {
                kept.push(Link {
                    uid,
                    href: href.clone(),
                    etag: etag.clone(),
                    file: local.file.clone(),
                    line: local.line,
                    base: item,
                });
            }
            continue;
        }
        if !open(&item) {
            continue;
        }
        run.report.added_local += 1;
        if options.dry_run {
            continue;
        }
        match add_local(&run, &item) {
            Ok((file, line, base)) => kept.push(Link {
                uid,
                href: href.clone(),
                etag: etag.clone(),
                file,
                line,
                base,
            }),
            Err(error) => {
                run.report.added_local -= 1;
                run.fail(error);
            }
        }
    }

    // 7. Otevřené úkoly s termínem, které ve službě ještě nejsou.
    let mut counter = 0;
    for local in scanned.tasks.iter().filter(|l| !l.taken) {
        if !open(&local.item) || local.item.due.is_none() || local.item.summary.is_empty() {
            continue;
        }
        run.report.uploaded += 1;
        if options.dry_run {
            continue;
        }
        counter += 1;
        let uid = uid(&remote_id, local, options.now, counter);
        let href = calendar.href_for(&uid);
        let mut todo = Todo::new(&uid, &run.stamp);
        local.item.apply_to_todo(&mut todo, &run.stamp);
        match run.upload(&href, &todo, Condition::New) {
            Some(etag) => kept.push(Link {
                uid,
                href,
                etag,
                file: local.file.clone(),
                line: local.line,
                base: local.item.clone(),
            }),
            None => run.report.uploaded -= 1,
        }
    }

    if !options.dry_run {
        state.links = kept;
        // Značka se posune jen po běhu bez chyb, aby se nic nepřeskočilo.
        if run.report.errors.is_empty() && !incomplete {
            state.token = changes.token;
        }
        save(root, &state)?;
    }
    Ok(run.report)
}

/// Připíše úkol ze služby do poznámky, kterou určí volající.
fn add_local(run: &Run<'_>, item: &Item) -> Result<(String, usize, Item), String> {
    let file = (run.options.place)(item)?;
    let mut fields = TaskFields::default();
    item.apply_to_fields(&mut fields, &run.options.statuses);
    let line = fields.render("- [");
    let at = append(run.root, &file, &line)?;
    Ok((file, at, Item::from_fields(&fields, &run.options.statuses)))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::super::client::{Changes, Fetched, Listed};
    use super::*;

    /// Kolekce v paměti: cesta → (verze, obsah). Verze je společné počitadlo změn, takže
    /// značka z výpisu říká, co se změnilo od ní, a změna se ohlásí jen jednou.
    #[derive(Default)]
    struct Fake {
        name: String,
        items: RefCell<BTreeMap<String, (u32, String)>>,
        removed: RefCell<Vec<(u32, String)>>,
        clock: RefCell<u32>,
        puts: RefCell<usize>,
        deletes: RefCell<usize>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                name: "https://server.example/ukoly/".to_owned(),
                ..Self::default()
            }
        }

        fn tick(&self) -> u32 {
            let mut clock = self.clock.borrow_mut();
            *clock += 1;
            *clock
        }

        fn hrefs(&self) -> Vec<String> {
            self.items.borrow().keys().cloned().collect()
        }

        fn only(&self) -> Todo {
            let items = self.items.borrow();
            assert_eq!(items.len(), 1, "{items:?}");
            Todo::parse(&items.values().next().unwrap().1).unwrap()
        }

        fn text(&self) -> String {
            let items = self.items.borrow();
            items.values().map(|(_, data)| data.clone()).collect()
        }

        /// Změna položky jiným klientem.
        fn edit(&self, href: &str, change: impl FnOnce(&mut Todo)) {
            let version = self.tick();
            let mut items = self.items.borrow_mut();
            let entry = items.get_mut(href).unwrap();
            let mut todo = Todo::parse(&entry.1).unwrap();
            change(&mut todo);
            *entry = (version, todo.render());
        }

        fn add(&self, name: &str, body: &str) {
            let data = format!("BEGIN:VCALENDAR\nBEGIN:VTODO\n{body}\nEND:VTODO\nEND:VCALENDAR\n");
            let version = self.tick();
            self.items
                .borrow_mut()
                .insert(format!("/ukoly/{name}.ics"), (version, data));
        }

        /// Smazání položky jiným klientem.
        fn remove(&self, href: &str) {
            let version = self.tick();
            self.items.borrow_mut().remove(href);
            self.removed.borrow_mut().push((version, href.to_owned()));
        }
    }

    impl Calendar for Fake {
        fn id(&self) -> String {
            self.name.clone()
        }

        fn changes(&self, token: Option<&str>) -> Result<Changes, String> {
            let since: Option<u32> = token.and_then(|t| t.parse().ok());
            let after = since.unwrap_or(0);
            Ok(Changes {
                token: Some(self.clock.borrow().to_string()),
                changed: self
                    .items
                    .borrow()
                    .iter()
                    .filter(|(_, (version, _))| *version > after)
                    .map(|(href, (version, _))| Listed {
                        href: href.clone(),
                        etag: format!("v{version}"),
                    })
                    .collect(),
                removed: self
                    .removed
                    .borrow()
                    .iter()
                    // Položka mezitím založená znovu je změněná, ne smazaná.
                    .filter(|(version, href)| {
                        since.is_some()
                            && *version > after
                            && !self.items.borrow().contains_key(href)
                    })
                    .map(|(_, href)| href.clone())
                    .collect(),
                full: since.is_none(),
            })
        }

        fn fetch(&self, hrefs: &[String]) -> Result<Vec<Fetched>, String> {
            let items = self.items.borrow();
            Ok(hrefs
                .iter()
                .filter_map(|href| {
                    let (version, data) = items.get(href)?;
                    Some(Fetched {
                        href: href.clone(),
                        etag: format!("v{version}"),
                        data: data.clone(),
                    })
                })
                .collect())
        }

        fn href_for(&self, uid: &str) -> String {
            format!("/ukoly/{uid}.ics")
        }

        fn put(&self, href: &str, data: &str, condition: Condition<'_>) -> Result<Outcome, String> {
            let current = self.items.borrow().get(href).map(|(v, _)| format!("v{v}"));
            let allowed = match condition {
                Condition::New => current.is_none(),
                Condition::Unchanged(etag) => current.as_deref() == Some(etag),
            };
            if !allowed {
                return Ok(Outcome::Conflict);
            }
            let version = self.tick();
            self.items
                .borrow_mut()
                .insert(href.to_owned(), (version, data.to_owned()));
            *self.puts.borrow_mut() += 1;
            Ok(Outcome::Done(Some(format!("v{version}"))))
        }

        fn delete(&self, href: &str, etag: &str) -> Result<Outcome, String> {
            let current = self.items.borrow().get(href).map(|(v, _)| format!("v{v}"));
            match current {
                Some(current) if current != etag => Ok(Outcome::Conflict),
                _ => {
                    self.remove(href);
                    *self.deletes.borrow_mut() += 1;
                    Ok(Outcome::Done(None))
                }
            }
        }
    }

    struct Vault {
        dir: tempfile::TempDir,
        kept: RefCell<Vec<String>>,
    }

    impl Vault {
        fn new(notes: &[(&str, &str)]) -> Self {
            let vault = Self {
                dir: tempfile::tempdir().unwrap(),
                kept: RefCell::new(Vec::new()),
            };
            for (name, text) in notes {
                vault.write(name, text);
            }
            vault
        }

        fn write(&self, name: &str, text: &str) {
            let path = self.dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn read(&self, name: &str) -> String {
            fs::read_to_string(self.dir.path().join(name)).unwrap()
        }

        fn sync_with(&self, calendar: &Fake, confirmed: &[String], dry_run: bool) -> Report {
            let place = |_: &Item| Ok("Prijate.md".to_owned());
            let keep = |file: &str| self.kept.borrow_mut().push(file.to_owned());
            let options = Options {
                statuses: TaskStatuses::default(),
                toggle: ToggleOptions::new("2027-01-10".parse().unwrap()),
                now: 1_800_000_000,
                confirmed_deletes: confirmed,
                dry_run,
                place: &place,
                keep: &keep,
            };
            run(self.dir.path(), calendar, &options).unwrap()
        }

        fn sync(&self, calendar: &Fake) -> Report {
            self.sync_with(calendar, &[], false)
        }
    }

    #[test]
    fn stamps_convert_both_ways() {
        assert_eq!(stamp(0), "19700101T000000Z");
        assert_eq!(stamp(1_800_000_000), "20270115T080000Z");
        assert_eq!(seconds("20270115T080000Z"), Some(1_800_000_000));
        assert_eq!(seconds("20270115"), Some(1_799_971_200));
        assert_eq!(seconds("20240229T235959"), Some(1_709_251_199));
        assert_eq!(seconds("nic"), None);
        assert_eq!(seconds("20271301T000000Z"), None);
    }

    #[test]
    fn open_tasks_with_a_due_date_are_uploaded_once_and_lines_stay_untouched() {
        let note = "# Pl\u{e1}n\n\n- [ ] S term\u{ed}nem ⏫ 📅 2027-01-05\n- [ ] Bez term\u{ed}nu\n\
                    - [x] Hotov\u{e9} 📅 2027-01-01 ✅ 2027-01-01\n\n```\n- [ ] V k\u{f3}du 📅 2027-01-05\n```\n";
        let vault = Vault::new(&[("Plan.md", note)]);
        let calendar = Fake::new();
        let report = vault.sync(&calendar);
        assert_eq!(report.uploaded, 1);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let todo = calendar.only();
        assert_eq!(todo.text("SUMMARY").as_deref(), Some("S term\u{ed}nem"));
        assert_eq!(todo.get("DUE").unwrap().value, "20270105");
        assert_eq!(vault.read("Plan.md"), note);

        assert!(vault.sync(&calendar).is_quiet());
        assert_eq!(*calendar.puts.borrow(), 1);
    }

    #[test]
    fn a_change_in_the_service_is_written_to_the_line() {
        let vault = Vault::new(&[(
            "Plan.md",
            "- [ ] N\u{e1}kup 📅 2027-01-05 ^blok\r\n- [ ] Jin\u{fd}\r\n",
        )]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let href = calendar.hrefs().remove(0);
        calendar.edit(&href, |todo| {
            todo.set_text("SUMMARY", "Velk\u{fd} n\u{e1}kup");
            todo.set("DUE", "VALUE=DATE", "20270107");
            todo.set("PRIORITY", "", "1");
        });
        let report = vault.sync(&calendar);
        assert_eq!((report.changed_local, report.changed_remote), (1, 0));
        assert_eq!(
            vault.read("Plan.md"),
            "- [ ] Velk\u{fd} n\u{e1}kup 🔺 📅 2027-01-07 ^blok\r\n- [ ] Jin\u{fd}\r\n"
        );
        assert!(vault.sync(&calendar).is_quiet());
    }

    #[test]
    fn a_change_in_the_note_is_uploaded_and_foreign_properties_survive() {
        let vault = Vault::new(&[("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-05\n")]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let href = calendar.hrefs().remove(0);
        calendar.edit(&href, |todo| todo.set("X-CIZI", "", "nech"));
        vault.sync(&calendar);
        vault.write("Plan.md", "- [/] N\u{e1}kup 🔼 📅 2027-01-06\n");
        let report = vault.sync(&calendar);
        assert_eq!((report.changed_local, report.changed_remote), (0, 1));
        let text = calendar.text();
        for line in [
            "X-CIZI:nech",
            "DUE;VALUE=DATE:20270106",
            "STATUS:IN-PROCESS",
            "PRIORITY:5",
        ] {
            assert!(text.contains(&format!("{line}\r\n")), "{line}\n{text}");
        }
        assert!(vault.sync(&calendar).is_quiet());
    }

    #[test]
    fn changes_of_different_fields_on_both_sides_are_both_kept() {
        let vault = Vault::new(&[("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-05\n")]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let href = calendar.hrefs().remove(0);
        calendar.edit(&href, |todo| todo.set("PRIORITY", "", "1"));
        vault.write("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-08\n");
        let report = vault.sync(&calendar);
        assert!(report.conflicts.is_empty());
        assert_eq!(vault.read("Plan.md"), "- [ ] N\u{e1}kup 🔺 📅 2027-01-08\n");
        assert_eq!(calendar.only().get("DUE").unwrap().value, "20270108");
        assert!(vault.kept.borrow().is_empty());
        assert!(vault.sync(&calendar).is_quiet());
    }

    #[test]
    fn the_newer_change_of_the_same_field_wins_and_the_losing_note_is_kept() {
        for (modified, expected) in [
            ("20990101T000000Z", "2027-01-09"),
            ("20000101T000000Z", "2027-01-08"),
        ] {
            let vault = Vault::new(&[("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-05\n")]);
            let calendar = Fake::new();
            vault.sync(&calendar);
            let href = calendar.hrefs().remove(0);
            calendar.edit(&href, |todo| {
                todo.set("DUE", "VALUE=DATE", "20270109");
                todo.set("LAST-MODIFIED", "", modified);
            });
            vault.write("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-08\n");
            let report = vault.sync(&calendar);
            assert_eq!(report.conflicts.len(), 1, "{modified}");
            let conflict = &report.conflicts[0];
            assert_eq!(
                (conflict.summary.as_str(), conflict.field),
                ("N\u{e1}kup", "term\u{ed}n")
            );
            assert_eq!(conflict.kept, expected);
            assert_eq!(conflict.note_won, expected == "2027-01-08");
            assert_eq!(
                vault.read("Plan.md"),
                format!("- [ ] N\u{e1}kup 📅 {expected}\n")
            );
            let due = calendar.only().get("DUE").unwrap().value;
            assert_eq!(due, expected.replace('-', ""));
            // Do historie jde jen poznámka, jejíž změna prohrála.
            assert_eq!(
                vault.kept.borrow().len(),
                usize::from(expected == "2027-01-09")
            );
            assert!(vault.sync(&calendar).is_quiet());
        }
    }

    #[test]
    fn a_task_deleted_in_the_service_is_cancelled_not_removed() {
        let vault = Vault::new(&[(
            "Plan.md",
            "- [ ] N\u{e1}kup 📅 2027-01-05\n- [ ] Druh\u{fd} 📅 2027-01-06\n",
        )]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let gone = calendar
            .hrefs()
            .into_iter()
            .find(|h| calendar.items.borrow()[h].1.contains("SUMMARY:N"))
            .unwrap();
        calendar.remove(&gone);
        let report = vault.sync(&calendar);
        assert_eq!(report.cancelled_local, 1);
        assert_eq!(
            vault.read("Plan.md"),
            "- [-] N\u{e1}kup 📅 2027-01-05 ❌ 2027-01-10\n- [ ] Druh\u{fd} 📅 2027-01-06\n"
        );
        assert!(vault.sync(&calendar).is_quiet());
        assert_eq!(calendar.hrefs().len(), 1);
    }

    #[test]
    fn a_task_removed_from_the_note_or_without_its_due_date_is_deleted_in_the_service() {
        let vault = Vault::new(&[(
            "Plan.md",
            "- [ ] A 📅 2027-01-05\n- [ ] B 📅 2027-01-06\n- [ ] C 📅 2027-01-07\n- [ ] D 📅 2027-01-08\n- [ ] E 📅 2027-01-09\n- [ ] F 📅 2027-01-09\n- [ ] G 📅 2027-01-09\n- [ ] H 📅 2027-01-09\n",
        )]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        vault.write("Plan.md", "- [ ] B\n- [ ] C 📅 2027-01-07\n- [ ] D 📅 2027-01-08\n- [ ] E 📅 2027-01-09\n- [ ] F 📅 2027-01-09\n- [ ] G 📅 2027-01-09\n- [ ] H 📅 2027-01-09\n");
        let report = vault.sync(&calendar);
        assert_eq!(report.deleted_remote, 2);
        assert!(report.held_deletes.is_empty());
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let text = calendar.text();
        assert!(!text.contains("SUMMARY:A") && !text.contains("SUMMARY:B"));
        assert_eq!(calendar.hrefs().len(), 6);
        assert!(vault.sync(&calendar).is_quiet());
    }

    #[test]
    fn mass_deletion_waits_for_a_confirmation() {
        let lines: String = (1..=8)
            .map(|n| format!("- [ ] \u{da}kol {n} 📅 2027-01-0{n}\n"))
            .collect();
        let vault = Vault::new(&[("Plan.md", &lines)]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        // Poznámka zmizela (třeba odpojená složka).
        fs::remove_file(vault.dir.path().join("Plan.md")).unwrap();
        let report = vault.sync(&calendar);
        assert_eq!((report.held_deletes.len(), report.deleted_remote), (8, 0));
        assert_eq!(calendar.hrefs().len(), 8);
        // Po návratu poznámky je zase klid a nic se nesmazalo.
        vault.write("Plan.md", &lines);
        assert!(vault.sync(&calendar).is_quiet());
        // Skutečné smazání projde až s potvrzením.
        fs::remove_file(vault.dir.path().join("Plan.md")).unwrap();
        let held = vault.sync(&calendar).held_deletes;
        // Dotaz říká, co a kde zmizí: úkoly smazané z poznámek se smažou v kalendáři.
        assert!(held.iter().all(|h| !h.local));
        assert!(held.iter().any(|h| h.summary == "\u{da}kol 1"), "{held:?}");
        let held: Vec<String> = held.into_iter().map(|h| h.href).collect();
        // Potvrzení jen části: zbytek je pořád hromadné mazání a čeká dál.
        let report = vault.sync_with(&calendar, &held[..2], false);
        assert_eq!((report.held_deletes.len(), report.deleted_remote), (6, 2));
        let report = vault.sync_with(&calendar, &held, false);
        assert_eq!((report.held_deletes.len(), report.deleted_remote), (0, 6));
        assert!(calendar.hrefs().is_empty());
    }

    #[test]
    fn a_task_created_in_the_service_lands_in_the_chosen_note() {
        let vault = Vault::new(&[("Prijate.md", "# P\u{159}ijat\u{e9}")]);
        let calendar = Fake::new();
        calendar.add(
            "novy",
            "UID:n1\nSUMMARY:Zavolat\\, hned\nDUE:20270112T090000Z\nPRIORITY:3",
        );
        calendar.add(
            "stary",
            "UID:n2\nSUMMARY:D\u{e1}vno hotov\u{e9}\nSTATUS:COMPLETED",
        );
        calendar.add("udalost", "UID:n3");
        let report = vault.sync(&calendar);
        assert_eq!(report.added_local, 1);
        assert_eq!(
            vault.read("Prijate.md"),
            "# P\u{159}ijat\u{e9}\n- [ ] Zavolat, hned ⏫ 📅 2027-01-12\n"
        );
        assert!(vault.sync(&calendar).is_quiet());
        // Čas zadaný ve službě zůstal.
        assert!(calendar.text().contains("DUE:20270112T090000Z"));
    }

    #[test]
    fn completing_a_recurring_task_in_the_note_moves_the_item_to_the_next_occurrence() {
        let vault = Vault::new(&[("Plan.md", "- [ ] Z\u{e1}lohy 🔁 every week 📅 2027-01-05\n")]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        vault.write(
            "Plan.md",
            "- [ ] Z\u{e1}lohy 🔁 every week 📅 2027-01-12\n- [x] Z\u{e1}lohy 🔁 every week 📅 2027-01-05 ✅ 2027-01-10\n",
        );
        let report = vault.sync(&calendar);
        assert_eq!((report.changed_remote, report.uploaded), (1, 0));
        let todo = calendar.only();
        assert_eq!(todo.get("DUE").unwrap().value, "20270112");
        assert_eq!(todo.get("STATUS"), None);
        assert!(vault.sync(&calendar).is_quiet());
    }

    #[test]
    fn completing_a_recurring_task_in_the_service_creates_the_next_occurrence_in_the_note() {
        let vault = Vault::new(&[("Plan.md", "- [ ] Z\u{e1}lohy 🔁 every week 📅 2027-01-05\n")]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let href = calendar.hrefs().remove(0);
        calendar.edit(&href, |todo| {
            todo.set("STATUS", "", "COMPLETED");
            todo.set("COMPLETED", "", "20270110T090000Z");
        });
        let report = vault.sync(&calendar);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let note = vault.read("Plan.md");
        assert!(
            note.contains("- [x] Z\u{e1}lohy 🔁 every week 📅 2027-01-05 ✅ 2027-01-10"),
            "{note}"
        );
        assert!(note.contains("- [ ] Z\u{e1}lohy 🔁 every week"), "{note}");
        assert!(note.contains("📅 2027-01-12"), "{note}");
        // Položka ve službě je zase otevřená s dalším termínem.
        let todo = calendar.only();
        assert_eq!(todo.get("DUE").unwrap().value, "20270112");
        assert_eq!(todo.text("STATUS").as_deref(), Some("NEEDS-ACTION"));
        assert_eq!(todo.get("COMPLETED"), None);
        assert!(vault.sync(&calendar).is_quiet());
        assert_eq!(calendar.hrefs().len(), 1);
    }

    #[test]
    fn a_task_moved_to_another_note_keeps_its_item() {
        let vault = Vault::new(&[("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-05\n")]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        vault.write("Plan.md", "");
        vault.write("Archiv/Leden.md", "\n- [ ] N\u{e1}kup 📅 2027-01-05\n");
        assert!(vault.sync(&calendar).is_quiet());
        assert_eq!(
            (*calendar.puts.borrow(), *calendar.deletes.borrow()),
            (1, 0)
        );
    }

    #[test]
    fn a_dry_run_reports_and_changes_nothing() {
        let note = "- [ ] N\u{e1}kup 📅 2027-01-05\n";
        let vault = Vault::new(&[("Plan.md", note)]);
        let calendar = Fake::new();
        calendar.add("novy", "UID:n1\nSUMMARY:Zavolat\nDUE;VALUE=DATE:20270112");
        let report = vault.sync_with(&calendar, &[], true);
        assert_eq!((report.uploaded, report.added_local), (1, 1));
        assert_eq!(calendar.hrefs().len(), 1);
        assert_eq!(vault.read("Plan.md"), note);
        assert!(!vault.dir.path().join("Prijate.md").exists());
        assert!(!vault.dir.path().join(STATE_FILE).exists());
    }

    #[test]
    fn another_collection_starts_from_scratch() {
        let vault = Vault::new(&[("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-05\n")]);
        let first = Fake::new();
        vault.sync(&first);
        let second = Fake {
            name: "https://jinde.example/ukoly/".to_owned(),
            ..Fake::default()
        };
        let report = vault.sync(&second);
        assert_eq!(
            (
                report.uploaded,
                report.deleted_remote,
                report.cancelled_local
            ),
            (1, 0, 0)
        );
        assert_eq!(second.hrefs().len(), 1);
    }

    #[test]
    fn a_collision_on_the_server_is_resolved_on_the_next_run() {
        let vault = Vault::new(&[("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-05\n")]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let state = vault.read(STATE_FILE).replace("\"v1\"", "\"v0\"");
        vault.write(STATE_FILE, &state);
        vault.write("Plan.md", "- [ ] N\u{e1}kup 📅 2027-01-06\n");
        vault.sync(&calendar);
        assert_eq!(calendar.only().get("DUE").unwrap().value, "20270106");
        assert!(vault.sync(&calendar).is_quiet());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_is_not_taken_for_deleted_tasks() {
        use std::os::unix::fs::PermissionsExt;
        let lines: String = (1..=3)
            .map(|n| format!("- [ ] \u{da}kol {n} 📅 2027-01-0{n}\n"))
            .collect();
        let vault = Vault::new(&[
            ("Prace/Plan.md", &lines),
            ("Doma.md", "- [ ] Doma 📅 2027-01-05\n"),
        ]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let folder = vault.dir.path().join("Prace");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
        // Pod správcem práva čtení nebrání; pak test nic neověří.
        let blocked = fs::read_dir(&folder).is_err();
        let report = vault.sync(&calendar);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        if blocked {
            assert_eq!(report.deleted_remote, 0);
            assert!(report.held_deletes.is_empty());
            assert_eq!(report.errors.len(), 1);
            assert_eq!(calendar.hrefs().len(), 4);
        }
        assert!(vault.sync(&calendar).is_quiet());
    }

    #[test]
    fn a_vault_that_cannot_be_read_stops_the_run() {
        let calendar = Fake::new();
        let place = |_: &Item| Ok("Prijate.md".to_owned());
        let keep = |_: &str| {};
        let options = Options {
            statuses: TaskStatuses::default(),
            toggle: ToggleOptions::new("2027-01-10".parse().unwrap()),
            now: 1_800_000_000,
            confirmed_deletes: &[],
            dry_run: false,
            place: &place,
            keep: &keep,
        };
        let missing = std::env::temp_dir().join("samar-caldav-neexistuje");
        assert!(run(&missing, &calendar, &options).is_err());
    }

    #[test]
    fn a_second_device_links_existing_tasks_instead_of_doubling_them() {
        let note = "- [ ] N\u{e1}kup 📅 2027-01-05\n- [x] Hotov\u{e9} 📅 2027-01-02 ✅ 2027-01-02\n- [ ] Jen tady 📅 2027-01-07\n";
        let first = Vault::new(&[(
            "Plan.md",
            "- [ ] N\u{e1}kup 📅 2027-01-05\n- [ ] Hotov\u{e9} 📅 2027-01-02\n",
        )]);
        let calendar = Fake::new();
        first.sync(&calendar);
        // Druhé zařízení má stejné poznámky (přišly synchronizací souborů), ale žádné vazby.
        let second = Vault::new(&[("Plan.md", note)]);
        let report = second.sync(&calendar);
        assert_eq!((report.added_local, report.uploaded), (0, 1));
        assert_eq!(second.read("Plan.md"), note);
        assert_eq!(calendar.hrefs().len(), 3);
        // Rozdíl (tady hotovo, ve službě otevřeno) se dorovná podle poznámky.
        let report = second.sync(&calendar);
        assert_eq!((report.changed_remote, report.changed_local), (1, 0));
        assert!(calendar.text().contains("STATUS:COMPLETED"));
        assert_eq!(second.read("Plan.md"), note);
        assert!(second.sync(&calendar).is_quiet());
    }

    #[test]
    fn a_task_with_the_same_name_but_another_date_is_not_linked_to_a_foreign_item() {
        let note = "- [ ] N\u{e1}kup\n- [ ] Zavolat 📅 2027-01-03\n";
        let vault = Vault::new(&[("Plan.md", note), ("Prijate.md", "")]);
        let calendar = Fake::new();
        calendar.add("a", "UID:a\nSUMMARY:N\u{e1}kup\nDUE;VALUE=DATE:20270105");
        calendar.add("b", "UID:b\nSUMMARY:Zavolat\nDUE;VALUE=DATE:20270109");
        let report = vault.sync(&calendar);
        assert_eq!(
            (report.added_local, report.uploaded, report.deleted_remote),
            (2, 1, 0)
        );
        assert_eq!(vault.read("Plan.md"), note);
        assert!(vault.sync(&calendar).is_quiet());
        assert_eq!(calendar.hrefs().len(), 3);
    }

    #[test]
    fn deletions_in_the_service_keep_waiting_until_they_are_confirmed() {
        let lines: String = (1..=6)
            .map(|n| format!("- [ ] \u{da}kol {n} 📅 2027-01-0{n}\n"))
            .collect();
        let vault = Vault::new(&[("Plan.md", &lines)]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        for href in calendar.hrefs().into_iter().take(5) {
            calendar.remove(&href);
        }
        // Přírůstkový výpis ohlásí smazání jen jednou; čekání na potvrzení ho nesmí ztratit.
        let first = vault.sync(&calendar);
        assert_eq!(first.held_deletes.len(), 5);
        assert!(first.held_deletes.iter().all(|held| held.local));
        let again = vault.sync(&calendar);
        assert_eq!(again.held_deletes, first.held_deletes);
        assert_eq!(vault.read("Plan.md"), lines);
        // Změna čekajícího úkolu v poznámce ho místo zrušení nahraje znovu.
        let confirmed: Vec<String> = first.held_deletes.iter().map(|h| h.href.clone()).collect();
        let report = vault.sync_with(&calendar, &confirmed, false);
        assert_eq!(report.cancelled_local, 5);
        assert!(report.held_deletes.is_empty());
        assert_eq!(vault.read("Plan.md").matches("- [-] ").count(), 5);
        assert!(vault.sync(&calendar).is_quiet());
        assert_eq!(calendar.hrefs().len(), 1);
    }

    #[test]
    fn the_state_file_tells_when_the_vault_last_ran_and_what_waits() {
        let lines: String = (1..=6)
            .map(|n| format!("- [ ] \u{da}kol {n} 📅 2027-01-0{n}\n"))
            .collect();
        let vault = Vault::new(&[("Plan.md", &lines)]);
        assert_eq!(earlier(vault.dir.path()), None);
        let calendar = Fake::new();
        vault.sync(&calendar);
        assert_eq!(
            earlier(vault.dir.path()).map(|(_, held, cancels)| (held, cancels)),
            Some((0, false))
        );
        vault.write("Plan.md", "- [ ] \u{da}kol 6 📅 2027-01-06\n");
        vault.sync(&calendar);
        assert_eq!(
            earlier(vault.dir.path()).map(|(_, held, cancels)| (held, cancels)),
            Some((5, false))
        );
    }

    #[test]
    fn a_new_task_never_takes_over_an_item_whose_deletion_waits() {
        let lines: String = (1..=6)
            .map(|n| format!("- [ ] \u{da}kol {n} 📅 2027-01-0{n}\n"))
            .collect();
        let vault = Vault::new(&[("Plan.md", &lines)]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let before = calendar.hrefs();
        vault.write("Plan.md", "- [ ] \u{da}kol 6 📅 2027-01-06\n");
        assert_eq!(vault.sync(&calendar).held_deletes.len(), 5);
        // Nový úkol, i se stejným termínem jako jeden z čekajících, je nová položka.
        vault.write(
            "Plan.md",
            "- [ ] \u{da}kol 6 📅 2027-01-06\n- [ ] Um\u{fd}t auto 📅 2027-01-01\n",
        );
        let report = vault.sync(&calendar);
        assert_eq!(
            (report.held_deletes.len(), report.deleted_remote),
            (5, 0),
            "{report:?}"
        );
        let after = calendar.hrefs();
        assert_eq!(after.len(), 7);
        assert!(before.iter().all(|href| after.contains(href)));

        // Bez čekání: přejmenovaný řádek se stejným termínem drží svou položku, úkol s jiným
        // názvem i termínem je nový a starý se smaže.
        let vault = Vault::new(&[("Plan.md", &lines)]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        let before = calendar.hrefs();
        vault.write(
            "Plan.md",
            &lines.replace("\u{da}kol 1 ", "Jin\u{fd} n\u{e1}zev "),
        );
        vault.sync(&calendar);
        assert_eq!(calendar.hrefs(), before);
        vault.write(
            "Plan.md",
            &lines.replace("\u{da}kol 2 📅 2027-01-02", "Nov\u{fd} 📅 2027-03-03"),
        );
        let report = vault.sync(&calendar);
        assert_eq!(report.deleted_remote, 1, "{report:?}");
        assert_eq!(calendar.hrefs().len(), 6);
        assert_ne!(calendar.hrefs(), before);
    }

    #[test]
    fn the_rest_of_held_deletions_waits_even_below_the_threshold() {
        let lines: String = (1..=6)
            .map(|n| format!("- [ ] \u{da}kol {n} 📅 2027-01-0{n}\n"))
            .collect();
        // Směr do poznámek: pět položek zmizí ze služby, tři z nich uživatel zachrání změnou.
        let vault = Vault::new(&[("Plan.md", &lines)]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        for href in calendar.hrefs().into_iter().take(5) {
            calendar.remove(&href);
        }
        let held = vault.sync(&calendar).held_deletes;
        assert_eq!(held.len(), 5);
        let mut text = vault.read("Plan.md");
        for name in held.iter().take(3).map(|h| h.summary.clone()) {
            text = text.replace(&format!("{name} 📅 2027-01"), &format!("{name} 📅 2027-02"));
        }
        vault.write("Plan.md", &text);
        let report = vault.sync(&calendar);
        assert_eq!(
            (report.held_deletes.len(), report.cancelled_local),
            (2, 0),
            "{report:?}"
        );
        assert_eq!(vault.read("Plan.md").matches("- [-] ").count(), 0);
        assert_eq!(vault.sync(&calendar).held_deletes.len(), 2);
        let rest: Vec<String> = report.held_deletes.iter().map(|h| h.href.clone()).collect();
        assert_eq!(vault.sync_with(&calendar, &rest, false).cancelled_local, 2);

        // Směr do kalendáře: pět řádků zmizí z poznámky, tři se vrátí.
        let vault = Vault::new(&[("Plan.md", &lines)]);
        let calendar = Fake::new();
        vault.sync(&calendar);
        vault.write("Plan.md", "- [ ] \u{da}kol 6 📅 2027-01-06\n");
        assert_eq!(vault.sync(&calendar).held_deletes.len(), 5);
        let back: String = [1, 2, 3, 6]
            .iter()
            .map(|n| format!("- [ ] \u{da}kol {n} 📅 2027-01-0{n}\n"))
            .collect();
        vault.write("Plan.md", &back);
        let report = vault.sync(&calendar);
        assert_eq!(
            (report.held_deletes.len(), report.deleted_remote),
            (2, 0),
            "{report:?}"
        );
        assert_eq!(calendar.hrefs().len(), 6);
        // Jedno nové smazání pod prahem se provede samo, čekající zůstanou čekat.
        let report = vault.sync(&calendar);
        assert_eq!((report.held_deletes.len(), report.deleted_remote), (2, 0));
    }
}
