//! UI tests, run against a headless Wayland compositor (see `./dev.sh`).
//! GTK must run on one thread, so this uses its own harness
//! (`harness = false`) and runs every test in turn on the main thread.

use std::path::Path;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gnome_paint::file;
use gnome_paint::window::{NEW_SIZE, PaintWindow, from_gdk, to_gdk};
use gnome_paint_core::{Image, Rgba, ShapeStyle, Tool};
use gtk::{cairo, gdk};

const RED: Rgba = Rgba::new(255, 0, 0, 255);

fn window() -> PaintWindow {
    let w = PaintWindow::new();
    w.window.set_default_size(1000, 700);
    w.window.present();
    wait_until("the canvas is laid out", || w.canvas.width() > 0);
    settle();
    w
}

/// Runs the main loop until `done` holds (or fails after 10 s).
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let ctx = gtk::glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        ctx.iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn settle() {
    let ctx = gtk::glib::MainContext::default();
    while ctx.iteration(false) {}
}

fn act(w: &PaintWindow, name: &str) {
    WidgetExt::activate_action(&w.window, name, None).unwrap_or_else(|_| panic!("no action {name}"));
    settle();
}

/// The widget point over the centre of image pixel (x, y).
fn at(w: &PaintWindow, x: i32, y: i32) -> (f64, f64) {
    let view = w.view();
    let e = w.editor();
    let (ox, oy) = view.origin((w.canvas.width(), w.canvas.height()), (e.doc.width(), e.doc.height()));
    (ox + (f64::from(x) + 0.5) * view.zoom, oy + (f64::from(y) + 0.5) * view.zoom)
}

fn stroke(w: &PaintWindow, from: (i32, i32), to: (i32, i32), secondary: bool) {
    let (a, b) = (at(w, from.0, from.1), at(w, to.0, to.1));
    let button = if secondary { gdk::BUTTON_SECONDARY } else { gdk::BUTTON_PRIMARY };
    w.canvas_press(a.0, a.1, button);
    w.canvas_drag(a, (b.0 - a.0, b.1 - a.1));
    w.canvas_release();
}

fn pixel(w: &PaintWindow, x: i32, y: i32) -> Rgba {
    w.editor().doc.composite().get(x, y).unwrap()
}

fn select_tool(w: &PaintWindow, tool: Tool) {
    let (_, button) = w.tools.iter().find(|(t, _)| *t == tool).unwrap();
    button.set_active(true);
    assert_eq!(w.editor().tool, tool);
}

fn layer_names(w: &PaintWindow) -> Vec<String> {
    let mut names = Vec::new();
    let mut i = 0;
    while let Some(row) = w.layers.row_at_index(i) {
        let row_box = row.child().unwrap();
        let label = row_box.last_child().and_downcast::<gtk::Label>().unwrap();
        names.push(label.label().to_string());
        i += 1;
    }
    names
}

fn visible_check(w: &PaintWindow, row: i32) -> gtk::CheckButton {
    let row = w.layers.row_at_index(row).unwrap();
    row.child().unwrap().first_child().and_downcast::<gtk::CheckButton>().unwrap()
}

/// The open "Save Changes?" dialog, if any.
fn alert(w: &PaintWindow) -> Option<adw::AlertDialog> {
    w.window.visible_dialog().and_downcast::<adw::AlertDialog>()
}

fn respond(w: &PaintWindow, response: &str) {
    let dialog = alert(w).expect("a dialog");
    dialog.emit_by_name::<()>("response", &[&response]);
    dialog.force_close();
    settle();
}

/// `widget` and everything inside it.
fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut all = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(c) = child {
        all.extend(descendants(&c));
        child = c.next_sibling();
    }
    all
}

/// Whether a toast saying `message` is showing.
fn toasted(w: &PaintWindow, message: &str) -> bool {
    descendants(w.window.upcast_ref())
        .iter()
        .filter_map(|c| c.downcast_ref::<gtk::Label>().map(|l| l.label()))
        .any(|l| l == message)
}

/// The open top-level window titled `title`, if any.
fn toplevel(title: &str) -> Option<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.is_visible() && w.title().as_deref() == Some(title))
}

fn write_png(path: &Path, image: &Image) {
    file::save_png(path, image).unwrap();
}

// Start ---------------------------------------------------------------------

