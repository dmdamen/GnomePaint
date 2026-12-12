//! The GApplication: one window, keyboard shortcuts.

use adw::prelude::*;

use crate::APP_ID;
use crate::window::PaintWindow;

pub const SHORTCUTS: &[(&str, &[&str])] = &[
    ("win.new", &["<Control>n"]),
    ("win.open", &["<Control>o"]),
    ("win.save", &["<Control>s"]),
    ("win.save-as", &["<Control><Shift>s"]),
    ("win.undo", &["<Control>z"]),
    ("win.redo", &["<Control>y", "<Control><Shift>z"]),
    ("win.zoom-in", &["<Control>plus", "<Control>equal", "<Control>KP_Add"]),
    ("win.zoom-out", &["<Control>minus", "<Control>KP_Subtract"]),
    ("win.zoom-reset", &["<Control>0"]),
    ("win.rotate-clockwise", &["<Control>h"]),
    ("win.rotate-counter-clockwise", &["<Control>g"]),
    ("win.invert", &["<Control><Shift>i"]),
    ("win.black-and-white", &["<Control><Shift>g"]),
    ("win.layer-add", &["<Control><Shift>n"]),
    ("win.layer-duplicate", &["<Control><Shift>d"]),
    ("win.layer-merge-down", &["<Control>m"]),
    ("win.flatten", &["<Control><Shift>f"]),
    ("window.close", &["<Control>w", "<Control>q"]),
];

pub fn build() -> adw::Application {
    let app = adw::Application::builder().application_id(APP_ID).build();
    for (action, keys) in SHORTCUTS {
        app.set_accels_for_action(action, keys);
    }
    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        let window = PaintWindow::new();
        window.window.set_application(Some(app));
        window.window.present();
    });
    app
}
