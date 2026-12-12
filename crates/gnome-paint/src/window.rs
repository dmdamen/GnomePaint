//! The main window: tools on the left, the canvas, layers on the right.

use std::cell::{Cell, Ref, RefCell};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gnome_paint_core::{Document, Editor, Image, Rgba, ShapeStyle, Tool, View};
use gtk::{cairo, gdk, gio, glib};

use crate::file;

/// Size of a new picture.
pub const NEW_SIZE: (u32, u32) = (800, 600);

const SHAPE_STYLES: [(ShapeStyle, &str); 3] = [
    (ShapeStyle::Outline, "Outline"),
    (ShapeStyle::Filled, "Filled"),
    (ShapeStyle::OutlineAndFill, "Outline and Fill"),
];

/// Actions that only change the document.
/// A menu action: its name and what it does.
type Action<T> = (&'static str, fn(&mut T));

const DOCUMENT_ACTIONS: &[Action<Document>] = &[
    ("undo", Document::undo),
    ("redo", Document::redo),
    ("flip-horizontal", |d| d.transform(Image::flip_horizontal)),
    ("flip-vertical", |d| d.transform(Image::flip_vertical)),
    ("rotate-clockwise", |d| d.transform(Image::rotate_clockwise)),
    ("rotate-counter-clockwise", |d| d.transform(Image::rotate_counter_clockwise)),
    ("invert", |d| d.adjust(Rgba::inverted)),
    ("black-and-white", |d| d.adjust(Rgba::gray)),
    ("layer-add", Document::add_layer),
    ("layer-delete", Document::delete_layer),
    ("layer-duplicate", Document::duplicate_layer),
    ("layer-up", Document::move_layer_up),
    ("layer-down", Document::move_layer_down),
    ("layer-merge-down", Document::merge_layer_down),
    ("flatten", Document::flatten),
];

/// Actions that only change the view.
const VIEW_ACTIONS: &[Action<View>] =
    &[("zoom-in", View::zoom_in), ("zoom-out", View::zoom_out), ("zoom-reset", |v| *v = View::default())];

struct State {
    editor: Editor,
    view: View,
    /// Where Save writes; only ever a PNG.
    path: Option<PathBuf>,
}

pub struct Inner {
    pub window: adw::ApplicationWindow,
    pub title: adw::WindowTitle,
    pub toasts: adw::ToastOverlay,
    pub canvas: gtk::DrawingArea,
    pub tools: Vec<(Tool, gtk::ToggleButton)>,
    pub primary: gtk::ColorDialogButton,
    pub secondary: gtk::ColorDialogButton,
    pub width: gtk::SpinButton,
    pub shape_style: gtk::DropDown,
    pub tolerance: gtk::SpinButton,
    pub layers: gtk::ListBox,
    pub opacity: gtk::Scale,
    pub status: gtk::Label,
    state: RefCell<State>,
    /// Set while widgets are being updated from the document, so their
    /// change handlers do not write back.
    updating: Cell<bool>,
}

/// The window; cheap to clone.
#[derive(Clone)]
pub struct PaintWindow(Rc<Inner>);

impl Deref for PaintWindow {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl PaintWindow {
    pub fn new() -> PaintWindow {
        let title = adw::WindowTitle::new("", "");
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        for (icon, action, tip) in [
            ("document-open-symbolic", "win.open", "Open"),
            ("document-save-symbolic", "win.save", "Save"),
            ("edit-undo-symbolic", "win.undo", "Undo"),
            ("edit-redo-symbolic", "win.redo", "Redo"),
        ] {
            let button = gtk::Button::builder().icon_name(icon).action_name(action).tooltip_text(tip).build();
            header.pack_start(&button);
        }
        let menu = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&main_menu()).build();
        header.pack_end(&menu);
        for (icon, action, tip) in
            [("zoom-in-symbolic", "win.zoom-in", "Zoom In"), ("zoom-out-symbolic", "win.zoom-out", "Zoom Out")]
        {
            let button = gtk::Button::builder().icon_name(icon).action_name(action).tooltip_text(tip).build();
            header.pack_end(&button);
        }

        // Tool options, like Paint.NET's toolbar.
        let primary = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
        primary.set_tooltip_text(Some("Primary color (left button)"));
        let secondary = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
        secondary.set_tooltip_text(Some("Secondary color (right button)"));
        let swap = gtk::Button::builder()
            .icon_name("object-flip-horizontal-symbolic")
            .action_name("win.swap-colors")
            .tooltip_text("Swap colors")
            .build();
        let width = gtk::SpinButton::with_range(1.0, 200.0, 1.0);
        let shape_style = gtk::DropDown::from_strings(&SHAPE_STYLES.map(|(_, n)| n));
        let tolerance = gtk::SpinButton::with_range(0.0, 100.0, 1.0);
        let options =
            gtk::Box::builder().spacing(6).margin_start(6).margin_end(6).margin_top(4).margin_bottom(4).build();
        for (label, widget) in [
            (None, primary.upcast_ref::<gtk::Widget>()),
            (None, swap.upcast_ref()),
            (None, secondary.upcast_ref()),
            (Some("Width"), width.upcast_ref()),
            (Some("Shapes"), shape_style.upcast_ref()),
            (Some("Tolerance %"), tolerance.upcast_ref()),
        ] {
            if let Some(label) = label {
                options.append(&gtk::Label::builder().label(label).margin_start(12).build());
            }
            options.append(widget);
        }

        // Tools.
        let tool_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_start(6).build();
        let mut tools: Vec<(Tool, gtk::ToggleButton)> = Vec::new();
        for tool in Tool::ALL {
            let button = gtk::ToggleButton::builder().label(tool.name()).build();
            if let Some((_, first)) = tools.first() {
                button.set_group(Some(first));
            }
            tool_box.append(&button);
            tools.push((tool, button));
        }

        // Canvas.
        let canvas = gtk::DrawingArea::builder().hexpand(true).vexpand(true).build();
        let scroller = gtk::ScrolledWindow::builder().child(&canvas).hexpand(true).vexpand(true).build();

        // Layers.
        let layers = gtk::ListBox::builder().css_classes(["boxed-list"]).build();
        let opacity = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        opacity.set_digits(0);
        opacity.set_draw_value(true);
        opacity.set_tooltip_text(Some("Layer opacity"));
        let layer_buttons = gtk::Box::builder().spacing(2).css_classes(["linked"]).build();
        for (icon, action, tip) in [
            ("list-add-symbolic", "win.layer-add", "Add New Layer"),
            ("list-remove-symbolic", "win.layer-delete", "Delete Layer"),
            ("edit-copy-symbolic", "win.layer-duplicate", "Duplicate Layer"),
            ("go-up-symbolic", "win.layer-up", "Move Layer Up"),
            ("go-down-symbolic", "win.layer-down", "Move Layer Down"),
        ] {
            let button = gtk::Button::builder().icon_name(icon).action_name(action).tooltip_text(tip).build();
            layer_buttons.append(&button);
        }
        let layer_panel = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_end(6)
            .width_request(200)
            .build();
        layer_panel.append(&gtk::Label::builder().label("Layers").css_classes(["heading"]).xalign(0.0).build());
        layer_panel.append(&gtk::ScrolledWindow::builder().child(&layers).vexpand(true).build());
        layer_panel.append(&opacity);
        layer_panel.append(&layer_buttons);

        let body = gtk::Box::builder().spacing(6).build();
        body.append(&tool_box);
        body.append(&scroller);
        body.append(&layer_panel);
        let status = gtk::Label::builder().xalign(0.0).margin_start(6).margin_top(2).margin_bottom(2).build();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&body));
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&options);
        view.set_content(Some(&toasts));
        view.add_bottom_bar(&status);
        let window = adw::ApplicationWindow::builder()
            .default_width(1200)
            .default_height(800)
            .width_request(360)
            .height_request(300)
            .content(&view)
            .build();

        let editor = Editor::new(Document::new(NEW_SIZE.0, NEW_SIZE.1));
        let this = PaintWindow(Rc::new(Inner {
            window,
            title,
            toasts,
            canvas,
            tools,
            primary,
            secondary,
            width,
            shape_style,
            tolerance,
            layers,
            opacity,
            status,
            state: RefCell::new(State { editor, view: View::default(), path: None }),
            updating: Cell::new(false),
        }));
        this.connect();
        // Handlers hold only weak references, so the GTK window owns the
        // state until it is destroyed; callers may drop their handle.
        let owner = RefCell::new(Some(this.clone()));
        this.window.connect_destroy(move |_| drop(owner.take()));
        this.show_settings();
        this.refresh();
        this
    }

    fn weak(&self) -> std::rc::Weak<Inner> {
        Rc::downgrade(&self.0)
    }

    fn connect(&self) {
        let w = self.weak();
        let with = move |f: &dyn Fn(&PaintWindow)| {
            if let Some(inner) = w.upgrade() {
                f(&PaintWindow(inner));
            }
        };

        for (name, f) in DOCUMENT_ACTIONS {
            self.add_action(name, with.clone(), move |this| {
                f(&mut this.editor_mut().doc);
                this.refresh();
            });
        }
        for (name, f) in VIEW_ACTIONS {
            self.add_action(name, with.clone(), move |this| {
                f(&mut this.state.borrow_mut().view);
                this.refresh_view();
            });
        }
        self.add_action("swap-colors", with.clone(), |this| {
            this.editor_mut().swap_colors();
            this.show_settings();
        });
        self.add_action("new", with.clone(), |this| {
            this.confirm_discard(|this| this.replace(Document::new(NEW_SIZE.0, NEW_SIZE.1), None));
        });
        self.add_action("open", with.clone(), |this| this.confirm_discard(PaintWindow::choose_file_to_open));
        self.add_action("save", with.clone(), |this| this.save(|_| {}));
        self.add_action("save-as", with.clone(), |this| this.choose_file_to_save(|_| {}));

        for (tool, button) in &self.tools {
            let (tool, with) = (*tool, with.clone());
            button.connect_toggled(move |b| {
                if b.is_active() {
                    with(&|this| this.editor_mut().tool = tool);
                }
            });
        }
        for button in [&self.primary, &self.secondary] {
            let with = with.clone();
            button.connect_rgba_notify(move |_| with(&|this| this.read_settings()));
        }
        let read = with.clone();
        self.width.connect_value_changed(move |_| read(&|this| this.read_settings()));
        let read = with.clone();
        self.tolerance.connect_value_changed(move |_| read(&|this| this.read_settings()));
        let read = with.clone();
        self.shape_style.connect_selected_notify(move |_| read(&|this| this.read_settings()));

        let select = with.clone();
        self.layers.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                let index = row.index();
                select(&|this| this.select_layer_row(index));
            }
        });
        let set = with.clone();
        self.opacity.connect_value_changed(move |scale| {
            let value = scale.value();
            set(&|this| this.set_opacity(value));
        });

        let draw = with.clone();
        self.canvas.set_draw_func(move |_, cr, w, h| draw(&|this| this.draw(cr, w, h)));
        let drag = gtk::GestureDrag::builder().button(0).build();
        let press = with.clone();
        drag.connect_drag_begin(move |g, x, y| press(&|this| this.canvas_press(x, y, g.current_button())));
        let motion = with.clone();
        drag.connect_drag_update(move |g, dx, dy| {
            if let Some(start) = g.start_point() {
                motion(&|this| this.canvas_drag(start, (dx, dy)));
            }
        });
        let release = with.clone();
        drag.connect_drag_end(move |_, _, _| release(&|this| this.canvas_release()));
        self.canvas.add_controller(drag);

        let close = with;
        self.window.connect_close_request(move |_| {
            let stop = Cell::new(false);
            close(&|this| stop.set(this.on_close_request()));
            if stop.get() { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
    }

    fn add_action(
        &self,
        name: &str,
        with: impl Fn(&dyn Fn(&PaintWindow)) + 'static,
        f: impl Fn(&PaintWindow) + 'static,
    ) {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(move |_, _| with(&f));
        self.window.add_action(&action);
    }

    // State -------------------------------------------------------------------

    pub fn editor(&self) -> Ref<'_, Editor> {
        Ref::map(self.state.borrow(), |s| &s.editor)
    }

    fn editor_mut(&self) -> std::cell::RefMut<'_, Editor> {
        std::cell::RefMut::map(self.state.borrow_mut(), |s| &mut s.editor)
    }

    pub fn view(&self) -> View {
        self.state.borrow().view
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.state.borrow().path.clone()
    }

    pub fn is_action_enabled(&self, name: &str) -> bool {
        self.window.lookup_action(name).is_some_and(|a| a.is_enabled())
    }

    fn set_action_enabled(&self, name: &str, enabled: bool) {
        if let Some(action) = self.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            action.set_enabled(enabled);
        }
    }

    // Widgets <-> editor ------------------------------------------------------

    /// Runs `f` with change handlers muted.
    fn updating(&self, f: impl FnOnce()) {
        self.updating.set(true);
        f();
        self.updating.set(false);
    }

    /// Copies the tool settings from the editor to the widgets.
    fn show_settings(&self) {
        let (tool, primary, secondary, width, style, tolerance) = {
            let e = self.editor();
            (e.tool, e.primary, e.secondary, e.width, e.shape_style, e.tolerance)
        };
        self.updating(|| {
            for (t, button) in &self.tools {
                button.set_active(*t == tool);
            }
            self.primary.set_rgba(&to_gdk(primary));
            self.secondary.set_rgba(&to_gdk(secondary));
            self.width.set_value(f64::from(width));
            let style = SHAPE_STYLES.iter().position(|(s, _)| *s == style).unwrap_or(0);
            self.shape_style.set_selected(style as u32);
            self.tolerance.set_value(f64::from(tolerance));
        });
    }

    /// Copies the tool settings from the widgets to the editor.
    fn read_settings(&self) {
        if self.updating.get() {
            return;
        }
        let mut e = self.editor_mut();
        e.primary = from_gdk(&self.primary.rgba());
        e.secondary = from_gdk(&self.secondary.rgba());
        e.width = self.width.value_as_int() as u32;
        e.shape_style = SHAPE_STYLES[self.shape_style.selected() as usize % SHAPE_STYLES.len()].0;
        e.tolerance = self.tolerance.value_as_int() as u8;
    }

    /// Updates everything after the document changed.
    pub fn refresh(&self) {
        self.refresh_layers();
        self.refresh_view();
    }

    fn refresh_layers(&self) {
        let (rows, active) = {
            let e = self.editor();
            let rows: Vec<(String, bool)> = e.doc.layers().iter().rev().map(|l| (l.name.clone(), l.visible)).collect();
            (rows, e.doc.layers().len() - 1 - e.doc.active())
        };
        self.updating(|| {
            self.layers.remove_all();
            let count = rows.len();
            for (row_index, (name, visible)) in rows.into_iter().enumerate() {
                let check = gtk::CheckButton::builder().active(visible).tooltip_text("Visible").build();
                let w = self.weak();
                let index = count - 1 - row_index;
                check.connect_toggled(move |c| {
                    if let Some(inner) = w.upgrade() {
                        PaintWindow(inner).set_layer_visible(index, c.is_active());
                    }
                });
                let label = gtk::Label::builder().label(name).xalign(0.0).hexpand(true).build();
                let row_box = gtk::Box::builder().spacing(6).margin_start(6).margin_end(6).build();
                row_box.append(&check);
                row_box.append(&label);
                let row = gtk::ListBoxRow::builder().child(&row_box).build();
                self.layers.append(&row);
            }
            self.layers.select_row(self.layers.row_at_index(active as i32).as_ref());
        });
    }

    fn refresh_view(&self) {
        let (size, title, status, opacity, can) = {
            let s = self.state.borrow();
            let doc = &s.editor.doc;
            let size = (doc.width(), doc.height());
            let layers = doc.layers().len();
            let can = [
                ("undo", doc.can_undo()),
                ("redo", doc.can_redo()),
                ("layer-delete", layers > 1),
                ("layer-merge-down", doc.active() > 0),
                ("layer-down", doc.active() > 0),
                ("layer-up", doc.active() + 1 < layers),
                ("flatten", layers > 1),
            ];
            let opacity = f64::from(doc.layers()[doc.active()].opacity) * 100.0 / 255.0;
            let title = file::title(s.path.as_deref(), doc.is_dirty());
            (s.view.content_size(size), title, s.view.status(size), opacity.round(), can)
        };
        for (name, enabled) in can {
            self.set_action_enabled(name, enabled);
        }
        self.title.set_title(&title);
        self.window.set_title(Some(&format!("{title} – Gnome Paint")));
        self.status.set_label(&status);
        self.canvas.set_content_width(size.0);
        self.canvas.set_content_height(size.1);
        self.updating(|| self.opacity.set_value(opacity));
        self.canvas.queue_draw();
    }

    fn select_layer_row(&self, row: i32) {
        if self.updating.get() {
            return;
        }
        {
            let mut e = self.editor_mut();
            let index = e.doc.layers().len() as i32 - 1 - row;
            e.doc.set_active(index as usize);
        }
        self.refresh_view();
    }

    fn set_layer_visible(&self, index: usize, visible: bool) {
        if self.updating.get() {
            return;
        }
        self.editor_mut().doc.set_layer_visible(index, visible);
        self.refresh_view();
    }

    fn set_opacity(&self, percent: f64) {
        if self.updating.get() {
            return;
        }
        {
            let mut e = self.editor_mut();
            let active = e.doc.active();
            e.doc.set_layer_opacity(active, (percent * 255.0 / 100.0).round() as u8);
        }
        self.refresh_view();
    }

    // Canvas -------------------------------------------------------------------

    fn to_image(&self, x: f64, y: f64) -> (i32, i32) {
        let s = self.state.borrow();
        let size = (s.editor.doc.width(), s.editor.doc.height());
        s.view.to_image((self.canvas.width(), self.canvas.height()), size, (x, y))
    }

    /// A press of mouse `button` (`gdk::BUTTON_PRIMARY`, …) on the canvas at
    /// widget point (x, y).
    pub fn canvas_press(&self, x: f64, y: f64, button: u32) {
        let p = self.to_image(x, y);
        let picked = {
            let mut e = self.editor_mut();
            e.press(p, button == gdk::BUTTON_SECONDARY);
            e.tool == Tool::Picker
        };
        if picked {
            self.show_settings();
        }
        self.canvas.queue_draw();
    }

    /// The pointer moved `offset` away from where the drag started.
    pub fn canvas_drag(&self, start: (f64, f64), offset: (f64, f64)) {
        let p = self.to_image(start.0 + offset.0, start.1 + offset.1);
        self.editor_mut().drag(p);
        self.canvas.queue_draw();
    }

    pub fn canvas_release(&self) {
        self.editor_mut().release();
        self.refresh_view();
    }

    /// Paints the canvas, `width` × `height` widget pixels, onto `cr`.
    pub fn draw(&self, cr: &cairo::Context, width: i32, height: i32) {
        let s = self.state.borrow();
        let picture = s.editor.doc.composite();
        let size = (picture.width(), picture.height());
        let (ox, oy) = s.view.origin((width, height), size);
        let (cw, ch) = s.view.content_size(size);
        let _ = paint_picture(cr, &picture, (ox, oy), (cw, ch), s.view.zoom);
    }

    // Files ---------------------------------------------------------------------

    fn replace(&self, doc: Document, path: Option<PathBuf>) {
        {
            let mut s = self.state.borrow_mut();
            s.editor.doc = doc;
            s.path = path;
        }
        self.refresh();
    }

    /// Opens a picture; reports failure in a toast.
    pub fn open(&self, path: &Path) -> bool {
        match file::load(path) {
            Ok(image) => {
                // Save only ever writes PNG, so other formats start without a file.
                let target = file::is_png(path).then(|| path.to_owned());
                self.replace(Document::from_image(image), target);
                true
            }
            Err(e) => {
                self.toast(&format!("Could not open {}: {e}", path.display()));
                false
            }
        }
    }

    /// Saves the picture, flattened, as a PNG at `path`.
    pub fn save_to(&self, path: &Path) -> bool {
        let path = file::with_png_extension(path);
        let (picture, layers) = {
            let e = self.editor();
            (e.doc.composite(), e.doc.layers().len())
        };
        if let Err(e) = file::save_png(&path, &picture) {
            self.toast(&format!("Could not save {}: {e}", path.display()));
            return false;
        }
        {
            let mut s = self.state.borrow_mut();
            s.editor.doc.mark_saved();
            s.path = Some(path);
        }
        if layers > 1 {
            self.toast("Saved as PNG: the layers were merged in the file");
        }
        self.refresh_view();
        true
    }

    /// Saves to the current file, or asks for one; then runs `then`.
    fn save(&self, then: impl Fn(&PaintWindow) + 'static) {
        match self.path() {
            Some(path) => {
                if self.save_to(&path) {
                    then(self);
                }
            }
            None => self.choose_file_to_save(then),
        }
    }

    fn choose_file_to_save(&self, then: impl Fn(&PaintWindow) + 'static) {
        let dialog = gtk::FileDialog::builder().title("Save Picture").default_filter(&file::png_filter()).build();
        let name = self.path().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        dialog.set_initial_name(Some(&name.unwrap_or_else(|| "Untitled.png".into())));
        let w = self.weak();
        dialog.save(Some(&self.window), gio::Cancellable::NONE, move |result| {
            if let (Some(inner), Some(path)) = (w.upgrade(), result.ok().and_then(|f| f.path())) {
                let this = PaintWindow(inner);
                if this.save_to(&path) {
                    then(&this);
                }
            }
        });
    }

    fn choose_file_to_open(&self) {
        let dialog = gtk::FileDialog::builder().title("Open Picture").default_filter(&file::picture_filter()).build();
        let w = self.weak();
        dialog.open(Some(&self.window), gio::Cancellable::NONE, move |result| {
            if let (Some(inner), Some(path)) = (w.upgrade(), result.ok().and_then(|f| f.path())) {
                PaintWindow(inner).open(&path);
            }
        });
    }

    fn toast(&self, message: &str) {
        self.toasts.add_toast(adw::Toast::new(message));
    }

    // Unsaved changes -----------------------------------------------------------

    /// Runs `then` once unsaved changes are saved or the user lets them go.
    fn confirm_discard(&self, then: impl Fn(&PaintWindow) + 'static) {
        if !self.editor().doc.is_dirty() {
            then(self);
            return;
        }
        let dialog = adw::AlertDialog::new(
            Some("Save Changes?"),
            Some("The picture has unsaved changes. Changes which are not saved will be lost."),
        );
        dialog.add_responses(&[("cancel", "_Cancel"), ("discard", "_Discard"), ("save", "_Save")]);
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let then = Rc::new(then);
        let w = self.weak();
        dialog.connect_response(None, move |_, response| {
            let Some(inner) = w.upgrade() else { return };
            let this = PaintWindow(inner);
            match response {
                "discard" => then(&this),
                "save" => {
                    let then = then.clone();
                    this.save(move |this| (*then)(this));
                }
                _ => {}
            }
        });
        dialog.present(Some(&self.window));
    }

    /// Returns whether to keep the window open.
    fn on_close_request(&self) -> bool {
        if !self.editor().doc.is_dirty() {
            return false;
        }
        // The answer arrives while the dialog is still open, and a window
        // with an open dialog ignores close(); the user has decided, so
        // destroy it.
        self.confirm_discard(|this| this.window.destroy());
        true
    }
}

