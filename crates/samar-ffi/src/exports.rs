//! Exporty JNI: jedna funkce `Java_…` na každou `external fun` v `SamarCore.kt`
//! (`io.github.luquas95.samar.core.SamarCore`, metody `@JvmStatic`, druhý argument je třída).
//!
//! Každý export jen přečte argumenty a zavolá čistou funkci z [`crate::api`] přes obal
//! z [`crate::bridge`] (převod výsledku, výjimka `SamarException`, ochrana před panikou).
//! Pořadí a jména odpovídají internímu dokumentu FFI.
//!
//! **Výjimka z `unsafe_code = "deny"`:** JVM hledá nativní metody podle nezměněného jména
//! symbolu, takže exporty potřebují `#[unsafe(no_mangle)]` (v edici 2024 nebezpečný atribut,
//! na který lint `unsafe_code` upozorní). Povoluje se jen u těchto funkcí (`#[allow(unsafe_code)]`
//! u každé zvlášť), nikde jinde v crate; žádný blok `unsafe` tu není. `non_snake_case` kvůli
//! jménům podle specifikace JNI.

use jni::EnvUnowned;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};

use crate::{api, bridge, handle};

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_version<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |_env| Ok(api::vault::version()))
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_openVault<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    root: JString<'local>,
    cache_dir: JString<'local>,
    global_config: JString<'local>,
) -> jlong {
    bridge::long(&mut env, |env| {
        let root = bridge::string(env, &root)?;
        let cache_dir = bridge::string(env, &cache_dir)?;
        let global_config = bridge::string(env, &global_config)?;
        api::vault::open(&root, &cache_dir, &global_config)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_closeVault<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) {
    bridge::unit(&mut env, |_env| {
        handle::remove(handle);
        Ok(())
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_vaultInfo<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| api::vault::info(&*handle::get(handle)?))
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_syncIndex<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    rebuild: jboolean,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        api::vault::sync_index(&*handle::get(handle)?, rebuild)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_tree<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    expanded_json: JString<'local>,
    sort: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let expanded_json: Vec<String> = bridge::from_json(env, &expanded_json)?;
        let sort = bridge::string(env, &sort)?;
        api::vault::tree(&*handle::get(handle)?, expanded_json, &sort)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_listFolders<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        api::vault::list_folders(&*handle::get(handle)?)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_readNote<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::notes::read(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_saveNote<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    text: JString<'local>,
    overwrite: jboolean,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let text = bridge::string(env, &text)?;
        api::notes::save(&*handle::get(handle)?, &path, &text, overwrite)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_checkExternal<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::notes::check_external(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_createNote<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::notes::create(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_createFolder<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) {
    bridge::unit(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::notes::create_folder(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_planRename<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    from: JString<'local>,
    to: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let from = bridge::string(env, &from)?;
        let to = bridge::string(env, &to)?;
        api::notes::plan_rename(&*handle::get(handle)?, &from, &to)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_renameEntry<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    from: JString<'local>,
    to: JString<'local>,
    update_links: jboolean,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let from = bridge::string(env, &from)?;
        let to = bridge::string(env, &to)?;
        api::notes::rename(&*handle::get(handle)?, &from, &to, update_links)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_trashEntry<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) {
    bridge::unit(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::notes::trash(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_deletesDirectly<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        Ok(api::notes::deletes_directly(&*handle::get(handle)?))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_quickSwitch<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    query: JString<'local>,
    limit: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let query = bridge::string(env, &query)?;
        let limit = bridge::count(limit)?;
        api::search::quick_switch(&*handle::get(handle)?, &query, limit)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_search<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    query: JString<'local>,
    limit: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let query = bridge::string(env, &query)?;
        let limit = bridge::count(limit)?;
        api::search::search(&*handle::get(handle)?, &query, limit)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_highlight<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let text = bridge::string(env, &text)?;
        Ok(api::editor::highlight(&text))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_completionAt<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
    cursor: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let text = bridge::string(env, &text)?;
        let cursor = bridge::count(cursor)?;
        Ok(api::editor::completion_at(&text, cursor))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_suggestLinks<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    query: JString<'local>,
    limit: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let query = bridge::string(env, &query)?;
        let limit = bridge::count(limit)?;
        api::links::suggest_links(&*handle::get(handle)?, &query, limit)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_suggestTags<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    query: JString<'local>,
    limit: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let query = bridge::string(env, &query)?;
        let limit = bridge::count(limit)?;
        api::links::suggest_tags(&*handle::get(handle)?, &query, limit)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_linkAt<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    text: JString<'local>,
    cursor: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let text = bridge::string(env, &text)?;
        let cursor = bridge::count(cursor)?;
        api::links::link_at(&*handle::get(handle)?, &path, &text, cursor)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_backlinks<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::links::backlinks(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_outgoingLinks<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::links::outgoing(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_tags<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| api::links::tags(&*handle::get(handle)?))
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_notesWithTag<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    tag: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let tag = bridge::string(env, &tag)?;
        api::links::notes_with_tag(&*handle::get(handle)?, &tag)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_properties<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let text = bridge::string(env, &text)?;
        Ok(api::editor::properties(&text))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_setProperty<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
    key: JString<'local>,
    kind: JString<'local>,
    input: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let text = bridge::string(env, &text)?;
        let key = bridge::string(env, &key)?;
        let kind = bridge::string(env, &kind)?;
        let input = bridge::opt_string(env, &input)?;
        api::editor::set_property(&text, &key, &kind, input.as_deref())
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_toggleTask<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    text: JString<'local>,
    line: jint,
    today: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let text = bridge::string(env, &text)?;
        let line = bridge::count(line)?;
        let today = bridge::string(env, &today)?;
        api::tasks::toggle_task(&*handle::get(handle)?, &text, line, &today)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_toggleTaskInFile<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    line: jint,
    expected_text: JString<'local>,
    today: JString<'local>,
) {
    bridge::unit(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let line = bridge::count(line)?;
        let expected_text = bridge::string(env, &expected_text)?;
        let today = bridge::string(env, &today)?;
        api::tasks::toggle_task_in_file(&*handle::get(handle)?, &path, line, &expected_text, &today)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_runTaskQuery<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    source: JString<'local>,
    note_path: JString<'local>,
    today: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let source = bridge::string(env, &source)?;
        let note_path = bridge::opt_string(env, &note_path)?;
        let today = bridge::string(env, &today)?;
        api::tasks::run_query(
            &*handle::get(handle)?,
            &source,
            note_path.as_deref(),
            &today,
        )
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_periodicNote<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    period: JString<'local>,
    date: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let period = bridge::string(env, &period)?;
        let date = bridge::string(env, &date)?;
        api::templates::periodic_note(&*handle::get(handle)?, &period, &date)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_periodicMonth<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    month: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let month = bridge::string(env, &month)?;
        api::templates::periodic_month(&*handle::get(handle)?, &month)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_listTemplates<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        api::templates::list_templates(&*handle::get(handle)?)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_templateQuestions<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    name: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let name = bridge::string(env, &name)?;
        api::templates::template_questions(&*handle::get(handle)?, &name)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_renderTemplate<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    name: JString<'local>,
    note_path: JString<'local>,
    now: JString<'local>,
    answers_json: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let name = bridge::string(env, &name)?;
        let note_path = bridge::string(env, &note_path)?;
        let now = bridge::string(env, &now)?;
        let answers_json: std::collections::BTreeMap<String, String> =
            bridge::from_json(env, &answers_json)?;
        api::templates::render_template(
            &*handle::get(handle)?,
            &name,
            &note_path,
            &now,
            answers_json,
        )
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_readConfig<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    scope: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let scope = bridge::string(env, &scope)?;
        api::settings::read_config(&*handle::get(handle)?, &scope)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_writeSetting<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    scope: JString<'local>,
    key: JString<'local>,
    value_json: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let scope = bridge::string(env, &scope)?;
        let key = bridge::string(env, &key)?;
        let value_json: serde_json::Value = bridge::from_json(env, &value_json)?;
        api::settings::write_setting(&*handle::get(handle)?, &scope, &key, &value_json)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_editorOptions<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        Ok(api::settings::editor_options(&*handle::get(handle)?))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_settingsSchema<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        Ok(api::settings::settings_schema(&*handle::get(handle)?))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_homepage<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        Ok(api::settings::homepage(&*handle::get(handle)?))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_newNoteFolder<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    current: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let current = bridge::opt_string(env, &current)?;
        Ok(api::settings::new_note_folder(
            &*handle::get(handle)?,
            current.as_deref(),
        ))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_syncRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    vault_root: JString<'local>,
    request_json: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let vault_root = bridge::string(env, &vault_root)?;
        let request_json: crate::dto::SyncRequest = bridge::from_json(env, &request_json)?;
        api::sync::run(&vault_root, request_json)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_caldavRun<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    vault_root: JString<'local>,
    global_config: JString<'local>,
    request_json: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let vault_root = bridge::string(env, &vault_root)?;
        let global_config = bridge::string(env, &global_config)?;
        let request: crate::dto::CalDavRequest = bridge::from_json(env, &request_json)?;
        api::caldav::run(&vault_root, &global_config, &request)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_caldavDiscover<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    login_json: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let login: crate::dto::CalDavLogin = bridge::from_json(env, &login_json)?;
        api::caldav::discover(&login)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_caldavCheck<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    login_json: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let login: crate::dto::CalDavLogin = bridge::from_json(env, &login_json)?;
        api::caldav::check(&login)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_caldavEarlier<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    vault_root: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let vault_root = bridge::string(env, &vault_root)?;
        api::caldav::earlier(&vault_root)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_renderMermaid<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    source: JString<'local>,
    theme_json: JString<'local>,
    scale: jfloat,
) -> JByteArray<'local> {
    bridge::bytes(&mut env, |env| {
        let source = bridge::string(env, &source)?;
        let theme: crate::dto::DiagramThemeDto = bridge::from_json(env, &theme_json)?;
        api::render::mermaid(&source, &theme, scale)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_renderMath<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    latex: JString<'local>,
    display: jboolean,
    font_size: jfloat,
    color_argb: jint,
    scale: jfloat,
) -> JByteArray<'local> {
    bridge::bytes(&mut env, |env| {
        let latex = bridge::string(env, &latex)?;
        api::render::math(&latex, display, font_size, color_argb, scale)
    })
}

// --- Koš a historie verzí (45–53) ---------------------------------------------------------

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_deletedItems<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        Ok(api::maintenance::deleted_items(&*handle::get(handle)?))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_restoreTrashed<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::maintenance::restore_trashed(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_purgeTrashed<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) {
    bridge::unit(&mut env, |env| {
        let path = bridge::opt_string(env, &path)?;
        api::maintenance::purge_trashed(&*handle::get(handle)?, path.as_deref())
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_restoreOrphan<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::maintenance::restore_orphan(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_forgetHistory<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) {
    bridge::unit(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        api::maintenance::forget_history(&*handle::get(handle)?, &path)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_noteVersions<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        Ok(api::maintenance::note_versions(
            &*handle::get(handle)?,
            &path,
        ))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_readVersion<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    time: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let time = bridge::string(env, &time)?;
        api::maintenance::read_version(&*handle::get(handle)?, &path, &time)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_recordVersion<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    previous: JString<'local>,
    text: JString<'local>,
    now: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let previous = bridge::opt_string(env, &previous)?;
        let text = bridge::string(env, &text)?;
        let now = bridge::string(env, &now)?;
        api::maintenance::record_version(
            &*handle::get(handle)?,
            &path,
            previous.as_deref(),
            &text,
            &now,
        )
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_diffLines<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    old: JString<'local>,
    new: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let old = bridge::string(env, &old)?;
        let new = bridge::string(env, &new)?;
        Ok(api::maintenance::diff_lines(&old, &new))
    })
}

// --- Moduly (54–55) ----------------------------------------------------------------------

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_modules<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        Ok(api::modules::modules(&*handle::get(handle)?))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_setModule<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    id: JString<'local>,
    enabled: jboolean,
    force: jboolean,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let id = bridge::string(env, &id)?;
        api::modules::set_module(&*handle::get(handle)?, &id, enabled, force)
    })
}

// --- Čtení, osnova, export (56–59) -------------------------------------------------------

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_readingHtml<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    text: JString<'local>,
    theme_json: JString<'local>,
    color_argb: jint,
    today: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let text = bridge::string(env, &text)?;
        let theme: crate::dto::DiagramThemeDto = bridge::from_json(env, &theme_json)?;
        let today = bridge::string(env, &today)?;
        api::reading::reading_html(
            &*handle::get(handle)?,
            &path,
            &text,
            &theme,
            color_argb,
            &today,
        )
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_headings<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let text = bridge::string(env, &text)?;
        Ok(api::reading::headings(&text))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_exportHtml<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    text: JString<'local>,
    today: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let text = bridge::string(env, &text)?;
        let today = bridge::string(env, &today)?;
        api::reading::export_html(&*handle::get(handle)?, &path, &text, &today)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_exportPdf<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    text: JString<'local>,
    today: JString<'local>,
) -> JByteArray<'local> {
    bridge::bytes(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let text = bridge::string(env, &text)?;
        let today = bridge::string(env, &today)?;
        api::reading::export_pdf(&*handle::get(handle)?, &path, &text, &today)
    })
}

// --- Přílohy a zmínky (60–61) --------------------------------------------------------------

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_importAttachment<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    note_path: JString<'local>,
    source_path: JString<'local>,
    file_name: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let note_path = bridge::string(env, &note_path)?;
        let source_path = bridge::string(env, &source_path)?;
        let file_name = bridge::string(env, &file_name)?;
        api::attachments::import_attachment(
            &*handle::get(handle)?,
            &note_path,
            &source_path,
            &file_name,
        )
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_unlinkedMentions<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    limit: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let limit = usize::try_from(limit).unwrap_or(0);
        api::attachments::unlinked_mentions(&*handle::get(handle)?, &path, limit)
    })
}

// --- Plocha Domů (63–69, kontrakt 4) -------------------------------------------------------

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_dashboardRead<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    name: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let name = bridge::string(env, &name)?;
        api::dashboard::read(&*handle::get(handle)?, &name)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_dashboardEdit<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    name: JString<'local>,
    op_json: JString<'local>,
    save: jboolean,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let name = bridge::string(env, &name)?;
        let op: api::dashboard::DashboardOp = bridge::from_json(env, &op_json)?;
        api::dashboard::edit(&*handle::get(handle)?, &name, op, save)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_recentNotes<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    limit: jint,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        api::dashboard::recent_notes(&*handle::get(handle)?, bridge::count(limit)?)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_noteExcerpt<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    note: JString<'local>,
    heading: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let note = bridge::string(env, &note)?;
        let heading = bridge::opt_string(env, &heading)?;
        api::dashboard::note_excerpt(&*handle::get(handle)?, &note, heading.as_deref())
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_noteBlock<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    note: JString<'local>,
    index: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let note = bridge::string(env, &note)?;
        api::dashboard::note_block(&*handle::get(handle)?, &note, bridge::count(index)?)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_appendToNote<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    path: JString<'local>,
    text: JString<'local>,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let path = bridge::string(env, &path)?;
        let text = bridge::string(env, &text)?;
        api::dashboard::append_to_note(&*handle::get(handle)?, &path, &text)
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_startupPage<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) -> JString<'local> {
    bridge::json(&mut env, |_env| {
        Ok(api::dashboard::startup_page(&*handle::get(handle)?))
    })
}

#[allow(unsafe_code, non_snake_case)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_luquas95_samar_core_SamarCore_localGraph<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    center: JString<'local>,
    depth: jint,
) -> JString<'local> {
    bridge::json(&mut env, |env| {
        let center = bridge::string(env, &center)?;
        api::graph::local_graph(&*handle::get(handle)?, &center, i64::from(depth))
    })
}