fn opens_with_a_blank_picture() {
    let w = window();
    let e = w.editor();
    assert_eq!((e.doc.width(), e.doc.height()), NEW_SIZE);
    assert_eq!(e.tool, Tool::Brush);
    assert_eq!(w.title.title(), "Untitled");
    assert_eq!(w.window.title().unwrap(), "Untitled – Gnome Paint");
    assert_eq!(w.status.label(), "800 × 600 · 100%");
    assert_eq!(layer_names(&w), ["Background"]);
    for action in ["undo", "redo", "layer-delete", "layer-merge-down", "layer-down", "layer-up", "flatten"] {
        assert!(!w.is_action_enabled(action), "{action} should start disabled");
    }
    assert_eq!(w.shape_style.selected(), 0);
    assert!(w.tools.iter().any(|(t, b)| *t == Tool::Brush && b.is_active()));
    assert_eq!(w.opacity.value(), 100.0);
    assert_eq!(w.width.value(), 2.0);
    assert_eq!(from_gdk(&w.primary.rgba()), Rgba::BLACK);
}

/// The application keeps only the GTK window; the actions must still work.
fn window_works_without_a_handle() {
    let gtk_window = window().window.clone();
    WidgetExt::activate_action(&gtk_window, "win.layer-add", None).unwrap();
    settle();
    assert_eq!(gtk_window.title().unwrap(), "Untitled * – Gnome Paint");
    gtk_window.destroy();
    settle();
}

fn application_registers_shortcuts() {
    let app = gnome_paint::application::build();
    for (action, keys) in gnome_paint::application::SHORTCUTS {
        // GTK stores accelerators in its own spelling ("<Shift><Control>s").
        let canonical = |k: &str| {
            let (key, mods) = gtk::accelerator_parse(k).unwrap();
            gtk::accelerator_name(key, mods).to_string()
        };
        let set: Vec<_> = app.accels_for_action(action).iter().map(|s| canonical(s)).collect();
        assert_eq!(set, keys.iter().map(|k| canonical(k)).collect::<Vec<_>>());
    }
    assert_eq!(app.application_id().unwrap(), gnome_paint::APP_ID);
}

// Painting ------------------------------------------------------------------

fn brush_stroke_paints_and_marks_unsaved() {
    let w = window();
    w.primary.set_rgba(&to_gdk(RED));
    w.width.set_value(1.0);
    stroke(&w, (10, 10), (20, 10), false);
    assert_eq!(pixel(&w, 15, 10), RED);
    assert_eq!(pixel(&w, 15, 11), Rgba::WHITE);
    assert_eq!(w.title.title(), "Untitled *");
    assert!(w.is_action_enabled("undo"));
    act(&w, "win.undo");
    assert_eq!(pixel(&w, 15, 10), Rgba::WHITE);
    assert!(w.is_action_enabled("redo"));
    act(&w, "win.redo");
    assert_eq!(pixel(&w, 15, 10), RED);
}

fn right_button_paints_with_the_secondary_color() {
    let w = window();
    w.secondary.set_rgba(&to_gdk(RED));
    stroke(&w, (5, 5), (5, 5), true);
    assert_eq!(pixel(&w, 5, 5), RED);
}

fn tool_options_reach_the_editor() {
    let w = window();
    w.width.set_value(7.0);
    w.tolerance.set_value(12.0);
    w.shape_style.set_selected(2);
    let e = w.editor();
    assert_eq!((e.width, e.tolerance, e.shape_style), (7, 12, ShapeStyle::OutlineAndFill));
}

/// Paints image pixel (3, 3) red with the pencil.
fn red_dot(w: &PaintWindow) {
    let old = w.primary.rgba();
    w.primary.set_rgba(&to_gdk(RED));
    select_tool(w, Tool::Pencil);
    stroke(w, (3, 3), (3, 3), false);
    w.primary.set_rgba(&old);
}

fn picker_updates_the_color_buttons() {
    let w = window();
    red_dot(&w);
    select_tool(&w, Tool::Picker);
    let p = at(&w, 3, 3);
    w.canvas_press(p.0, p.1, gdk::BUTTON_PRIMARY);
    w.canvas_release();
    assert_eq!(from_gdk(&w.primary.rgba()), RED);
    assert_eq!(w.editor().primary, RED);
    let p = at(&w, 0, 0);
    w.canvas_press(p.0, p.1, gdk::BUTTON_SECONDARY);
    assert_eq!(from_gdk(&w.secondary.rgba()), Rgba::WHITE);
}

