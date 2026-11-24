//! Graf odkazů vaultu (fáze 7): model, filtry, lokální graf, barevné skupiny, silové rozložení
//! a radar. Nic tu nekreslí ani nečte z disku; data dodává index a kreslí `samar-app`.

mod graph;
mod layout;
mod radar;

pub use graph::{Filter, Graph, GroupBy, NoteNode};
pub use layout::{Layout, Params};
pub use radar::{RINGS, RadarItem, RadarPoint, radar, ring_of};
