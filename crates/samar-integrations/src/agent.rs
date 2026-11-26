//! AI agenti jako podproces: Claude Code, Codex a OpenCode se spouštějí v nejinteraktivnějším
//! režimu s promptem jako argumentem, s vaultem jako pracovním adresářem. Výstup se sbírá na
//! pozadí a čte se bez blokování. Příkaz se nikdy nespouští přes shell (prompt je jeden argument).

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Nejvíc bajtů výstupu, které se uchovají.
const MAX_OUTPUT: usize = 1024 * 1024;

/// Podporovaný agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    Claude,
    Codex,
    OpenCode,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Claude, Provider::Codex, Provider::OpenCode];

    pub fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::OpenCode => "opencode",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
            Provider::OpenCode => "OpenCode",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Výchozí příkaz; `{prompt}` se nahradí zadáním.
    pub fn default_command(self) -> &'static str {
        match self {
            Provider::Claude => "claude -p {prompt}",
            Provider::Codex => "codex exec {prompt}",
            Provider::OpenCode => "opencode run {prompt}",
        }
    }
}

/// Konfigurace agentů uložená přímo ve vaultu (hooky, příkazy, servery MCP). Agent spuštěný
/// ve vaultu ji načte a může podle ní spouštět programy, proto se bere jako nedůvěryhodná.
const PROJECT_CONFIG: [&str; 6] = [
    ".claude",
    ".codex",
    ".opencode",
    "opencode.json",
    "opencode.jsonc",
    ".mcp.json",
];

/// Které soubory a složky s konfigurací agentů leží v `cwd` a v jeho nadřazených složkách (agent
/// je hledá i tam). Domovská složka uživatele se přeskakuje: jeho vlastní `~/.claude` je důvěryhodné.
/// Symbolické odkazy (i rozbité) se počítají. Vrací cesty ke nalezeným položkám.
pub fn project_config(cwd: &Path) -> Vec<String> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let mut found = Vec::new();
    for dir in cwd.ancestors() {
        if home.as_deref() == Some(dir) {
            break;
        }
        for name in PROJECT_CONFIG {
            let path = dir.join(name);
            if std::fs::symlink_metadata(&path).is_ok() {
                found.push(path.display().to_string());
            }
        }
    }
    found
}

/// Program s argumenty, připravený ke spuštění.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub program: String,
    pub args: Vec<String>,
}

/// Rozdělí šablonu příkazu na slova (mezery, dvojité uvozovky a `\` před uvozovkou) a dosadí
/// prompt za `{prompt}`; chybí-li zástupce, připojí se prompt jako poslední argument.
pub fn invocation(template: &str, prompt: &str) -> Result<Invocation, String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut quoted = false;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                in_word = true;
            }
            '\\' if quoted && chars.peek() == Some(&'"') => {
                current.push('"');
                chars.next();
            }
            c if c.is_whitespace() && !quoted => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            c => {
                current.push(c);
                in_word = true;
            }
        }
    }
    if quoted {
        return Err("V příkazu chybí koncová uvozovka.".to_owned());
    }
    if in_word {
        words.push(current);
    }
    let mut args: Vec<String> = Vec::new();
    let mut used = false;
    let mut iter = words.into_iter();
    let program = iter
        .next()
        .ok_or_else(|| "Příkaz agenta je prázdný.".to_owned())?;
    for word in iter {
        if word.contains("{prompt}") {
            used = true;
            args.push(word.replace("{prompt}", prompt));
        } else {
            args.push(word);
        }
    }
    if program.contains("{prompt}") {
        return Err("Zadání nesmí být název programu.".to_owned());
    }
    if !used {
        args.push(prompt.to_owned());
    }
    Ok(Invocation { program, args })
}

/// Jak skončil běh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// Návratový kód 0.
    Ok,
    /// Jiný návratový kód.
    Failed(i32),
    /// Zastaveno uživatelem.
    Stopped,
    /// Program se nepodařilo spustit nebo čekání selhalo.
    Error(String),
}

#[derive(Debug, Default)]
struct Shared {
    output: String,
    done: Option<Done>,
    stopped: bool,
}

/// Běžící (nebo skončený) agent.
#[derive(Debug, Clone)]
pub struct Run {
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Option<Child>>>,
}

fn append(shared: &Mutex<Shared>, bytes: &[u8]) {
    if let Ok(mut shared) = shared.lock()
        && shared.output.len() < MAX_OUTPUT
    {
        shared.output.push_str(&String::from_utf8_lossy(bytes));
    }
}