fn swap_colors_swaps_the_buttons() {
    let w = window();
    act(&w, "win.swap-colors");
    assert_eq!(from_gdk(&w.primary.rgba()), Rgba::WHITE);
    assert_eq!(from_gdk(&w.secondary.rgba()), Rgba::BLACK);
    assert_eq!(w.editor().primary, Rgba::WHITE);
}

fn every_tool_can_be_chosen() {
    let w = window();
    for tool in Tool::ALL {
        select_tool(&w, tool);
    }
}

fn shapes_and_fill_through_the_canvas() {
    let w = window();
    w.primary.set_rgba(&to_gdk(RED));
    w.width.set_value(1.0);
    select_tool(&w, Tool::Rectangle);
    stroke(&w, (0, 0), (9, 9), false);
    assert_eq!(pixel(&w, 9, 5), RED);
    select_tool(&w, Tool::Fill);
    stroke(&w, (5, 5), (5, 5), false);
    assert_eq!(pixel(&w, 5, 5), RED);
    assert_eq!(pixel(&w, 20, 20), Rgba::WHITE);
}

// View ------------------------------------------------------------------------

fn zoom_changes_the_canvas_size() {
    let w = window();
    act(&w, "win.zoom-in");
    assert_eq!(w.view().zoom, 1.5);
    assert_eq!((w.canvas.content_width(), w.canvas.content_height()), (1200, 900));
    assert_eq!(w.status.label(), "800 × 600 · 150%");
    act(&w, "win.zoom-out");
    act(&w, "win.zoom-out");
    assert_eq!(w.view().zoom, 0.75);
    act(&w, "win.zoom-reset");
    assert_eq!(w.view().zoom, 1.0);
}

fn canvas_draws_at_any_zoom() {
    let w = window();
    for _ in 0..3 {
        act(&w, "win.zoom-out");
        w.canvas.queue_draw();
        settle();
    }
}

// Image and layers ------------------------------------------------------------

fn image_menu_rotates_and_flips() {
    let w = window();
    act(&w, "win.rotate-clockwise");
    assert_eq!(w.status.label(), "600 × 800 · 100%");
    act(&w, "win.rotate-counter-clockwise");
    act(&w, "win.flip-horizontal");
    act(&w, "win.flip-vertical");
    assert_eq!(w.status.label(), "800 × 600 · 100%");
    act(&w, "win.invert");
    assert_eq!(pixel(&w, 0, 0), Rgba::BLACK);
    red_dot(&w);
    act(&w, "win.black-and-white");
    assert_eq!(pixel(&w, 3, 3), Rgba::new(76, 76, 76, 255));
}

fn layer_panel_follows_the_document() {
    let w = window();
    act(&w, "win.layer-add");
    act(&w, "win.layer-duplicate");
    assert_eq!(layer_names(&w), ["Layer 2 copy", "Layer 2", "Background"]);
    assert_eq!(w.layers.selected_row().unwrap().index(), 0);
    assert!(w.is_action_enabled("layer-delete") && !w.is_action_enabled("layer-up"));
    act(&w, "win.layer-down");
    assert_eq!(layer_names(&w), ["Layer 2", "Layer 2 copy", "Background"]);
    assert_eq!(w.layers.selected_row().unwrap().index(), 1);
    act(&w, "win.layer-up");
    act(&w, "win.layer-merge-down");
    assert_eq!(layer_names(&w), ["Layer 2", "Background"]);
    act(&w, "win.layer-delete");
    assert_eq!(layer_names(&w), ["Background"]);
    act(&w, "win.layer-add");
    act(&w, "win.flatten");
    assert_eq!(layer_names(&w), ["Background"]);
}

fn choosing_a_layer_row_makes_it_active() {
    let w = window();
    act(&w, "win.layer-add");
    w.layers.select_row(w.layers.row_at_index(1).as_ref());
    assert_eq!(w.editor().doc.active(), 0);
    assert!(w.is_action_enabled("layer-up") && !w.is_action_enabled("layer-down"));
}

fn visibility_check_belongs_to_its_row() {
    let w = window();
    act(&w, "win.layer-add");
    act(&w, "win.layer-add");
    // Rows run top layer first: row 2 is the background, layer 0.
    visible_check(&w, 2).set_active(false);
    let visible: Vec<bool> = w.editor().doc.layers().iter().map(|l| l.visible).collect();
    assert_eq!(visible, [false, true, true]);
}

