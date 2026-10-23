//! Desktopová aplikace Samar (Iced UI).
//!
//! Jediný crate závislý na UI frameworku; veškerá logika žije v ostatních `samar-*` crates.

fn main() {
    println!("Samar {}", env!("CARGO_PKG_VERSION"));
}