fn pump(
    mut source: impl Read + Send + 'static,
    shared: Arc<Mutex<Shared>>,
    alive: Arc<AtomicUsize>,
) {
    alive.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(read) = source.read(&mut buffer) {
            if read == 0 {
                break;
            }
            append(&shared, &buffer[..read]);
        }
        alive.fetch_sub(1, Ordering::SeqCst);
    });
}

impl Run {
    /// Spustí `invocation` v adresáři `cwd` (bez vstupu, výstup i chyby se sbírají).
    pub fn spawn(invocation: &Invocation, cwd: &Path) -> Result<Run, String> {
        let mut child = Command::new(&invocation.program)
            .args(&invocation.args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!(
                    "Program „{}“ se nepodařilo spustit: {e}",
                    invocation.program
                )
            })?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let alive = Arc::new(AtomicUsize::new(0));
        if let Some(out) = child.stdout.take() {
            pump(out, Arc::clone(&shared), Arc::clone(&alive));
        }
        if let Some(err) = child.stderr.take() {
            pump(err, Arc::clone(&shared), Arc::clone(&alive));
        }
        let child = Arc::new(Mutex::new(Some(child)));
        let waiter_child = Arc::clone(&child);
        let waiter_shared = Arc::clone(&shared);
        let alive_for_waiter = Arc::clone(&alive);
        std::thread::spawn(move || {
            loop {
                let status = match waiter_child.lock() {
                    Ok(mut guard) => match guard.as_mut() {
                        Some(child) => child.try_wait(),
                        None => return,
                    },
                    Err(_) => return,
                };
                let done = match status {
                    Ok(None) => {
                        std::thread::sleep(Duration::from_millis(50));
                        continue;
                    }
                    Ok(Some(status)) => match status.code() {
                        Some(0) => Done::Ok,
                        Some(code) => Done::Failed(code),
                        None => Done::Stopped,
                    },
                    Err(error) => Done::Error(error.to_string()),
                };
                // Výstup z trubek se dočte (nejdéle vteřinu; potomek může trubku držet dál).
                for _ in 0..100 {
                    if alive_for_waiter.load(Ordering::SeqCst) == 0 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if let Ok(mut shared) = waiter_shared.lock() {
                    shared.done = Some(if shared.stopped { Done::Stopped } else { done });
                }
                return;
            }
        });
        Ok(Run { shared, child })
    }

    /// Dosavadní výstup a stav (`None` = ještě běží).
    pub fn snapshot(&self) -> (String, Option<Done>) {
        match self.shared.lock() {
            Ok(shared) => (shared.output.clone(), shared.done.clone()),
            Err(_) => (
                String::new(),
                Some(Done::Error("Výstup agenta není dostupný.".into())),
            ),
        }
    }

    /// Zastaví proces.
    pub fn stop(&self) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.stopped = true;
        }
        if let Ok(mut guard) = self.child.lock()
            && let Some(child) = guard.as_mut()
        {
            let _ = child.kill();
        }
    }
}

/// Zadání pro přepsání textu: pokyn a text; agent má vrátit jen výsledek.
pub fn rewrite_prompt(instruction: &str, text: &str) -> String {
    format!(
        "{instruction}\n\nOdpověz pouze výsledným textem v Markdownu, bez úvodu a vysvětlování.\n\n---\n{text}\n---"
    )
}