fn visibility_and_opacity_controls() {
    let w = window();
    visible_check(&w, 0).set_active(false);
    assert!(!w.editor().doc.layers()[0].visible);
    assert_eq!(pixel(&w, 0, 0), Rgba::TRANSPARENT);
    act(&w, "win.undo");
    assert!(visible_check(&w, 0).is_active());
    w.opacity.set_value(50.0);
    w.opacity.set_value(40.0);
    assert_eq!(w.editor().doc.layers()[0].opacity, 102);
    act(&w, "win.undo");
    assert_eq!(w.opacity.value(), 100.0);
}

// Files -----------------------------------------------------------------------

fn save_and_open_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let w = window();
    w.primary.set_rgba(&to_gdk(RED));
    stroke(&w, (1, 1), (1, 1), false);
    let path = dir.path().join("picture");
    assert!(w.save_to(&path));
    let saved = dir.path().join("picture.png");
    assert_eq!(w.path(), Some(saved.clone()));
    assert_eq!(w.title.title(), "picture.png");
    assert!(!dir.path().join(".picture.png.part").exists());

    let w2 = window();
    assert!(w2.open(&saved));
    assert_eq!(pixel(&w2, 1, 1), RED);
    assert_eq!(w2.status.label(), "800 × 600 · 100%");
    assert_eq!(w2.path(), Some(saved));
    assert!(!w2.is_action_enabled("undo"));
}

fn save_action_writes_to_the_open_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    write_png(&path, &Image::new(4, 3, Rgba::WHITE));
    let w = window();
    w.open(&path);
    act(&w, "win.invert");
    act(&w, "win.save");
    assert_eq!(w.title.title(), "a.png");
    assert_eq!(file::load(&path).unwrap(), Image::new(4, 3, Rgba::BLACK));
}

const MERGED: &str = "Saved as PNG: the layers were merged in the file";

fn saving_layers_warns_that_they_are_merged() {
    let dir = tempfile::tempdir().unwrap();
    let w = window();
    assert!(w.save_to(&dir.path().join("one.png")));
    settle();
    assert!(!toasted(&w, MERGED));
    for layers in [2, 3] {
        let w = window();
        while w.editor().doc.layers().len() < layers {
            act(&w, "win.layer-add");
        }
        assert!(w.save_to(&dir.path().join("x.png")));
        settle();
        assert!(toasted(&w, MERGED), "no warning with {layers} layers");
        assert_eq!(w.editor().doc.layers().len(), layers);
    }
}

fn failed_save_says_why() {
    let w = window();
    assert!(!w.save_to(Path::new("/no/such/dir/x.png")));
    settle();
    let shown = descendants(w.window.upcast_ref())
        .iter()
        .filter_map(|c| c.downcast_ref::<gtk::Label>().map(|l| l.label().to_string()))
        .any(|l| l.starts_with("Could not save /no/such/dir/x.png"));
    assert!(shown);
}

fn open_and_save_as_show_file_dialogs() {
    let w = window();
    for (action, title) in [("win.open", "Open Picture"), ("win.save-as", "Save Picture")] {
        act(&w, action);
        wait_until(title, || toplevel(title).is_some());
        toplevel(title).unwrap().close();
        wait_until("dialog closed", || toplevel(title).is_none());
    }
    assert_eq!(w.path(), None);
}

fn main_menu_has_the_file_actions() {
    let w = window();
    let button = descendants(w.window.upcast_ref())
        .into_iter()
        .find_map(|c| c.downcast::<gtk::MenuButton>().ok())
        .expect("a menu button");
    assert!(button.menu_model().is_some_and(|m| m.n_items() > 0));
}

/// Pixel (x, y) of `surface`, as Cairo's premultiplied ARGB.
fn surface_pixel(surface: &mut cairo::ImageSurface, x: usize, y: usize) -> u32 {
    let stride = surface.stride() as usize;
    let data = surface.data().unwrap();
    let at = y * stride + x * 4;
    u32::from_ne_bytes(data[at..at + 4].try_into().unwrap())
}

/// Draws the canvas into a `size` × `size` surface.
fn render(w: &PaintWindow, size: i32) -> cairo::ImageSurface {
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).unwrap();
    {
        let cr = cairo::Context::new(&surface).unwrap();
        w.draw(&cr, size, size);
    }
    surface.flush();
    surface
}

