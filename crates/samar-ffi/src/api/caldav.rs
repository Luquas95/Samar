//! Synchronizace úkolů s kalendářem CalDAV (`samar_sync::caldav`). Blokuje vlákno (síť), volá se
//! z WorkManageru i z obrazovky Nastavení.
//!
//! Nepotřebuje otevřený vault (handle): nastavení úkolů, denních poznámek a historie si přečte
//! z konfigurace vaultu podle cesty, stejně jako počítač (`samar-app/src/app/caldav.rs`). První
//! běh s kalendářem proběhne jen jako plán, dokud ho uživatel nepotvrdí. Po běhu, který změnil
//! poznámky, má Kotlin zavolat `syncIndex` a znovu načíst otevřené poznámky.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::civil::DateTime;
use samar_core::settings::Value;
use samar_core::{Period, Vault, module_ids};
use samar_md::{NewInstance, ToggleOptions};
use samar_sync::caldav::Item;
use samar_sync::caldav::client::{CalDav, Calendar, Check};
use samar_sync::caldav::sync::{self as engine, Options, Report};
use samar_template::{DEFAULT_INBOX, TaskPlaces, silent_template};

use crate::dto::{
    CalDavCheckDto, CalDavCollectionDto, CalDavConflictDto, CalDavEarlierDto, CalDavHeldDto,
    CalDavLogin, CalDavReportDto, CalDavRequest,
};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::LoadedConfig;

fn sync_error(message: String) -> FfiError {
    FfiError::new(ErrorCode::Sync, message)
}

fn open(vault_root: &str) -> FfiResult<Vault> {
    if vault_root.trim().is_empty() {
        return Err(FfiError::invalid("Chybí cesta k vaultu."));
    }
    let root = Path::new(vault_root);
    if !root.is_dir() {
        return Err(FfiError::new(
            ErrorCode::NotFound,
            format!("Složka vaultu „{vault_root}“ neexistuje."),
        ));
    }
    Ok(Vault::open(root)?)
}

fn report_dto(report: Report, dry_run: bool, first_run: bool) -> CalDavReportDto {
    CalDavReportDto {
        dry_run,
        first_run,
        uploaded: report.uploaded,
        changed_remote: report.changed_remote,
        deleted_remote: report.deleted_remote,
        added_local: report.added_local,
        changed_local: report.changed_local,
        cancelled_local: report.cancelled_local,
        conflicts: report
            .conflicts
            .into_iter()
            .map(|conflict| CalDavConflictDto {
                summary: conflict.summary,
                field: conflict.field.to_owned(),
                kept: conflict.kept,
                dropped: conflict.dropped,
                note_won: conflict.note_won,
            })
            .collect(),
        held_deletes: report
            .held_deletes
            .into_iter()
            .map(|held| CalDavHeldDto {
                href: held.href,
                summary: held.summary,
                local: held.local,
            })
            .collect(),
        errors: report.errors,
    }
}

/// Kam jdou úkoly založené ve službě, podle nastavení vaultu (volby `caldav.*`, moduly Denní
/// poznámky a Šablony).
fn places(vault: &Vault, loaded: &LoadedConfig) -> TaskPlaces {
    let schema = samar_settings::caldav_settings();
    let value = |key: &str| {
        schema
            .iter()
            .find(|setting| setting.key == key)
            .map(|setting| loaded.layers.value(setting).0)
    };
    let on = |id: &str| super::modules::enabled(&loaded.config, id);
    let to_daily = value("caldav.daily-note") != Some(Value::Bool(false));
    let inbox = match value("caldav.inbox") {
        Some(Value::Text(name)) => name,
        _ => DEFAULT_INBOX.to_owned(),
    };
    let daily =
        (to_daily && on(module_ids::DAILY_NOTES)).then(|| loaded.config.periodic(Period::Day));
    let template = daily
        .as_ref()
        .and_then(|notes| notes.template.as_deref())
        .filter(|_| on(module_ids::TEMPLATES))
        .and_then(|name| {
            samar_core::read_template(vault, &loaded.config.templates_folder(), name).ok()
        })
        .and_then(silent_template);
    TaskPlaces {
        daily,
        template,
        inbox,
    }
}

