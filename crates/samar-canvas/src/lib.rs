//! Plátno a kresby (fáze 8): JSON Canvas (`.canvas`), Excalidraw (`.excalidraw`,
//! `.excalidraw.md`) a draw.io (`.drawio`, `.drawio.svg`) jako společná [`Scene`] s úpravami.
//! Nic tu nekreslí ani nečte z disku; kreslí `samar-app` přes Iced canvas (ADR 0037).

mod card_text;
mod color;
mod drawing;
mod drawio;
mod excalidraw;
mod jsoncanvas;
mod lzdecode;
mod scene;

pub use color::Rgba;
pub use drawing::{Drawing, Tool};
pub use drawio::{DrawIoDoc, is_drawio_path};
pub use excalidraw::{DrawingError, ExcalidrawDoc, is_excalidraw_path};
pub use jsoncanvas::{CanvasDoc, CanvasError};
pub use scene::{Align, Geometry, Scene, Shape, distance_to_segment, fit_text};
