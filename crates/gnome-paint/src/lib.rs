//! The GTK 4 / libadwaita user interface. Painting, layers and history live
//! in `gnome-paint-core`; this crate only wires widgets to them.

pub mod application;
pub mod file;
pub mod window;

pub const APP_ID: &str = "io.github.dmdamen.GnomePaint";
