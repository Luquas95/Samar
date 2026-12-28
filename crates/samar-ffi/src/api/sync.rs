//! Synchronizace WebDAV (`samar-sync`). Běží na pozadí (WorkManager), blokuje vlákno.
//!
//! Nepotřebuje otevřený vault (handle): pracovník WorkManageru synchronizuje složku podle cesty.
//! Po běhu má Kotlin zavolat `syncIndex` u otevřeného vaultu a znovu načíst otevřené poznámky,
//! které se změnily (`checkExternal`).
//!
//! Postup je stejný jako na desktopu (`samar-app/src/app/sync.rs`): identita úložiště
//! `engine::remote_id`, první běh s úložištěm jen jako plán, dokud ho uživatel nepotvrdí.

use std::path::Path;

use samar_sync::crypto::Cipher;
use samar_sync::engine::{self, Options, Remote, Report};
use samar_sync::plan::Action;
use samar_sync::webdav::WebDav;

use crate::dto::{SyncActionDto, SyncReportDto, SyncRequest};
use crate::error::{ErrorCode, FfiError, FfiResult};

fn sync_error(message: String) -> FfiError {
    FfiError::new(ErrorCode::Sync, message)
}

fn action_dto(action: &Action) -> SyncActionDto {
    let name = match action {
        Action::Upload(_) => "upload",
        Action::Download(_) => "download",
        Action::DeleteLocal(_) => "delete-local",
        Action::DeleteRemote(_) => "delete-remote",
        Action::Merge(_) => "merge",
        Action::Compare(_) => "compare",
        Action::Forget(_) => "forget",
    };
    SyncActionDto {
        action: name.to_owned(),
        path: action.path().to_owned(),
    }
}

fn report_dto(report: Report, dry_run: bool, first_run: bool) -> SyncReportDto {
    SyncReportDto {
        dry_run,
        first_run,
        uploaded: report.uploaded,
        downloaded: report.downloaded,
        merged: report.merged,
        deleted_local: report.deleted_local,
        deleted_remote: report.deleted_remote,
        conflicts: report.conflicts,
        errors: report.errors,
        plan: report.plan.iter().map(action_dto).collect(),
        held_deletes: report.held_deletes,
        trash_removed: report.trash_removed,
    }
}

/// `syncRun()`: synchronizuje složku `vault_root` se serverem WebDAV podle `request`.
pub fn run(vault_root: &str, request: SyncRequest) -> FfiResult<SyncReportDto> {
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
    // Špatná adresa (`http://` bez `allowHttp`), chybějící uživatel nebo heslo.
    let remote = WebDav::new(
        &request.url,
        &request.user,
        &request.password,
        request.allow_http,
    )
    .map_err(FfiError::invalid)?;
    run_with(root, &remote, &request)
}