fn canvas_shows_the_picture_over_a_checkerboard() {
    const GREY: u32 = 0xFFCC_CCCC;
    const RED_ARGB: u32 = 0xFFFF_0000;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("small.png");
    let mut image = Image::new(4, 3, Rgba::WHITE);
    image.set(0, 0, Rgba::TRANSPARENT);
    image.set(1, 1, RED);
    write_png(&path, &image);
    let w = window();
    assert!(w.open(&path));

    // 100%: a 4 × 3 picture in a 20 × 20 canvas starts at (8, 8).
    let mut s = render(&w, 20);
    assert_eq!(surface_pixel(&mut s, 7, 8), 0, "outside the picture");
    assert_eq!(surface_pixel(&mut s, 8, 8), GREY, "checkerboard under transparency");
    assert_eq!(surface_pixel(&mut s, 9, 9), RED_ARGB);
    assert_eq!(surface_pixel(&mut s, 10, 9), 0xFFFF_FFFF);
    assert_eq!(surface_pixel(&mut s, 12, 9), 0, "right of the picture");

    // 200%: 8 × 6, starting at (6, 7); pixel (1, 1) covers (8..10, 9..11).
    act(&w, "win.zoom-in");
    act(&w, "win.zoom-in");
    let mut s = render(&w, 20);
    for (x, y) in [(8, 9), (9, 10)] {
        assert_eq!(surface_pixel(&mut s, x, y), RED_ARGB, "({x}, {y})");
    }
    assert_eq!(surface_pixel(&mut s, 10, 9), 0xFFFF_FFFF);
    assert_eq!(surface_pixel(&mut s, 7, 8), GREY);
}

fn failures_are_reported_not_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let w = window();
    assert!(!w.open(&dir.path().join("missing.png")));
    assert!(!w.save_to(&dir.path().join("no/such/dir/x.png")));
    assert!(!w.save_to(Path::new("/")));
    assert_eq!(w.path(), None);
}

fn other_formats_open_without_a_file_to_save_to() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("a.png");
    write_png(&png, &Image::new(2, 2, RED));
    let tiff = dir.path().join("a.tiff");
    std::fs::copy(&png, &tiff).unwrap();
    let w = window();
    assert!(w.open(&tiff));
    assert_eq!(w.path(), None);
    assert_eq!(pixel(&w, 1, 1), RED);
}

fn file_helpers() {
    assert!(file::is_png(Path::new("a.PNG")));
    assert!(!file::is_png(Path::new("a.jpg")) && !file::is_png(Path::new("png")));
    assert_eq!(file::with_png_extension(Path::new("/t/a.jpg")), Path::new("/t/a.png"));
    assert_eq!(file::with_png_extension(Path::new("/t/a.png")), Path::new("/t/a.png"));
    assert_eq!(file::title(None, false), "Untitled");
    assert_eq!(file::title(Some(Path::new("/t/b.png")), true), "b.png *");
    let png = file::png_filter();
    assert_eq!(png.name().as_deref(), Some("PNG"));
    assert_eq!(png.to_gvariant().to_string(), "('PNG', [(uint32 1, 'image/png'), (0, '*.[pP][nN][gG]')])");
    let pictures = file::picture_filter();
    assert_eq!(pictures.name().as_deref(), Some("Pictures"));
    assert_eq!(pictures.to_gvariant().to_string(), "('Pictures', [(uint32 1, 'image/*')])");
}

fn color_conversion_round_trips() {
    let c = Rgba::new(1, 128, 254, 200);
    assert_eq!(from_gdk(&to_gdk(c)), c);
    assert_eq!(from_gdk(&gtk::gdk::RGBA::new(2.0, -1.0, 0.5, 1.0)), Rgba::new(255, 0, 128, 255));
}

// Unsaved changes ---------------------------------------------------------------

fn new_without_changes_replaces_at_once() {
    let w = window();
    let dir = tempfile::tempdir().unwrap();
    act(&w, "win.rotate-clockwise");
    assert!(w.save_to(&dir.path().join("a.png")));
    act(&w, "win.new");
    assert!(alert(&w).is_none());
    assert_eq!(w.status.label(), "800 × 600 · 100%");
}

