//! Desktopová aplikace Samar (Iced UI).
//!
//! Jediný crate závislý na UI frameworku; veškerá logika žije v ostatních `samar-*` crates.

mod app;
mod editor_view;
mod fonts;
mod icon;
mod style;
mod tabs;
mod view;
mod workspace;

fn main() -> iced::Result {
    app::run()
}