/// `caldavRun()`: synchronizuje úkoly vaultu `vault_root` s kalendářem podle `request`.
/// `global_config` je cesta ke globálnímu `config.toml` aplikace.
pub fn run(
    vault_root: &str,
    global_config: &str,
    request: &CalDavRequest,
) -> FfiResult<CalDavReportDto> {
    let vault = open(vault_root)?;
    // Špatná adresa (`http://` bez `allowHttp`), chybějící uživatel nebo heslo.
    let calendar = CalDav::new(
        &request.url,
        &request.user,
        &request.password,
        request.allow_http,
    )
    .map_err(FfiError::invalid)?;
    run_with(&vault, Path::new(global_config), &calendar, request)
}

/// Vlastní běh nad libovolným kalendářem.
fn run_with(
    vault: &Vault,
    global_config: &Path,
    calendar: &dyn Calendar,
    request: &CalDavRequest,
) -> FfiResult<CalDavReportDto> {
    let now: DateTime = crate::text::parse_datetime(&request.now)?;
    let loaded = LoadedConfig::load(vault, global_config);
    if !super::modules::enabled(&loaded.config, module_ids::CALDAV) {
        return Err(sync_error("Modul Úkoly v kalendáři je vypnutý.".to_owned()));
    }
    let (task_options, mut warnings) = loaded.config.task_options();
    let statuses = super::tasks::statuses_of(&task_options, &mut warnings);
    let toggle = ToggleOptions {
        today: now.date(),
        done_date: task_options.done_date,
        cancelled_date: task_options.cancelled_date,
        new_instance: if task_options.recurrence_above {
            NewInstance::Above
        } else {
            NewInstance::Below
        },
    };
    let places = places(vault, &loaded);
    let history = super::modules::enabled(&loaded.config, module_ids::HISTORY)
        .then(|| loaded.config.history());
    // Každá poznámka jde do historie nejvýš jednou za běh.
    let kept: RefCell<BTreeSet<String>> = RefCell::new(BTreeSet::new());
    let place = |item: &Item| places.place(vault, item.due.as_deref(), now);
    let keep = |file: &str| {
        if let Some(settings) = history
            && kept.borrow_mut().insert(file.to_owned())
        {
            // Historie je pojistka navíc: její chyba běh nezastaví.
            let _ = samar_core::history::keep(vault, file, now, settings);
        }
    };
    let first_run = engine::is_first_run(vault.root(), &calendar.id());
    let dry_run = request.dry_run || (first_run && !request.first_approved);
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let report = engine::run(
        vault.root(),
        calendar,
        &Options {
            statuses,
            toggle,
            now: seconds,
            confirmed_deletes: &request.confirmed_deletes,
            dry_run,
            place: &place,
            keep: &keep,
        },
    )
    .map_err(sync_error)?;
    Ok(report_dto(report, dry_run, first_run))
}

/// `caldavDiscover()`: kalendáře pro úkoly, které má účet na serveru. Adresa může být server,
/// účet i jeden kalendář.
pub fn discover(login: &CalDavLogin) -> FfiResult<Vec<CalDavCollectionDto>> {
    let found = CalDav::discover(&login.url, &login.user, &login.password, login.allow_http)
        .map_err(sync_error)?;
    Ok(found
        .into_iter()
        .map(|collection| CalDavCollectionDto {
            url: collection.url,
            name: collection.name,
        })
        .collect())
}

/// `caldavCheck()`: ověří adresu kalendáře a přihlášení jedním dotazem; na server nic nezapíše.
pub fn check(login: &CalDavLogin) -> FfiResult<CalDavCheckDto> {
    let calendar = CalDav::new(&login.url, &login.user, &login.password, login.allow_http)
        .map_err(FfiError::invalid)?;
    let (kind, message) = match calendar.check() {
        Check::Ok => ("ok", "Připojení funguje.".to_owned()),
        Check::BadLogin => (
            "bad-login",
            "Server odmítl uživatele nebo heslo.".to_owned(),
        ),
        Check::NotTasks => (
            "not-tasks",
            "Na téhle adrese není kalendář pro úkoly. Zkus Najít kalendáře.".to_owned(),
        ),
        Check::Missing => (
            "missing",
            "Na téhle adrese žádný kalendář není. Zkontroluj ji, nebo zkus Najít kalendáře."
                .to_owned(),
        ),
        Check::Unreachable(error) => ("unreachable", error),
        Check::Unexpected(error) => ("unexpected", error),
    };
    Ok(CalDavCheckDto {
        ok: kind == "ok",
        kind: kind.to_owned(),
        message,
    })
}

