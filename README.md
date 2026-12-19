# Gnome Paint

A layered image editor for GNOME in the spirit of Paint.NET, written in Rust
with GTK 4 and libadwaita.

## Features

- **Tools:** brush, pencil, eraser, line, rectangle, ellipse (outline, fill or
  both), paint bucket with tolerance, colour picker. Left button paints with the
  primary colour, right button with the secondary one.
- **Layers:** add, delete, duplicate, move up and down, merge down, flatten;
  per-layer visibility and opacity.
- **Image:** rotate 90° either way, flip horizontally and vertically, invert
  colours, black and white.
- **History:** undo and redo for every change (100 steps).
- **Files:** opens anything GDK can read (PNG, JPEG, TIFF, …); saves PNG,
  atomically, merging the layers. Asks before discarding unsaved changes.
- **View:** zoom from 12.5% to 3200%, transparency checkerboard.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S | New, Open, Save, Save As |
| Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z) | Undo / Redo |
| Ctrl+Plus / Ctrl+Minus / Ctrl+0 | Zoom in / out / 100% |
| Ctrl+H / Ctrl+G | Rotate clockwise / counter-clockwise |
| Ctrl+Shift+I / Ctrl+Shift+G | Invert colours / Black and white |
| Ctrl+Shift+N / Ctrl+Shift+D / Ctrl+M / Ctrl+Shift+F | New layer, Duplicate, Merge down, Flatten |
| Ctrl+W / Ctrl+Q | Close |

## Development

Everything runs in a podman container (`container/Containerfile`); nothing is
installed on the host.

```sh
./dev.sh test          # fmt, clippy, all tests, and the ≥95% line-coverage gate
./dev.sh quick [args]  # cargo test without coverage (fast red/green loop)
./dev.sh mutants       # mutation testing (cargo-mutants); --diff for changes since HEAD
./dev.sh check         # test + mutants --diff: run before every commit
./dev.sh run           # run the app on your desktop (throwaway home folder)
./dev.sh install       # build and install natively in ~/.local
./dev.sh uninstall     # remove it from ~/.local again
```

Work test-first: write the failing test, then the code.

| Crate | What | Tests |
|---|---|---|
| `crates/gnome-paint-core` | Colours, images, layers, undo history, painting tools, rasterising, zoom | Unit tests |
| `crates/gnome-paint` | GTK 4 / libadwaita widgets and file I/O, kept thin | Headless UI tests (`tests/ui.rs`) under Weston |

## License

GPL-2.0-only. See [LICENSE](LICENSE).
