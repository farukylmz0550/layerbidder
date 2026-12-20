#!/usr/bin/env python3
"""Hostile calculation inputs: absurd magnitudes, boundary values and a
seeded random fuzz loop.

Rules: never panic, never hang, and whenever the engine reports success
every output must be a finite number (no NaN/Infinity leaking into the
UI or the database snapshot).
"""

from __future__ import annotations

import json
import math
import random
import unittest

from helpers import CliTestCase, assert_all_finite, valid_calc_input


class CalcFuzz(CliTestCase):
    def calc(self, payload, formulas=None, timeout=20):
        inp = self.tmp / "girdi.json"
        if isinstance(payload, (dict, list)):
            inp.write_text(json.dumps(payload), encoding="utf-8")
        else:
            inp.write_text(str(payload), encoding="utf-8")
        args = ["--calc", str(inp)]
        if formulas is not None:
            args += ["--formulas", formulas]
        return self.cli(*args, timeout=timeout)

    # ---- sanity: known numbers → known results --------------------------
    def test_known_answer(self):
        # filament 40; purge 5 g → 2; waste 5% of 40 → 2; electricity 3;
        # amortization 6 → total 53, selling 53 × 1.3 = 68.9
        out = self.assert_ok_json(self.calc(valid_calc_input()), "bilinen sayılar")
        values = out["values"]
        self.assertAlmostEqual(values["filament_cost"], 40.0, places=5)
        self.assertAlmostEqual(values["electricity_cost"], 3.0, places=5)
        self.assertAlmostEqual(values["amortization_cost"], 6.0, places=5)
        self.assertAlmostEqual(values["total_cost"], 53.0, places=5)
        self.assertAlmostEqual(values["selling_price"], 68.9, places=5)

    # ---- structural garbage --------------------------------------------
    def test_not_json(self):
        self.assert_graceful(self.calc("{bu json değil"), "bozuk JSON")

    def test_empty_file(self):
        self.assert_graceful(self.calc(""), "boş dosya")

    def test_json_nan_literal(self):
        # JSON has no NaN — must be rejected, not silently parsed.
        p = self.tmp / "nan.json"
        p.write_text('{"duration_hours": NaN, "printer": {}}', encoding="utf-8")
        cp = self.cli("--calc", str(p))
        self.assert_graceful(cp, "NaN literal")

    def test_deeply_nested_json(self):
        deep = "[" * 5000 + "]" * 5000
        self.assert_graceful(self.calc(deep), "5000 iç içe liste")

    def test_missing_printer(self):
        bad = valid_calc_input()
        del bad["printer"]
        self.assert_graceful(self.calc(bad), "yazıcı yok")

    def test_missing_filaments(self):
        bad = valid_calc_input(filaments=[])
        cp = self.calc(bad)
        self.assert_graceful(cp, "filaments boş")
        self.assertIn(cp.returncode, (1, 2), cp.stderr)
        self.assertIn("filament", cp.stderr.lower())

    def test_unknown_fields_ignored(self):
        payload = valid_calc_input(extra_field="beni yok say")
        self.assert_ok_json(self.calc(payload), "bilinmeyen alan")

    # ---- hostile numbers -------------------------------------------------
    def test_out_of_range_rates(self):
        for key in ("waste_rate", "profit_rate"):
            for value in (-1.0, 100.0001, 1e9):
                with self.subTest(field=key, value=value):
                    cp = self.calc(valid_calc_input(**{key: value}))
                    self.assert_graceful(cp, f"{key}={value}")
                    if cp.returncode == 0:
                        # accepted → results must still be finite
                        assert_all_finite(self, json.loads(cp.stdout))

    def test_huge_magnitudes(self):
        cp = self.calc(
            valid_calc_input(
                duration_hours=1e308,
                electricity_price=1e308,
                printer={
                    "name": "Devasa",
                    "power_watts": 1e308,
                    "purchase_price": 1e308,
                    "lifetime_hours": 1e-300,
                    "amortization_rate": 100.0,
                },
                filaments=[{"filament_name": "X", "weight_g": 1e308, "purge_waste_g": 1e308, "price_per_kg": 1e308}],
            )
        )
        self.assert_graceful(cp, "devasa büyüklükler")
        if cp.returncode == 0:
            assert_all_finite(self, json.loads(cp.stdout))

    def test_negative_values(self):
        cp = self.calc(
            valid_calc_input(
                duration_hours=-5.0,
                filaments=[{"filament_name": "X", "weight_g": -100.0, "purge_waste_g": -5.0, "price_per_kg": -400.0}],
            )
        )
        self.assert_graceful(cp, "negatif değerler")
        if cp.returncode == 0:
            assert_all_finite(self, json.loads(cp.stdout))

    def test_zero_everything(self):
        cp = self.calc(
            valid_calc_input(
                duration_hours=0.0,
                electricity_price=0.0,
                waste_rate=0.0,
                profit_rate=0.0,
                printer={"name": "Sıfır", "power_watts": 0.0, "purchase_price": 0.0, "lifetime_hours": 1.0, "amortization_rate": 0.0},
                filaments=[{"filament_name": "X", "weight_g": 0.0, "purge_waste_g": 0.0, "price_per_kg": 0.0}],
            )
        )
        self.assert_graceful(cp, "sıfırlar")
        if cp.returncode == 0:
            assert_all_finite(self, json.loads(cp.stdout))

    def test_boundary_rates_accepted(self):
        cp = self.calc(valid_calc_input(waste_rate=0.0, profit_rate=100.0))
        self.assert_ok(cp, "%0 ve %100")
        assert_all_finite(self, json.loads(cp.stdout))

    # ---- seeded random fuzz ----------------------------------------------
    def test_random_fuzz(self):
        rnd = random.Random(20261211)
        magnitudes = [0.0, 1e-300, 1e-8, 1.0, 42.0, 1e6, 1e17, 1e300]
        for i in range(60):
            with self.subTest(iteration=i):
                payload = valid_calc_input(
                    duration_hours=rnd.choice(magnitudes) * rnd.choice([-1, 1]),
                    electricity_price=rnd.choice(magnitudes),
                    waste_rate=rnd.choice([0.0, 5.0, 50.0, 99.99, 100.0]),
                    profit_rate=rnd.choice([0.0, 30.0, 100.0]),
                    printer={
                        "name": f"P{i}",
                        "power_watts": rnd.choice(magnitudes),
                        "purchase_price": rnd.choice(magnitudes),
                        "lifetime_hours": rnd.choice([1.0, 8000.0, 1e300]),
                        "amortization_rate": rnd.choice([0.0, 50.0, 100.0]),
                    },
                    filaments=[
                        {
                            "filament_name": f"F{j}",
                            "weight_g": rnd.choice(magnitudes),
                            "purge_waste_g": rnd.choice(magnitudes),
                            "price_per_kg": rnd.choice(magnitudes),
                        }
                        for j in range(rnd.randint(1, 4))
                    ],
                )
                cp = self.calc(payload, timeout=30)
                self.assert_graceful(cp, f"fuzz #{i}")
                if cp.returncode == 0:
                    assert_all_finite(self, json.loads(cp.stdout))

    # ---- hostile formula sets through --calc ------------------------------
    def test_formula_with_zero_divisor(self):
        f = self.tmp / "sifir.toml"
        f.write_text('[formulas]\ntotal_cost = "filament_cost / 0"\n', encoding="utf-8")
        cp = self.calc(valid_calc_input(), formulas=str(f))
        self.assert_graceful(cp, "sıfıra bölme")
        self.assertIn(cp.returncode, (1, 2), cp.stderr)

    def test_formula_cycle_through_calc(self):
        f = self.tmp / "dongu.toml"
        f.write_text(
            '[formulas]\ntotal_cost = "selling_price + 1"\nselling_price = "total_cost * 2"\n',
            encoding="utf-8",
        )
        cp = self.calc(valid_calc_input(), formulas=str(f))
        self.assert_graceful(cp, "döngü via --calc")
        self.assertIn(cp.returncode, (1, 2), cp.stderr)

    def test_formula_file_is_directory(self):
        d = self.tmp / "klosor.toml"
        d.mkdir()
        cp = self.calc(valid_calc_input(), formulas=str(d))
        self.assert_graceful(cp, "dizin olarak formül")

    def test_overflowing_formula(self):
        f = self.tmp / "tasma.toml"
        f.write_text('[formulas]\ntotal_cost = "1e308 * 1e308"\n', encoding="utf-8")
        cp = self.calc(valid_calc_input(), formulas=str(f))
        self.assert_graceful(cp, "taşma")
        if cp.returncode == 0:
            assert_all_finite(self, json.loads(cp.stdout))


if __name__ == "__main__":
    unittest.main()
