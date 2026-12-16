//! Přetažení souborů do okna (wl_data_device), které winit 0.30 na Waylandu neumí.
//!
//! Úprava pro Samar: nabídku s `text/uri-list` přijme jako kopii, během tažení posílá
//! `CursorMoved` (ukazatel je v tu chvíli „zabraný“ a wl_pointer nic nehlásí) a po puštění
//! přečte seznam v samostatném vlákně a pošle `DroppedFile` pro každý místní soubor.

use std::io::Read;
use std::path::PathBuf;

use sctk::data_device_manager::data_device::{DataDevice, DataDeviceHandler};
use sctk::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use sctk::data_device_manager::data_source::DataSourceHandler;
use sctk::data_device_manager::{DataDeviceManagerState, WritePipe};
use sctk::reexports::calloop::channel::{self, Sender};
use sctk::reexports::client::protocol::wl_data_device::WlDataDevice;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;
use sctk::reexports::client::protocol::wl_data_source::WlDataSource;
use sctk::reexports::client::protocol::wl_seat::WlSeat;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy, QueueHandle};

use crate::dpi::LogicalPosition;
use crate::event::WindowEvent;
use crate::platform_impl::wayland::state::WinitState;
use crate::platform_impl::wayland::{self, DeviceId, WindowId};

/// Typ dat, který nese seznam přetažených souborů.
const URI_LIST: &str = "text/uri-list";

/// Stav přetahování: správce, zařízení pro každý seat a kanál pro přečtené seznamy.
pub struct DndState {
    manager: DataDeviceManagerState,
    devices: Vec<DataDevice>,
    sender: Sender<(WindowId, Vec<PathBuf>)>,
    /// Okno, nad kterým tažení právě je.
    window: Option<WindowId>,
}

impl DndState {
    /// Naváže správce a zaregistruje kanál, kterým vlákno vrátí přečtené cesty.
    pub fn new(
        globals: &sctk::reexports::client::globals::GlobalList,
        queue_handle: &QueueHandle<WinitState>,
        loop_handle: &sctk::reexports::calloop::LoopHandle<'static, WinitState>,
    ) -> Option<Self> {
        let manager = DataDeviceManagerState::bind(globals, queue_handle).ok()?;
        let (sender, receiver) = channel::channel::<(WindowId, Vec<PathBuf>)>();
        loop_handle
            .insert_source(receiver, |event, _, state: &mut WinitState| {
                if let channel::Event::Msg((window_id, paths)) = event {
                    for path in paths {
                        state.events_sink.push_window_event(WindowEvent::DroppedFile(path), window_id);
                    }
                    state.dispatched_events = true;
                }
            })
            .ok()?;
        Some(Self { manager, devices: Vec::new(), sender, window: None })
    }

    /// Zařízení pro nový seat.
    pub fn add_seat(&mut self, queue_handle: &QueueHandle<WinitState>, seat: &WlSeat) {
        self.devices.push(self.manager.get_data_device(queue_handle, seat));
    }
}

/// Cesty místních souborů ze seznamu `text/uri-list` (řádky `file://…`, komentáře `#`).
pub fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let rest = line.strip_prefix("file://")?;
            // `file://host/cesta`: místní je jen prázdný host nebo `localhost`.
            let path = match rest.find('/') {
                Some(0) => rest,
                Some(slash) if &rest[..slash] == "localhost" => &rest[slash..],
                _ => return None,
            };
            Some(PathBuf::from(percent_decode(path)?))
        })
        .collect()
}

/// Dekóduje `%XX` (UTF-8); neplatná sekvence dá `None`.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

impl WinitState {
    fn dnd_offer(data_device: &WlDataDevice) -> Option<DragOffer> {
        data_device.data::<sctk::data_device_manager::data_device::DataDeviceData>()?.drag_offer()
    }

    /// Pošle polohu tažení oknu jako pohyb ukazatele.
    fn dnd_moved(&mut self, window_id: WindowId, x: f64, y: f64) {
        let Some(window) = self.windows.get_mut().get(&window_id) else {
            return;
        };
        let scale_factor = window.lock().unwrap().scale_factor();
        let position = LogicalPosition::new(x, y).to_physical(scale_factor);
        let device_id = crate::event::DeviceId(crate::platform_impl::DeviceId::Wayland(DeviceId));
        self.events_sink
            .push_window_event(WindowEvent::CursorMoved { device_id, position }, window_id);
        self.dispatched_events = true;
    }
}

