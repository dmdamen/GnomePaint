//! Everything in Gnome Paint that does not need GTK: pixels, layers, the
//! painting tools, undo history and the canvas view arithmetic.

pub mod color;
pub mod document;
pub mod editor;
pub mod image;
pub mod raster;
pub mod view;

pub use color::Rgba;
pub use document::{Document, Layer};
pub use editor::{Editor, ShapeStyle, Tool};
pub use image::Image;
pub use view::View;
