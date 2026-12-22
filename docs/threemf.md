# Reading 3MF

3MF is a ZIP archive (an OPC package). LayerBidder does not render mesh
data; it only reads the **metadata** the slicer wrote into the archive
and prepares it for cost calculation.

## Pipeline

`threemf::parse_file(path)` → the ZIP is opened → `metadata::extract()`
runs all adapters → `ExtractedMetadata` is returned.

Every missing field stays `None`; the UI shows it with an "enter
manually" warning. An unrecognized file is not an error: everything
possible is extracted, and the rest becomes a warning.

## Adapters

| File | Used by | Extracted |
| --- | --- | --- |
| `Metadata/slice_info.config` | Bambu Studio, OrcaSlicer, Creality Print | Time (seconds), plate count, per filament slot `used_g`, `used_m`, `flush_g`, type, color |
| `Metadata/project_settings.config` | Bambu Studio, OrcaSlicer, Creality Print | Printer model, filament types (`filament_type`), colors (`filament_colour`) |
| `Metadata/Slic3r_PE.config` | PrusaSlicer | Printer (`printer_model`, `printer_settings_id`), filament types (`filament_type`, `filament_settings_id`), application name |
| `3D/3dmodel.model` | All (core 3MF) | `Application` metadata, `Printer` / `Printer_name` when present |

Cura writes its settings as metadata inside `3D/3dmodel.model`, so the
same adapter is used for Cura (`Cura/` entries, when present, also let the
slicer name be inferred).

`project_settings.config` and `Slic3r_PE.config` values are accepted both
as JSON arrays (`["PLA","PETG"]`) and semicolon-separated strings
(`"PLA;PETG"`).

## Priority and merging

1. When `slice_info.config` exists, **time and filament consumption**
   come from it; for multi-plate jobs the plates are summed and a
   warning is added.
2. If the printer name or filament identity is missing, config files fill
   it in.
3. The slicer name is inferred last, from `Application` metadata or from
   the files present in the archive.

If the same slot appears on several plates, `merge_slot` folds it into
one row: weight, length and purge values are summed; type/color keep the
first non-empty value.

## Output (`ExtractedMetadata`)

| Field | Meaning |
| --- | --- |
| `slicer` | Slicer name (e.g. `BambuStudio 1.9.4`) |
| `printer` | Printer name/model |
| `duration_hours` | Estimated print duration (hours) |
| `filaments` | Per-slot `FilamentUsage` list |
| `warnings` | English descriptions of missing/unreadable data |
| `sources` | Archive entries that contributed data |

`FilamentUsage`:

| Field | Meaning |
| --- | --- |
| `slot` | 1-based filament slot |
| `material` | `PLA`, `PETG`, … |
| `color` | `#RRGGBB` |
| `weight_g` | Model weight (grams) |
| `length_m` | Filament length used (metres) |
| `purge_waste_g` | Purge/waste material (grams) |

## When weight cannot be found

If the file only carries filament types (e.g. an unsliced project), slots
are filled with type/color and this warning is added (core messages are
English): “Filament weights are missing from the file; enter them
manually”.

If there is no filament at all: “No filament information found in the
file; enter it manually”. Missing time is warned about the same way.

## Limits

- Mesh, geometry and per-object cost breakdown are not read.
- Only totals are taken from Bambu/Orca plate details.
- Encrypted/password-protected 3MF is not supported (if the ZIP cannot be
  opened, a readable error is returned).
- Corrupt ZIP → `failed to read 3MF file`; missing metadata → warning,
  not an error.

## Command line

```sh
layerbidder --import model.3mf
```

The output is the `ExtractedMetadata` structure as JSON (the same data as
the GUI preview). This command does not start GTK, so it is safe in tests
and automation.

## Tests

Each adapter has its own unit tests (`crates/core/src/threemf/adapters/*.rs`)
and `tests/python/test_import_adversarial.py` verifies CLI behaviour on
corrupt/incomplete archives.