/// Vlastní běh nad libovolným úložištěm (v testech paměť). První synchronizace s úložištěm bez
/// `firstApproved` proběhne jen jako plán, stejně jako na desktopu.
fn run_with(root: &Path, remote: &dyn Remote, request: &SyncRequest) -> FfiResult<SyncReportDto> {
    let cipher = request
        .passphrase
        .as_deref()
        .map(Cipher::new)
        .transpose()
        .map_err(sync_error)?;
    let remote_id = engine::remote_id(&request.url);
    let first_run = engine::is_first_run(root, &remote_id);
    let dry_run = request.dry_run || (first_run && !request.first_approved);
    let report = engine::sync(
        root,
        remote,
        &Options {
            cipher: cipher.as_ref(),
            skip: &request.skip,
            remote_id: &remote_id,
            now: &request.now,
            confirmed_deletes: &request.confirmed_deletes,
            dry_run,
            settings: request.settings,
        },
    )
    .map_err(sync_error)?;
    Ok(report_dto(report, dry_run, first_run))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use samar_sync::engine::RemoteMeta;

    use super::*;

    /// Úložiště v paměti: cesta → (obsah, verze).
    #[derive(Debug, Default)]
    struct Memory {
        files: Mutex<BTreeMap<String, (Vec<u8>, u64)>>,
        version: Mutex<u64>,
    }

    impl Remote for Memory {
        fn list(&self) -> Result<BTreeMap<String, RemoteMeta>, String> {
            Ok(self
                .files
                .lock()
                .expect("zámek")
                .iter()
                .map(|(path, (data, version))| {
                    (
                        path.clone(),
                        RemoteMeta {
                            etag: format!("v{version}"),
                            size: data.len() as u64,
                        },
                    )
                })
                .collect())
        }

        fn get(&self, path: &str) -> Result<Vec<u8>, String> {
            self.files
                .lock()
                .expect("zámek")
                .get(path)
                .map(|(data, _)| data.clone())
                .ok_or_else(|| format!("{path} není"))
        }

        fn put(&self, path: &str, data: &[u8]) -> Result<String, String> {
            let mut version = self.version.lock().expect("zámek");
            *version += 1;
            self.files
                .lock()
                .expect("zámek")
                .insert(path.to_owned(), (data.to_vec(), *version));
            Ok(format!("v{version}"))
        }

        fn delete(&self, path: &str) -> Result<(), String> {
            self.files.lock().expect("zámek").remove(path);
            Ok(())
        }
    }

    fn request(first_approved: bool) -> SyncRequest {
        SyncRequest {
            url: "https://git.example.ts.net/dav/projekty/".to_owned(),
            user: "User".to_owned(),
            password: "heslo".to_owned(),
            allow_http: false,
            passphrase: None,
            skip: Vec::new(),
            confirmed_deletes: Vec::new(),
            first_approved,
            dry_run: false,
            now: "2026-12-17 08-30".to_owned(),
            settings: true,
        }
    }

    #[test]
    fn the_first_run_is_only_a_plan_until_approved() {
        let dir = tempfile::tempdir().expect("složka");
        std::fs::write(dir.path().join("a.md"), "A").expect("zápis");
        let remote = Memory::default();

        let plan = run_with(dir.path(), &remote, &request(false)).expect("plán");
        assert!(plan.dry_run && plan.first_run);
        assert_eq!(plan.uploaded, 0);
        assert_eq!(plan.plan.len(), 1);
        assert_eq!(
            (plan.plan[0].action.as_str(), plan.plan[0].path.as_str()),
            ("upload", "a.md")
        );
        assert!(remote.files.lock().expect("zámek").is_empty());

        let first = run_with(dir.path(), &remote, &request(true)).expect("první běh");
        assert!(!first.dry_run && first.first_run);
        assert_eq!((first.uploaded, first.errors.len()), (1, 0), "{first:?}");

        let second = run_with(dir.path(), &remote, &request(false)).expect("další běh");
        assert!(!second.dry_run && !second.first_run);
        assert_eq!(second.uploaded, 0);
    }

    #[test]
    fn bad_requests_have_their_codes() {
        let missing = run("/neexistuje/vault", request(true)).map_err(|e| e.code);
        assert_eq!(missing.err(), Some(ErrorCode::NotFound));
        let dir = tempfile::tempdir().expect("složka");
        let root = dir.path().to_string_lossy().into_owned();
        let http = SyncRequest {
            url: "http://git.example.ts.net/dav/".to_owned(),
            ..request(true)
        };
        assert_eq!(
            run(&root, http).map_err(|e| e.code).err(),
            Some(ErrorCode::InvalidArgument)
        );
        assert_eq!(
            run("", request(true)).map_err(|e| e.code).err(),
            Some(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn requests_parse_from_the_kotlin_json() {
        let json = r#"{"url":"https://git.example.ts.net/dav/","user":"User","password":"x",
            "allowHttp":false,"passphrase":null,"skip":[".obsidian"],"confirmedDeletes":[],
            "firstApproved":true,"dryRun":false,"now":"2026-12-17 08-30"}"#;
        let parsed: SyncRequest = serde_json::from_str(json).expect("JSON");
        assert!(parsed.first_approved);
        assert_eq!(parsed.skip, [".obsidian"]);
        assert_eq!(parsed.passphrase, None);
    }
}
