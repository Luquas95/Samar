//! Integrace s vnějším světem (fáze 9, ADR 0038): AI agenti (Claude Code, Codex, OpenCode) jako
//! podproces s vaultem jako pracovním adresářem, Jira a import filmů, seriálů, hudby a her
//! z veřejných API. Nic tu nekreslí; přístup k síti a spouštění programů povoluje až `samar-app`
//! podle globálního nastavení.

pub mod agent;
pub mod jira;
pub mod media;

mod http;