impl Default for PaintWindow {
    fn default() -> Self {
        PaintWindow::new()
    }
}

fn main_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let section = |items: &[(&str, &str)]| {
        let s = gio::Menu::new();
        for (label, action) in items {
            s.append(Some(label), Some(action));
        }
        s
    };
    menu.append_section(
        None,
        &section(&[("_New", "win.new"), ("_Open…", "win.open"), ("_Save", "win.save"), ("Save _As…", "win.save-as")]),
    );
    menu.append_submenu(
        Some("_Image"),
        &section(&[
            ("Flip _Horizontal", "win.flip-horizontal"),
            ("Flip _Vertical", "win.flip-vertical"),
            ("Rotate 90° _Clockwise", "win.rotate-clockwise"),
            ("Rotate 90° C_ounter-Clockwise", "win.rotate-counter-clockwise"),
            ("_Flatten", "win.flatten"),
        ]),
    );
    menu.append_submenu(
        Some("_Layers"),
        &section(&[
            ("_Add New Layer", "win.layer-add"),
            ("_Delete Layer", "win.layer-delete"),
            ("D_uplicate Layer", "win.layer-duplicate"),
            ("_Merge Layer Down", "win.layer-merge-down"),
            ("Move Layer _Up", "win.layer-up"),
            ("Move Layer D_own", "win.layer-down"),
        ]),
    );
    menu.append_submenu(
        Some("_Adjustments"),
        &section(&[("_Invert Colors", "win.invert"), ("_Black and White", "win.black-and-white")]),
    );
    menu.append_section(None, &section(&[("Actual _Size", "win.zoom-reset")]));
    menu
}