impl DataDeviceHandler for WinitState {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        data_device: &WlDataDevice,
        x: f64,
        y: f64,
        surface: &WlSurface,
    ) {
        let Some(offer) = Self::dnd_offer(data_device) else {
            return;
        };
        let window_id = wayland::make_wid(surface);
        let files = offer.with_mime_types(|types| types.iter().any(|mime| mime == URI_LIST));
        if !files || !self.windows.get_mut().contains_key(&window_id) {
            offer.accept_mime_type(offer.serial, None);
            return;
        }
        offer.accept_mime_type(offer.serial, Some(URI_LIST.to_owned()));
        offer.set_actions(DndAction::Copy, DndAction::Copy);
        if let Some(dnd) = &mut self.dnd {
            dnd.window = Some(window_id);
        }
        let device_id = crate::event::DeviceId(crate::platform_impl::DeviceId::Wayland(DeviceId));
        self.events_sink.push_window_event(WindowEvent::CursorEntered { device_id }, window_id);
        self.dnd_moved(window_id, x, y);
    }

    fn leave(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _data_device: &WlDataDevice) {
        let Some(window_id) = self.dnd.as_mut().and_then(|dnd| dnd.window.take()) else {
            return;
        };
        let device_id = crate::event::DeviceId(crate::platform_impl::DeviceId::Wayland(DeviceId));
        self.events_sink.push_window_event(WindowEvent::CursorLeft { device_id }, window_id);
        self.dispatched_events = true;
    }

    fn motion(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _data_device: &WlDataDevice,
        x: f64,
        y: f64,
    ) {
        if let Some(window_id) = self.dnd.as_ref().and_then(|dnd| dnd.window) {
            self.dnd_moved(window_id, x, y);
        }
    }

    fn selection(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _device: &WlDataDevice) {}

    fn drop_performed(
        &mut self,
        conn: &Connection,
        _qh: &QueueHandle<Self>,
        data_device: &WlDataDevice,
    ) {
        let Some(dnd) = &mut self.dnd else {
            return;
        };
        let Some(window_id) = dnd.window.take() else {
            return;
        };
        let Some(offer) = Self::dnd_offer(data_device) else {
            return;
        };
        let Ok(mut pipe) = offer.receive(URI_LIST.to_owned()) else {
            offer.destroy();
            return;
        };
        // Požadavek musí odejít ke kompozitoru dřív, než zdroj začne psát.
        let _ = conn.flush();
        let sender = dnd.sender.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            if pipe.read_to_string(&mut text).is_ok() {
                let _ = sender.send((window_id, parse_uri_list(&text)));
            }
        });
        offer.finish();
        offer.destroy();
    }
}

impl DataOfferHandler for WinitState {
    fn source_actions(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        offer: &mut DragOffer,
        _actions: DndAction,
    ) {
        offer.set_actions(DndAction::Copy, DndAction::Copy);
    }

    fn selected_action(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _offer: &mut DragOffer,
        _actions: DndAction,
    ) {
    }
}

/// Samar žádná data nenabízí, zdroje se tedy nikdy nevytvoří.
impl DataSourceHandler for WinitState {
    fn accept_mime(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _source: &WlDataSource,
        _mime: Option<String>,
    ) {
    }

    fn send_request(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _source: &WlDataSource,
        _mime: String,
        _fd: WritePipe,
    ) {
    }

    fn cancelled(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _source: &WlDataSource) {}

    fn dnd_dropped(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _source: &WlDataSource) {}

    fn dnd_finished(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _source: &WlDataSource) {
    }

    fn action(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _source: &WlDataSource,
        _action: DndAction,
    ) {
    }
}

sctk::delegate_data_device!(WinitState);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_list_keeps_local_files_only() {
        let list = "# komentář\r\nfile:///tmp/a%20b.png\r\nfile://localhost/tmp/%C5%BE.txt\r\n\
                    file://jiny/tmp/x\r\nhttps://example.com/c.png\r\n";
        assert_eq!(
            parse_uri_list(list),
            vec![PathBuf::from("/tmp/a b.png"), PathBuf::from("/tmp/ž.txt")]
        );
    }
}