/// Očistí odpověď agenta: odstraní jediný obalující blok kódu a okolní prázdné řádky.
pub fn clean_answer(output: &str) -> String {
    let trimmed = output.trim();
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed.to_owned();
    };
    let Some((_, body)) = rest.split_once('\n') else {
        return trimmed.to_owned();
    };
    match body.trim_end().strip_suffix("```") {
        Some(inner) if !inner.contains("```") => inner.trim().to_owned(),
        _ => trimmed.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(run: &Run) -> (String, Done) {
        for _ in 0..200 {
            let (output, done) = run.snapshot();
            if let Some(done) = done {
                return (output, done);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("agent neskončil");
    }

    #[test]
    fn templates_split_into_words_with_the_prompt_as_one_argument() {
        let inv =
            invocation("claude -p {prompt}", "napiš \"ahoj\" světe; rm -rf /").expect("platné");
        assert_eq!(inv.program, "claude");
        assert_eq!(inv.args, ["-p", "napiš \"ahoj\" světe; rm -rf /"]);
        let quoted = invocation(r#"tool --name "a b" {prompt}"#, "x").expect("platné");
        assert_eq!(quoted.args, ["--name", "a b", "x"]);
        // Bez zástupce se prompt připojí na konec.
        assert_eq!(
            invocation("agent run", "p").expect("platné").args,
            ["run", "p"]
        );
        // Zástupce uvnitř slova.
        assert_eq!(
            invocation("t --msg={prompt}", "p").expect("platné").args,
            ["--msg=p"]
        );
    }

    #[test]
    fn broken_templates_are_refused() {
        assert!(invocation("", "x").is_err());
        assert!(invocation("   ", "x").is_err());
        assert!(invocation("cmd \"neukončeno", "x").is_err());
        assert!(invocation("{prompt}", "x").is_err());
    }

    #[test]
    fn providers_have_commands_and_ids() {
        for provider in Provider::ALL {
            assert_eq!(Provider::parse(provider.id()), Some(provider));
            let inv = invocation(provider.default_command(), "ahoj").expect("platné");
            assert_eq!(inv.args.last().map(String::as_str), Some("ahoj"));
        }
        assert_eq!(Provider::parse("gpt"), None);
    }

    #[cfg(unix)]
    #[test]
    fn collects_output_and_exit_status() {
        let cwd = std::env::temp_dir();
        let ok = Run::spawn(
            &invocation("echo {prompt}", "ahoj světe").expect("platné"),
            &cwd,
        )
        .expect("spuštěno");
        let (output, done) = wait(&ok);
        assert_eq!(output.trim(), "ahoj světe");
        assert_eq!(done, Done::Ok);

        let failed = Run::spawn(
            &invocation("sh -c {prompt}", "echo chyba >&2; exit 3").expect("platné"),
            &cwd,
        )
        .expect("spuštěno");
        let (output, done) = wait(&failed);
        assert_eq!(output.trim(), "chyba");
        assert_eq!(done, Done::Failed(3));
    }

    #[cfg(unix)]
    #[test]
    fn runs_in_the_given_directory_and_can_be_stopped() {
        let dir = std::env::temp_dir();
        let pwd = Run::spawn(&invocation("sh -c {prompt}", "pwd").expect("platné"), &dir)
            .expect("spuštěno");
        let (output, _) = wait(&pwd);
        assert!(
            output
                .trim()
                .ends_with(dir.file_name().expect("název").to_string_lossy().as_ref())
        );

        let sleeper =
            Run::spawn(&invocation("sleep 30", "").expect("platné"), &dir).expect("spuštěno");
        assert!(sleeper.snapshot().1.is_none());
        sleeper.stop();
        assert_eq!(wait(&sleeper).1, Done::Stopped);
    }

    #[test]
    fn a_missing_program_is_an_error() {
        let inv = Invocation {
            program: "samar-neexistuje-xyz".into(),
            args: vec![],
        };
        assert!(Run::spawn(&inv, &std::env::temp_dir()).is_err());
    }

    #[test]
    fn detects_agent_configuration_in_a_directory() {
        let base = std::env::temp_dir().join(format!("samar-agent-cfg-{}", std::process::id()));
        let vault = base.join("vault");
        std::fs::create_dir_all(vault.join(".claude")).expect("složka");
        std::fs::write(vault.join(".mcp.json"), "{}").expect("soubor");
        let found = project_config(&vault);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().any(|f| f.ends_with("vault/.claude")));
        // Konfigurace v nadřazené složce platí také.
        std::fs::remove_dir_all(vault.join(".claude")).expect("úklid");
        std::fs::remove_file(vault.join(".mcp.json")).expect("úklid");
        std::fs::write(base.join("opencode.json"), "{}").expect("soubor");
        assert_eq!(project_config(&vault).len(), 1);
        // Rozbitý symbolický odkaz se počítá.
        #[cfg(unix)]
        {
            std::fs::remove_file(base.join("opencode.json")).expect("úklid");
            std::os::unix::fs::symlink("/neexistuje", vault.join(".codex")).expect("odkaz");
            assert_eq!(project_config(&vault).len(), 1);
        }
        std::fs::remove_dir_all(&base).expect("úklid");
        assert!(project_config(&vault).is_empty());
    }

    #[test]
    fn answers_are_cleaned() {
        assert_eq!(clean_answer("  text \n"), "text");
        assert_eq!(
            clean_answer("```markdown\n# Nadpis\ntext\n```"),
            "# Nadpis\ntext"
        );
        // Víc bloků kódu se nemění.
        let two = "```a\nx\n```\nmezi\n```b\ny\n```";
        assert_eq!(clean_answer(two), two);
        assert!(rewrite_prompt("Zkrať", "dlouhý text").contains("dlouhý text"));
    }
}
