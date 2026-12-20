# Formulas

Cost calculation is not hardcoded in LayerLedger. All arithmetic comes
from TOML formula files evaluated with `evalexpr`, so the user can change
the calculation logic without recompiling.

## Where is the formula file read from?

Order (the first valid source wins):

1. External `.toml` selected via Settings → *Choose formula file*
   (the `formula_path` setting in the database).
2. `~/.config/layer-ledger/formulas.toml`
3. The default embedded in the application (`formulas/default.toml`).

If the file is broken, the app falls back to the embedded default and
shows the error in a red banner on the Settings page.

## File structure

There are two sections; both are optional, but at least one formula must
be defined:

```toml
# Evaluated per filament; outputs are summed across all filaments.
[per_filament]
filament_weight_kg = "filament_weight_g / 1000"
filament_cost = "filament_weight_kg * filament_price_per_kg"

# Evaluated once per print.
[formulas]
total_cost = "filament_cost + electricity_cost"
selling_price = "total_cost * 1.3"
```

### Evaluation order

1. The `[per_filament]` section is evaluated **separately for each
   filament** (required for correct multi-filament results).
2. Each formula's output is **summed** across filaments (`filament_cost`,
   `waste_cost`, …).
3. The `[formulas]` section is evaluated **once** per print; engine
   variables and the summed filament outputs are available as inputs.

Formulas inside a section run in dependency order (topological), not
alphabetical order.

## Input variables (provided by the engine)

| Variable | Description |
| --- | --- |
| `filament_weight_g` | Filament weight used by the print (grams) |
| `purge_waste_g` | Purge/waste material weight (grams) |
| `filament_price_per_kg` | Filament price per kilogram |
| `power_watts` | Printer power consumption (watts) |
| `duration_hours` | Print duration (hours) |
| `electricity_price` | Electricity price per kilowatt-hour |
| `printer_purchase_price` | Printer purchase price |
| `printer_lifetime_hours` | Expected printer lifetime (printing hours) |
| `amortization_rate` | Amortization rate (0–100%) |
| `waste_rate` | Waste rate (%) |
| `profit_rate` | Profit rate (%) |
| `discount_rate` | Quote discount rate (%) — `0` in print calculations |

Inside `[per_filament]`, `filament_weight_g`, `purge_waste_g` and
`filament_price_per_kg` are that filament's values; inside `[formulas]`
the weight is the total and the price is the weighted average.

When creating a quote, `profit_rate` starts from the settings default
(adjustable for the quote) and `discount_rate` is used only by quotes;
the saved print snapshot is unchanged.

## Default outputs

`[per_filament]`:

| Output | Description |
| --- | --- |
| `filament_weight_kg` | Filament weight (kg) |
| `filament_cost` | Filament cost |
| `waste_cost` | Waste/purge cost |

`[formulas]`:

| Output | Description |
| --- | --- |
| `electricity_cost` | Electricity cost |
| `amortization_cost` | Amortization cost |
| `total_cost` | Total print cost (excluding profit) |
| `profit_amount` | Profit amount |
| `selling_price` | Suggested selling price |
| `discount_amount` | Discount amount |
| `final_price` | Quote price (after discount) |

These are default names; you can use any names in your own formulas.
`[formulas]` can see the engine inputs in addition to the
`[per_filament]` outputs.

## Expression language

`evalexpr` syntax:

- Arithmetic: `+ - * / %`, parentheses.
- Comparison: `== != < <= > >=`.
- Logic: `&&`, `||`, `!`.
- Conditional: `if(condition, a, b)`.
- Built-in functions: `min`, `max`, `floor`, `ceil`, `round`, `len`,
  `contains`, `contains_any`, `typeof`, `bitand`, `bitor`, `bitxor`,
  `bitnot`, `shl`, `shr`.
- Namespaces: `math::sqrt(x)`, `math::pow(x, y)`, `str::from(x)`, etc.

Comments can be written as `// line` and `/* block */`. **No code or
shell can be executed** — expressions are numeric trees only.

## Validation rules

Before a formula file is used, the following are checked and all errors
are reported together:

- TOML syntax,
- expression syntax (evalexpr),
- unknown variables,
- circular dependencies (e.g. `a = "b + 1"`, `b = "a + 1"`).

During evaluation:

- missing input variable → readable error,
- infinite/NaN result (division by zero) → error.

Core formula error messages are English; the format is
`[section] 'formula': message`. UI strings are translated into the
selected language.

## Example calculation

100 g PLA (400 ₺/kg), 5 g purge, 5 hours, 200 W, 3 ₺/kWh, 12,000 ₺ printer,
10,000 hour lifetime, 100% amortization, 5% waste, 30% profit:

- filament: `0.1 kg × 400 = 40`
- waste: `5/1000 × 400 + 40 × 5/100 = 2 + 2 = 4`
- electricity: `0.2 kW × 5 h × 3 = 3`
- amortization: `12000 × 1.0 × 5/10000 = 6`
- total: `40 + 4 + 3 + 6 = 53`
- profit: `15.9` → selling: `68.9`
- 10% discount → quote price: `62.01`

## Command line

```sh
# Validate the embedded defaults
layerledger --validate-formulas default

# Validate your own file
layerledger --validate-formulas ~/myformulas.toml

# Calculate (with JSON input)
layerledger --calc input.json --formulas ~/myformulas.toml
```

The `--calc` input contains `printer`, `duration_hours`, `electricity_price`,
`waste_rate`, `profit_rate` and `filaments`; the output is JSON with all
values and an explanation (`trace`) for every formula.

## Tips

- Do not mix units: weight in `g`, price per kg, time in hours.
- `[per_filament]` can see engine inputs and its own definitions only.
- In `[formulas]`, aggregated values such as `filament_cost` are ready to use.
- Avoid division by zero (e.g. `max(x, 0.0001)`) or expect an error.
- Names are case-sensitive.
