//! Samar: světlý/tmavý vzhled systému z portálu `org.freedesktop.portal.Settings` (zbus 6).
//! Nahrazuje crate `mundy`, která závisí na zbus 5 (RUSTSEC-2026-0370, -0371, -0372).
//! Bez sběrnice, bez portálu nebo při chybě čtení je vzhled bez preference.
use crate::core::theme::Mode;
use crate::futures::futures::channel::mpsc;
use crate::futures::futures::{Stream, StreamExt};

use std::time::Duration;
use zbus::{Connection, OwnedVariant, Proxy, Variant};

const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

/// Počáteční vzhled (čeká nejdéle `timeout`) a proud, který ho zopakuje a pak hlásí změny.
/// Když portál odpoví až po `timeout`, přijde skutečný vzhled proudem.
pub fn watch(timeout: Duration) -> (Mode, impl Stream<Item = Mode> + Send + 'static) {
    let (changes, receiver) = mpsc::unbounded();
    let (first, initial) = std::sync::mpsc::channel();
    // Vlákno žije do konce aplikace. Když nevznikne nebo spojení selže, zahodí se `first`
    // a čekání skončí hned, ne až po `timeout`.
    let _ = std::thread::Builder::new()
        .name("system-theme".into())
        .spawn(move || {
            if let Err(error) = zbus::block_on(listen(first, changes)) {
                log::debug!("System theme portal: {error}");
            }
        });
    (initial.recv_timeout(timeout).unwrap_or_default(), receiver)
}

async fn listen(
    first: std::sync::mpsc::Sender<Mode>,
    changes: mpsc::UnboundedSender<Mode>,
) -> zbus::Result<()> {
    let connection = Connection::session().await?;
    let portal: Proxy<'_> = Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .await?;
    // Odběr před čtením, ať se neztratí změna mezi nimi. Když odběr selže, vzhled se přečte
    // aspoň jednou.
    let signals = portal
        .receive_signal_with_args("SettingChanged", &[(0, NAMESPACE), (1, KEY)])
        .await;
    // `Read` je zastaralé, ale na rozdíl od `ReadOne` ho mají i starší portály.
    let mut mode = portal
        .call::<_, _, OwnedVariant>("Read", &(NAMESPACE, KEY))
        .await
        .map(|value| parse(value.into()))
        .unwrap_or_default();
    let _ = first.send(mode);
    let _ = changes.unbounded_send(mode);

    let mut signals = signals?;
    while let Some(message) = signals.next().await {
        let body = message.body();
        let Ok((_, _, value)) = body.deserialize::<(&str, &str, Variant<'_>)>() else {
            continue;
        };
        let new = parse(value);
        if new == mode {
            continue;
        }
        mode = new;
        if changes.unbounded_send(mode).is_err() {
            break;
        }
    }
    Ok(())
}

/// 1 = tmavý, 2 = světlý, vše ostatní bez preference. `Read` vrací variantu ve variantě.
fn parse(value: Variant<'_>) -> Mode {
    let value = match value {
        Variant::Variant(inner) => *inner,
        value => value,
    };
    match u32::try_from(value) {
        Ok(1) => Mode::Dark,
        Ok(2) => Mode::Light,
        _ => Mode::None,
    }
}
