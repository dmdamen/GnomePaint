//! Reading and writing pictures, through GDK's image loaders.

use std::path::{Path, PathBuf};

use gnome_paint_core::Image;
use gtk::prelude::*;
use gtk::{gdk, glib};

/// Opens any format GDK can read (PNG, JPEG, TIFF, …).
pub fn load(path: &Path) -> Result<Image, String> {
    let texture = gdk::Texture::from_filename(path).map_err(|e| e.to_string())?;
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let (w, h) = (texture.width() as u32, texture.height() as u32);
    let row = w as usize * 4;
    let data: Vec<u8> = bytes.chunks(stride).flat_map(|r| &r[..row]).copied().collect();
    Image::from_rgba8(w, h, &data).ok_or_else(|| "The picture has an unexpected size".to_owned())
}

/// Writes a PNG. It goes to a temporary file first, so a failed save never
/// leaves a half-written picture in place of the old one.
pub fn save_png(path: &Path, image: &Image) -> Result<(), String> {
    let (w, h) = (image.width() as i32, image.height() as i32);
    let bytes = glib::Bytes::from_owned(image.to_rgba8());
    let texture = gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::R8g8b8a8, &bytes, w as usize * 4);
    let name = path.file_name().ok_or("No file name")?.to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.part"));
    texture.save_to_png(&temp).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        e.to_string()
    })
}

/// The Save dialog's filter: what Gnome Paint writes.
pub fn png_filter() -> gtk::FileFilter {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("PNG"));
    filter.add_mime_type("image/png");
    filter.add_suffix("png");
    filter
}

/// The Open dialog's filter: anything GDK may be able to read.
pub fn picture_filter() -> gtk::FileFilter {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Pictures"));
    filter.add_mime_type("image/*");
    filter
}

pub fn is_png(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))
}

/// `path`, ending in `.png`.
pub fn with_png_extension(path: &Path) -> PathBuf {
    if is_png(path) { path.to_owned() } else { path.with_extension("png") }
}

/// The window title: the file name, or "Untitled", starred when unsaved.
pub fn title(path: Option<&Path>, dirty: bool) -> String {
    let name = path.and_then(Path::file_name).map_or("Untitled".into(), |n| n.to_string_lossy());
    if dirty { format!("{name} *") } else { name.into_owned() }
}
