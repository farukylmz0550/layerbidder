#!/usr/bin/env python3
"""Hostile formula-TOML tests.

The formula engine is the most dangerous surface: it evaluates
user-supplied expressions. These tests try to break it with cycles,
giant expressions, garbage encodings and absurd numbers — it must always
answer with a readable Turkish error (exit 2), never panic (101) and
never hang.
"""

from __future__ import annotations

from helpers import CliTestCase


def write(path, text: str | bytes) -> str:
    if isinstance(text, str):
        path.write_text(text, encoding="utf-8")
    else:
        path.write_bytes(text)
    return str(path)


class FormulaAdversarial(CliTestCase):
    # ---- known-bad inputs: must be rejected (exit 2) -------------------
    def test_circular_dependency(self):
        p = write(
            self.tmp / "dongu.toml",
            '[formulas]\ntotal_cost = "filament_cost + 1"\n'
            'filament_cost = "total_cost * 2"\n',
        )
        cp = self.cli("--validate-formulas", p)
        self.assert_graceful(cp, "döngü")
        self.assertEqual(cp.returncode, 2, cp.stderr)
        self.assertIn("circular", (cp.stdout + cp.stderr).lower())

    def test_self_reference(self):
        p = write(self.tmp / "self.toml", '[formulas]\ntotal_cost = "total_cost + 1"\n')
        cp = self.cli("--validate-formulas", p)
        self.assert_graceful(cp, "öz atıf")
        self.assertEqual(cp.returncode, 2, cp.stderr)

    def test_unknown_variable(self):
        p = write(
            self.tmp / "yok.toml",
            '[formulas]\ntotal_cost = "filament_weight_g * olmayan_değişken"\n',
        )
        cp = self.cli("--validate-formulas", p)
        self.assert_graceful(cp, "bilinmeyen değişken")
        self.assertEqual(cp.returncode, 2, cp.stderr)

    def test_syntax_error(self):
        p = write(self.tmp / "sozdizimi.toml", '[formulas]\ntotal_cost = "1 + (2"\n')
        cp = self.cli("--validate-formulas", p)
        self.assert_graceful(cp, "sözdizimi")
        self.assertEqual(cp.returncode, 2, cp.stderr)

    def test_wrong_toml_type(self):
        p = write(self.tmp / "tip.toml", "[formulas]\ntotal_cost = 123\n")
        cp = self.cli("--validate-formulas", p)
        self.assert_graceful(cp, "yanlış tip")
        self.assertIn(cp.returncode, (1, 2), cp.stderr)

    def test_unknown_section(self):
        p = write(self.tmp / "bolum.toml", "[yanlis_bolum]\nx = 1\n")
        self.assert_graceful(self.cli("--validate-formulas", p), "bilinmeyen bölüm")

    def test_unicode_identifier(self):
        p = write(self.tmp / "uni.toml", '[formulas]\ntotal_cost = "fiyat × miktar"\n')
        cp = self.cli("--validate-formulas", p)
        self.assert_graceful(cp, "unicode tanımlayıcı")
        self.assertIn(cp.returncode, (0, 2), cp.stderr)

    # ---- encodings / garbage -------------------------------------------
    def test_empty_file(self):
        p = write(self.tmp / "bos.toml", "")
        self.assert_graceful(self.cli("--validate-formulas", p), "boş dosya")

    def test_binary_garbage(self):
        p = write(self.tmp / "cop.toml", bytes(range(256)) * 40)
        self.assert_graceful(self.cli("--validate-formulas", p), "ikili çöp")

    def test_non_utf8(self):
        p = write(self.tmp / "latin1.toml", b'[formulas]\ntotal_cost = "\xff\xfe"\n')
        self.assert_graceful(self.cli("--validate-formulas", p), "geçersiz UTF-8")

    def test_missing_file(self):
        self.assert_graceful(
            self.cli("--validate-formulas", str(self.tmp / "yok.toml")), "eksik dosya"
        )

    # ---- resource exhaustion -------------------------------------------
    def test_deeply_nested_parentheses(self):
        # 5000 levels of nesting → recursive parsers may blow the stack.
        depth = 5000
        expr = "(" * depth + "1" + ")" * depth
        p = write(self.tmp / "derin.toml", f'[formulas]\ntotal_cost = "{expr}"\n')
        cp = self.cli("--validate-formulas", p, timeout=30)
        # Either rejected cleanly or accepted — but no crash, no hang.
        self.assert_graceful(cp, "5000 iç içe parantez")
        self.assertIn(cp.returncode, (0, 2), cp.stderr)

    def test_giant_expression(self):
        expr = "+".join(["1"] * 50_000)  # ~100 KB expression
        p = write(self.tmp / "dev.toml", f'[formulas]\ntotal_cost = "{expr}"\n')
        cp = self.cli("--validate-formulas", p, timeout=30)
        self.assert_graceful(cp, "50 bin terimli ifade")
        self.assertIn(cp.returncode, (0, 2), cp.stderr)

    def test_huge_toml_number(self):
        p = write(self.tmp / "buyuk.toml", '[formulas]\ntotal_cost = "1e400 * 1e400"\n')
        self.assert_graceful(self.cli("--validate-formulas", p), "1e400")

    def test_deeply_nested_toml_tables(self):
        text = "".join(f'[a{i}.' for i in range(500)) + "x" + "]" * 500 + "\n"
        p = write(self.tmp / "tablo.toml", text)
        self.assert_graceful(self.cli("--validate-formulas", p, timeout=30), "500 iç içe TOML tablosu")

    def test_very_long_identifier(self):
        name = "a" * 100_000
        p = write(self.tmp / "uzun.toml", f'[formulas]\n{name} = "1"\n')
        self.assert_graceful(self.cli("--validate-formulas", p, timeout=30), "100 bin karakterlik ad")

    # ---- semantics that must be caught ----------------------------------
    def test_division_by_zero_detected_at_runtime(self):
        # Validation passes (syntax is fine); the calc run must fail cleanly.
        from helpers import valid_calc_input
        import json

        p = write(self.tmp / "bolum.toml", '[formulas]\ntotal_cost = "1 / 0"\n')
        self.assertEqual(self.cli("--validate-formulas", p).returncode, 0)

        inp = self.tmp / "girdi.json"
        inp.write_text(json.dumps(valid_calc_input()), encoding="utf-8")
        cp = self.cli("--calc", str(inp), "--formulas", p)
        self.assert_graceful(cp, "sıfıra bölme")
        self.assertIn(cp.returncode, (1, 2), cp.stderr)

    def test_default_formulas_valid(self):
        cp = self.cli("--validate-formulas", "default")
        self.assert_ok(cp, "gömülü varsayılanlar")
        self.assertIn("OK", cp.stdout)


if __name__ == "__main__":
    unittest.main()
