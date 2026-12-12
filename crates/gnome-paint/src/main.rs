fn main() -> gtk::glib::ExitCode {
    use gtk::prelude::*;
    gnome_paint::application::build().run()
}