/// `caldavEarlier()`: kdy se úkoly vaultu naposledy synchronizovaly a kolik mazání čeká na
/// potvrzení, podle stavového souboru. `None` = ještě nikdy.
pub fn earlier(vault_root: &str) -> FfiResult<Option<CalDavEarlierDto>> {
    let vault = open(vault_root)?;
    Ok(
        engine::earlier(vault.root()).map(|(at, held, cancels)| CalDavEarlierDto {
            at_millis: at.duration_since(UNIX_EPOCH).map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            }),
            held,
            cancels,
        }),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::sync::Mutex;

    use samar_sync::caldav::client::{Changes, Condition, Fetched, Listed, Outcome};

    use super::*;

    /// Kalendář v paměti: cesta → (položka, verze).
    #[derive(Debug, Default)]
    struct Memory {
        items: Mutex<BTreeMap<String, (String, u64)>>,
        version: Mutex<u64>,
    }

    impl Memory {
        fn texts(&self) -> Vec<String> {
            let items = self.items.lock().expect("zámek");
            items.values().map(|(text, _)| text.clone()).collect()
        }
    }

    impl Calendar for Memory {
        fn id(&self) -> String {
            "https://git.example.ts.net/cal/ukoly/".to_owned()
        }

        fn changes(&self, _token: Option<&str>) -> Result<Changes, String> {
            let items = self.items.lock().expect("zámek");
            Ok(Changes {
                token: None,
                changed: items
                    .iter()
                    .map(|(href, (_, version))| Listed {
                        href: href.clone(),
                        etag: format!("v{version}"),
                    })
                    .collect(),
                removed: Vec::new(),
                full: true,
            })
        }

        fn fetch(&self, hrefs: &[String]) -> Result<Vec<Fetched>, String> {
            let items = self.items.lock().expect("zámek");
            Ok(hrefs
                .iter()
                .filter_map(|href| {
                    let (data, version) = items.get(href)?;
                    Some(Fetched {
                        href: href.clone(),
                        etag: format!("v{version}"),
                        data: data.clone(),
                    })
                })
                .collect())
        }

        fn href_for(&self, uid: &str) -> String {
            format!("/cal/ukoly/{uid}.ics")
        }

        fn put(
            &self,
            href: &str,
            data: &str,
            _condition: Condition<'_>,
        ) -> Result<Outcome, String> {
            let mut version = self.version.lock().expect("zámek");
            *version += 1;
            self.items
                .lock()
                .expect("zámek")
                .insert(href.to_owned(), (data.to_owned(), *version));
            Ok(Outcome::Done(Some(format!("v{version}"))))
        }

        fn delete(&self, href: &str, _etag: &str) -> Result<Outcome, String> {
            self.items.lock().expect("zámek").remove(href);
            Ok(Outcome::Done(None))
        }
    }

    fn request(first_approved: bool) -> CalDavRequest {
        CalDavRequest {
            url: "https://git.example.ts.net/cal/ukoly/".to_owned(),
            user: "User".to_owned(),
            password: "heslo".to_owned(),
            allow_http: false,
            confirmed_deletes: Vec::new(),
            first_approved,
            dry_run: false,
            now: "2026-12-17T08:30:00".to_owned(),
        }
    }

    #[test]
    fn the_first_run_is_only_a_plan_until_approved() {
        let dir = tempfile::tempdir().expect("složka");
        fs::write(dir.path().join("Plan.md"), "- [ ] Nákup 📅 2027-01-05\n").expect("zápis");
        let vault = Vault::open(dir.path()).expect("vault");
        let global = dir.path().join("neni.toml");
        let calendar = Memory::default();

        let plan = run_with(&vault, &global, &calendar, &request(false)).expect("plán");
        assert!(plan.dry_run && plan.first_run);
        assert_eq!(plan.uploaded, 1);
        assert!(calendar.texts().is_empty());
        assert_eq!(earlier(&dir.path().to_string_lossy()).expect("stav"), None);

        let first = run_with(&vault, &global, &calendar, &request(true)).expect("první běh");
        assert!(!first.dry_run && first.first_run);
        assert_eq!((first.uploaded, first.errors.len()), (1, 0), "{first:?}");
        assert!(calendar.texts()[0].contains("SUMMARY:Nákup"));

        let second = run_with(&vault, &global, &calendar, &request(false)).expect("další běh");
        assert!(!second.dry_run && !second.first_run);
        assert_eq!(second.uploaded, 0);
        let state = earlier(&dir.path().to_string_lossy())
            .expect("stav")
            .expect("po běhu existuje");
        assert!(state.at_millis > 0 && state.held == 0 && !state.cancels);
    }

    #[test]
    fn a_task_made_in_the_service_lands_in_the_inbox_of_the_vault() {
        let dir = tempfile::tempdir().expect("složka");
        fs::write(dir.path().join("Plan.md"), "- [ ] Nákup 📅 2027-01-05\n").expect("zápis");
        let vault = Vault::open(dir.path()).expect("vault");
        let global = dir.path().join("config.toml");
        // Denní poznámky vypnuté: úkol ze služby jde do sběrné poznámky z nastavení.
        fs::write(
            &global,
            "[caldav]\ndaily-note = false\ninbox = \"Schránka\"\n",
        )
        .expect("zápis");
        let calendar = Memory::default();
        run_with(&vault, &global, &calendar, &request(true)).expect("první běh");
        let made = calendar.texts()[0]
            .replace("SUMMARY:Nákup", "SUMMARY:Zavolat")
            .replace("UID:", "UID:x");
        calendar
            .items
            .lock()
            .expect("zámek")
            .insert("/cal/ukoly/novy.ics".to_owned(), (made, 99));
        let report = run_with(&vault, &global, &calendar, &request(false)).expect("běh");
        assert_eq!(report.added_local, 1, "{report:?}");
        let inbox = fs::read_to_string(dir.path().join("Schránka.md")).expect("sběrná poznámka");
        assert!(
            inbox.starts_with("# Schránka\n") && inbox.contains("Zavolat"),
            "{inbox}"
        );
    }

    #[test]
    fn bad_requests_have_their_codes() {
        let missing = run("/neexistuje/vault", "", &request(true)).map_err(|e| e.code);
        assert_eq!(missing.err(), Some(ErrorCode::NotFound));
        let dir = tempfile::tempdir().expect("složka");
        let root = dir.path().to_string_lossy().into_owned();
        let http = CalDavRequest {
            url: "http://git.example.ts.net/cal/".to_owned(),
            ..request(true)
        };
        assert_eq!(
            run(&root, "", &http).map_err(|e| e.code).err(),
            Some(ErrorCode::InvalidArgument)
        );
        assert_eq!(
            run("", "", &request(true)).map_err(|e| e.code).err(),
            Some(ErrorCode::InvalidArgument)
        );
        let vault = Vault::open(dir.path()).expect("vault");
        let wrong_time = CalDavRequest {
            now: "včera".to_owned(),
            ..request(true)
        };
        let failed = run_with(&vault, Path::new(""), &Memory::default(), &wrong_time);
        assert_eq!(
            failed.map_err(|e| e.code).err(),
            Some(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn a_switched_off_module_does_not_run() {
        let dir = tempfile::tempdir().expect("složka");
        let vault = Vault::open(dir.path()).expect("vault");
        let global = dir.path().join("config.toml");
        fs::write(&global, "[modules]\ncaldav = false\n").expect("zápis");
        let failed = run_with(&vault, &global, &Memory::default(), &request(true));
        assert_eq!(failed.map_err(|e| e.code).err(), Some(ErrorCode::Sync));
    }

    #[test]
    fn requests_parse_from_the_kotlin_json() {
        let json = r#"{"url":"https://git.example.ts.net/cal/","user":"User","password":"x",
            "allowHttp":false,"confirmedDeletes":["/cal/a.ics"],"firstApproved":true,
            "dryRun":false,"now":"2026-12-17T08:30:00"}"#;
        let parsed: CalDavRequest = serde_json::from_str(json).expect("JSON");
        assert!(parsed.first_approved);
        assert_eq!(parsed.confirmed_deletes, ["/cal/a.ics"]);
        let login: CalDavLogin = serde_json::from_str(
            r#"{"url":"https://git.example.ts.net","user":"User","password":"x"}"#,
        )
        .expect("JSON");
        assert!(!login.allow_http);
    }
}