/// Draws the picture over a checkerboard (which shows transparency).
fn paint_picture(
    cr: &cairo::Context,
    picture: &Image,
    origin: (f64, f64),
    content: (i32, i32),
    zoom: f64,
) -> Result<(), cairo::Error> {
    let (w, h) = (picture.width() as i32, picture.height() as i32);
    cr.save()?;
    cr.translate(origin.0, origin.1);
    cr.rectangle(0.0, 0.0, f64::from(content.0), f64::from(content.1));
    cr.clip();
    let checker = cairo::ImageSurface::create(cairo::Format::Rgb24, 16, 16)?;
    {
        let c = cairo::Context::new(&checker)?;
        c.set_source_rgb(1.0, 1.0, 1.0);
        c.paint()?;
        c.set_source_rgb(0.8, 0.8, 0.8);
        c.rectangle(0.0, 0.0, 8.0, 8.0);
        c.rectangle(8.0, 8.0, 8.0, 8.0);
        c.fill()?;
    }
    let pattern = cairo::SurfacePattern::create(&checker);
    pattern.set_extend(cairo::Extend::Repeat);
    cr.set_source(&pattern)?;
    cr.paint()?;
    let surface = cairo::ImageSurface::create_for_data(picture.to_cairo_argb(), cairo::Format::ARgb32, w, h, w * 4)?;
    cr.scale(zoom, zoom);
    cr.set_source_surface(&surface, 0.0, 0.0)?;
    cr.source().set_filter(cairo::Filter::Nearest);
    cr.paint()?;
    cr.restore()
}

pub fn to_gdk(c: Rgba) -> gdk::RGBA {
    let f = |v: u8| f32::from(v) / 255.0;
    gdk::RGBA::new(f(c.r), f(c.g), f(c.b), f(c.a))
}

pub fn from_gdk(c: &gdk::RGBA) -> Rgba {
    let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba::new(u(c.red()), u(c.green()), u(c.blue()), u(c.alpha()))
}
