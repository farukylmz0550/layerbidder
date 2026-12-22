# Architecture

LayerBidder is a Rust workspace with a GTK4/libadwaita interface. It runs
fully offline: personal data stays on the user's own machine.

## Dependency rule

```
app ──► db ──► core ◄── report
```

- `core` is **independent of GTK**; it contains no UI types.
- `app` may use `db`, `report` and `core`.
- There are no circular dependencies.

This keeps calculation, 3MF parsing and formula logic testable without
the GUI, and the CLI (`--import`, `--calc`, …) uses the same code.

## Crates

### `crates/core` (GTK-free core)

| Module | Responsibility |
| --- | --- |
| `model.rs` | Plain data types: `PrinterProfile`, `Filament`, `PrintFilamentUsage`, `PrintRecord`, `Quote`, `Batch`, `AppSettings`, `ThemePreference` |
| `threemf/` | Extract slicer metadata from ZIP/OPC archives; adapters |
| `formula/` | TOML formula system: `parser` (validation), `evaluator` (evalexpr), `schema` (variable documentation + embedded defaults) |
| `calc/` | Cost engine (`engine`), quote pricing (`quote`) and explained results (`trace`) |
| `backup.rs` | Versioned ZIP backup/restore |
| `error.rs` | `CoreError` — English, human-readable messages |

### `crates/db` (SQLite)

`rusqlite` (bundled SQLite). `Store` owns the connection; write operations
take `&mut self` and run inside a transaction.

- `migrations.rs` — numbered migrations applied inside a transaction and
  recorded in the `schema_version` table (idempotent).
- `store/printers.rs` — printer CRUD.
- `store/filaments.rs` — filament CRUD.
- `store/prints.rs` — print records: save, list, get, search, delete.
- `store/quotes.rs` — quotes: save, update, list, get, delete.
- `store.rs` — settings (`settings` key/value) and shared helpers.

The database lives at `~/.local/share/layer-bidder/layerbidder.db`
(WAL, `foreign_keys=ON`, `busy_timeout=5000`).

Schema (summary):

- `printers` — name (unique), power, purchase price, lifetime,
  amortization rate, `other_params` (JSON).
- `filaments` — name (unique), material, price per kg, spool grams,
  density, color.
- `prints` + `print_filaments` — print records and filament snapshots.
- `quotes` — quotes derived from prints; discount and price snapshot.
- `batches` — table reserved for batch calculation (no UI yet).
- `settings` — key/value settings.

Foreign keys use `ON DELETE SET NULL` / `CASCADE`: deleting a printer or
filament still leaves history records with their own snapshots.

### `crates/report`

Crate reserved for PDF and XLSX export. The dependencies (`printpdf`,
`rust_xlsxwriter`) are declared, but the production code is still a
skeleton.

### `app` (GTK4 + libadwaita)

- `main.rs` — application entry point; `AdwNavigationSplitView`
  (sidebar for more than 6 equal views) and `AdwToastOverlay`.
- `state.rs` — shared `AppCtx`: database (`RefCell<Store>`), settings,
  active formula set, source/error information and toast helper.
- `cli.rs` — command line that never starts GTK: `--import`,
  `--validate-formulas`, `--db-check`, `--calc`.
- `i18n.rs` — multilingual interface with TOML catalogs embedded at
  compile time (details: [i18n.md](i18n.md)).
- `pages/` — one file per sidebar entry: `dashboard`, `import`,
  `history`, `quotes`, `printers`, `filaments`, `settings`.

## Data flows

### Print import

1. The user picks a `.3mf` file with the file chooser.
2. `threemf::parse_file` → `ExtractedMetadata`.
3. The preview dialog shows what was found and what is missing.
4. On confirmation: matching printer and filaments are looked up, and
   `calc::calculate` computes the cost with the current formula set.
5. A `PrintRecord` (with the full calculation snapshot) is written to
   the database.

### Quote

1. A saved print is selected on the Quotes page.
2. The **profit rate** starts from the settings default and can be
   changed for this quote; a **discount** (%) is entered. Title and
   customer are optional.
3. `calc::calculate_quote` takes the print snapshot as input and
   re-evaluates the `[formulas]` section with `profit_rate` and
   `discount_rate`.
4. The result (including `final_price`) is stored as a `Quote`.

The profit and discount math also lives in TOML (`profit_amount`,
`selling_price`, `discount_amount`, `final_price`); no formula is
hardcoded. The saved print snapshot is not modified by a quote.

## Formula system

Details: [formulas.md](formulas.md). In short:

- Two sections: `[per_filament]` (per filament, outputs are summed) and
  `[formulas]` (once per print).
- Resolution order: user file → config default → embedded default.
- Syntax, unknown-variable and cycle validation before use.
- Arithmetic only; no shell or code execution.

## Reading 3MF

Details: [threemf.md](threemf.md). No mesh rendering; only slicer
metadata is read. Missing data becomes `None` plus an English warning.

## Backup

`backup.rs` carries the following inside a ZIP:

- `manifest.json` — `version`, `created_at`, `files`
- `layerbidder.db` (+ `-wal` when present)
- `formulas.toml` (when an active formula file exists)

On restore the manifest is validated first, the current connection is
closed, stale `-wal`/`-shm` sidecars are removed, and only then are the
files replaced. A newer manifest version is refused.

## Error handling

- `core` error messages are English; UI strings are translated into the
  selected language. `db` and `app` messages are Turkish.
- `CoreError`, `DbError` and `ReportError` are defined with `thiserror`.
- In the GUI, simple feedback is a toast; destructive actions ask for
  confirmation first (HIG: cancel on the left, concrete verb label).
- CLI exit codes: `0` success, `1` runtime/IO error, `2` validation
  error, `101` panic (tests expect this never to happen).

## Test strategy

1. **Rust unit tests** (`cargo test --workspace`): calculation accuracy
   with known numbers, 3MF adapters with synthetic fixtures, formula
   validation, migration idempotency, backup roundtrip.
2. **Python adversarial suite** (`python3 -m unittest discover -s
   tests/python -v`): runs the real compiled binary with a sandboxed
   `HOME`; tries corrupt archives/XML/JSON/TOML, extreme values, random
   flags and headless environments. A panic or hang is a failure.
3. GUI smoke test: if a display is available, the app must start
   without panicking.

## Design decisions

- **GTK-free core** — so calculation and parsing can be tested without a
  desktop.
- **Snapshot semantics** — history records are unaffected by later
  formula or profile changes; every record carries its own calculation.
- **Formulas in TOML** — the user can change the calculation logic without
  recompiling.
- **No shell** — formulas are numeric expressions only.
- **Offline and local** — no cloud, no account, no external API.
- **GNOME HIG** — `AdwNavigationSplitView`, boxed lists, `AdwStatusPage`,
  toast vs. `AlertDialog`, Adwaita typography.

## Known gaps

- The `report` crate does not produce PDF/XLSX yet.
- The `Batch` model and `batches` table are not used by the UI.
- `PrinterProfile.other_params` is not wired into the formula engine.
- There is no shared "live preview"; calculation happens in the import
  and quote flows.
- The UI is available in 6 languages; CLI output and `db` error messages
  are Turkish, `core` error messages are English
  ([i18n.md](i18n.md)).