fn new_with_changes_asks_first() {
    let w = window();
    act(&w, "win.rotate-clockwise");
    act(&w, "win.new");
    respond(&w, "cancel");
    assert_eq!(w.status.label(), "600 × 800 · 100%");
    act(&w, "win.new");
    respond(&w, "discard");
    assert_eq!(w.status.label(), "800 × 600 · 100%");
    assert!(!w.editor().doc.is_dirty());
}

fn save_from_the_dialog_saves_then_continues() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keep.png");
    let w = window();
    act(&w, "win.invert");
    assert!(w.save_to(&path));
    act(&w, "win.rotate-clockwise");
    act(&w, "win.new");
    respond(&w, "save");
    assert_eq!(file::load(&path).unwrap().width(), 600);
    assert_eq!(w.path(), None);
    assert_eq!(w.status.label(), "800 × 600 · 100%");
}

fn closing_with_changes_asks_first() {
    let w = window();
    act(&w, "win.invert");
    w.window.close();
    settle();
    assert!(w.window.is_visible());
    respond(&w, "cancel");
    assert!(w.window.is_visible());
    w.window.close();
    settle();
    respond(&w, "discard");
    assert!(!w.window.is_visible());
}

fn closing_without_changes_just_closes() {
    let w = window();
    w.window.close();
    settle();
    assert!(!w.window.is_visible());
}

fn main() {
    adw::init().expect("GTK needs a display (run through ./dev.sh)");
    let tests: &[(&str, fn())] = &[
        ("opens_with_a_blank_picture", opens_with_a_blank_picture),
        ("window_works_without_a_handle", window_works_without_a_handle),
        ("application_registers_shortcuts", application_registers_shortcuts),
        ("brush_stroke_paints_and_marks_unsaved", brush_stroke_paints_and_marks_unsaved),
        ("right_button_paints_with_the_secondary_color", right_button_paints_with_the_secondary_color),
        ("tool_options_reach_the_editor", tool_options_reach_the_editor),
        ("picker_updates_the_color_buttons", picker_updates_the_color_buttons),
        ("swap_colors_swaps_the_buttons", swap_colors_swaps_the_buttons),
        ("every_tool_can_be_chosen", every_tool_can_be_chosen),
        ("shapes_and_fill_through_the_canvas", shapes_and_fill_through_the_canvas),
        ("zoom_changes_the_canvas_size", zoom_changes_the_canvas_size),
        ("canvas_draws_at_any_zoom", canvas_draws_at_any_zoom),
        ("image_menu_rotates_and_flips", image_menu_rotates_and_flips),
        ("layer_panel_follows_the_document", layer_panel_follows_the_document),
        ("choosing_a_layer_row_makes_it_active", choosing_a_layer_row_makes_it_active),
        ("visibility_check_belongs_to_its_row", visibility_check_belongs_to_its_row),
        ("visibility_and_opacity_controls", visibility_and_opacity_controls),
        ("canvas_shows_the_picture_over_a_checkerboard", canvas_shows_the_picture_over_a_checkerboard),
        ("failed_save_says_why", failed_save_says_why),
        ("open_and_save_as_show_file_dialogs", open_and_save_as_show_file_dialogs),
        ("main_menu_has_the_file_actions", main_menu_has_the_file_actions),
        ("save_and_open_round_trip", save_and_open_round_trip),
        ("save_action_writes_to_the_open_file", save_action_writes_to_the_open_file),
        ("saving_layers_warns_that_they_are_merged", saving_layers_warns_that_they_are_merged),
        ("failures_are_reported_not_fatal", failures_are_reported_not_fatal),
        ("other_formats_open_without_a_file_to_save_to", other_formats_open_without_a_file_to_save_to),
        ("file_helpers", file_helpers),
        ("color_conversion_round_trips", color_conversion_round_trips),
        ("new_without_changes_replaces_at_once", new_without_changes_replaces_at_once),
        ("new_with_changes_asks_first", new_with_changes_asks_first),
        ("save_from_the_dialog_saves_then_continues", save_from_the_dialog_saves_then_continues),
        ("closing_with_changes_asks_first", closing_with_changes_asks_first),
        ("closing_without_changes_just_closes", closing_without_changes_just_closes),
    ];
    for (name, test) in tests {
        print!("test {name} ... ");
        test();
        settle();
        println!("ok");
    }
    println!("{} UI tests passed", tests.len());
}
