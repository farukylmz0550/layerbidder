# LayerBidder

Native Linux desktop application for **3D printing cost calculation and production
tracking**. Built with Rust (backend) and GTK4 + Libadwaita (UI), following the
GNOME Human Interface Guidelines.

LayerBidder calculates the real cost of a 3D print — filament, electricity,
printer amortization, purge/waste — and lets you save, compare, batch-calculate
and analyze print costs. It works fully offline.

## Features

- **Multilingual UI** — Turkish, English, Spanish, German, French and Russian
  interface, switchable from Settings.
- **3MF analyzer** — import `.3mf` files and extract filament usage, print
  duration, printer and slicer metadata (multi-filament aware, graceful when
  metadata is missing).
- **Printer profiles** — name, power consumption, purchase price, lifetime and
  amortization settings.
- **Filament management** — material type, price per kg, spool info, multiple
  filaments per print, purge/waste tracking.
- **Cost calculation engine** — transparent, component-by-component explanation
  of every cost.
- **Configurable formulas** — calculation formulas live in an external TOML file
  and can be changed without recompiling. Formulas are validated (unknown
  variables, circular dependencies) and safely evaluated.
- **Print history** — save, browse and search previous calculations, with a
  per-record detail view (cost breakdown, filaments, source file).
- **Customer quotes** — derive a quote from a saved print, adjust the profit
  rate (defaulted from settings) and enter a discount; the final price is
  computed by the formula set.
- **Comparison & batch calculations** — compare prints, compute combined
  production costs.
- **What-if analysis** — temporarily change inputs and see results without
  overwriting saved records.
- **Reports & backups** — PDF cost reports, XLSX export, ZIP backups with
  restore.

## Technology

| Layer      | Choice                                        |
|------------|-----------------------------------------------|
| Language   | Rust (workspace)                              |
| UI         | GTK4 + Libadwaita (GNOME HIG)                 |
| Database   | SQLite (`rusqlite`) with versioned migrations |
| Formulas   | TOML + safe expression evaluator (`evalexpr`) |
| 3MF parsing| `zip` + slicer-specific metadata adapters     |

## Project structure

```
layerbidder/
├── crates/
│   ├── core/      # GTK-independent: models, 3MF parser, formulas, calc engine
│   ├── db/        # SQLite persistence, migrations, backup/restore
│   └── report/    # PDF / XLSX export
├── app/           # GTK4 + Libadwaita application
├── data/          # Desktop file, gresource, temporary icon
├── formulas/      # Default formula set (TOML)
└── docs/          # Design decisions, formula documentation
```

Dependency rule: `app → db, report, core`; `core` has **no** GTK dependency.

## Building

```sh
cargo build --workspace        # build everything
cargo test  --workspace        # run tests
cargo run   --bin layerbidder  # run the app
```

Requirements: Rust (stable), `gtk4-devel`, `libadwaita-devel`, `libzip-devel`,
`gcc`, `pkg-config`.

### Flatpak

The Flatpak manifest lives in `flatpak/io.github.farukylmz0550.layerbidder.yml`
(GNOME 51 runtime, offline build with vendored Cargo sources).

```sh
# One-time prerequisites
sudo dnf install flatpak-builder
sudo flatpak install --system flathub \
  org.gnome.Sdk//51 org.freedesktop.Sdk.Extension.rust-stable//26.08
uv tool install flatpak-cargo-generator
flatpak-cargo-generator Cargo.lock -o flatpak/cargo-sources.json

# Build, install for the current user and run
flatpak-builder --user --install --force-clean build-dir \
  flatpak/io.github.farukylmz0550.layerbidder.yml
flatpak run io.github.farukylmz0550.layerbidder
```

## Configuration

- Database: `~/.local/share/layer-bidder/layerbidder.db`
- Formulas: `~/.config/layer-bidder/formulas.toml` (defaults are embedded and
  can be restored from the app)
- See `docs/formulas.md` for every variable, formula and operator,
  `docs/threemf.md` for the 3MF extraction pipeline,
  `docs/i18n.md` for the language catalogs and
  `docs/architecture.md` for the crate layout, database schema and design
  decisions.

## Development workflow

Work incrementally; after each major component run:

```sh
cargo build --workspace && cargo test --workspace && cargo clippy --workspace
```

Keep the project in a working state. Priority order:
1. Correct calculations, 2. Reliable 3MF parsing, 3. Safe configurable
formulas, 4. Maintainable architecture, 5. Native GNOME experience.

## License

[GPL-3.0-or-later](LICENSE)
