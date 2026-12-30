//! Synchronizace vaultu se vzdáleným úložištěm přes WebDAV (fáze 11, ADR 0040).
//!
//! - [`plan`]: co s kterým souborem (podle hashů obsahu a stavu po minulé synchronizaci);
//! - [`merge`]: 3-way slučování textu po řádcích;
//! - [`crypto`]: volitelné šifrování obsahu před nahráním;
//! - [`webdav`]: klient WebDAV (Nextcloud);
//! - [`engine`]: vlastní synchronizace nad libovolným [`engine::Remote`];
//! - [`caldav`]: synchronizace úkolů s kalendářovou službou (`VTODO`).

pub mod caldav;
pub mod crypto;
pub mod engine;
pub mod merge;
pub mod plan;
pub mod webdav;

mod http1;
