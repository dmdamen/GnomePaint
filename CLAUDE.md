# Gnome Paint

Rust GTK 4 / libadwaita image editor (Paint.NET-style). App ID `io.github.dmdamen.GnomePaint`.

- All tooling runs in podman through `./dev.sh`; install nothing on the host. No Flatpak.
- TDD: failing test first for every feature and fix.
- `./dev.sh check` before every commit: fmt, clippy, tests, ≥95% line coverage, `cargo mutants --in-diff`.
  A surviving mutant needs a test; exclusions in `.cargo/mutants.toml` only with a reason.
- Logic belongs in `crates/gnome-paint-core`; `crates/gnome-paint` only wires widgets to it.
- License GPL-2.0-only. No personal email addresses anywhere.
