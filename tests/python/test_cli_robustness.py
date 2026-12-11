#!/usr/bin/env python3
"""CLI argument abuse: missing operands, unknown flags, random flag soup.

A positional argument (not starting with `-`) intentionally starts the
GUI, so these tests only ever pass flag-like arguments — and they run
without DISPLAY so a mistaken GUI start cannot open a window.
"""

from __future__ import annotations

import os
import random
import unittest

from helpers import CliTestCase


def no_display_env(env: dict) -> dict:
    env = dict(env)
    env.pop("DISPLAY", None)
    env.pop("WAYLAND_DISPLAY", None)
    return env


class CliRobustness(CliTestCase):
    def test_help(self):
        cp = self.cli("--help")
        self.assert_ok(cp, "--help")
        self.assertIn("Kullanım", cp.stdout)

    def test_version(self):
        cp = self.cli("--version")
        self.assert_ok(cp, "--version")
        self.assertIn("layerledger", cp.stdout)

    def test_unknown_flag(self):
        cp = self.cli("--kimsenin-hatasi")
        self.assert_graceful(cp, "bilinmeyen bayrak")
        self.assertEqual(cp.returncode, 1)

    def test_import_missing_operand(self):
        self.assert_graceful(self.cli("--import"), "argümansız --import")

    def test_validate_missing_operand(self):
        self.assert_graceful(self.cli("--validate-formulas"), "argümansız --validate")

    def test_calc_missing_operand(self):
        self.assert_graceful(self.cli("--calc"), "argümansız --calc")

    def test_db_check_dangling_db_flag(self):
        self.assert_graceful(self.cli("--db-check", "--db"), "yarım --db")

    def test_calc_dangling_formulas_flag(self):
        self.assert_graceful(self.cli("--calc", "x.json", "--formulas"), "yarım --formulas")

    def test_calc_extra_positional(self):
        a = self.tmp / "a.json"
        a.write_text("{}", encoding="utf-8")
        self.assert_graceful(self.cli("--calc", str(a), str(a)), "fazladan konumsal")

    def test_import_flag_as_path(self):
        self.assert_graceful(self.cli("--import", "--help"), "bayrak olarak yol")

    def test_no_display_gui_launch_does_not_panic(self):
        # No args + no display: GTK must fail cleanly, not panic.
        cp = self.cli(timeout=20, env=no_display_env(self.env))
        self.assertNotEqual(cp.returncode, 101, cp.stderr)
        self.assertNotIn("panicked", (cp.stdout or "") + (cp.stderr or ""))

    def test_random_flag_fuzz(self):
        rnd = random.Random(31337)
        tokens = [
            "--import", "--calc", "--db-check", "--validate-formulas",
            "--db", "--formulas", "--help", "--version", "-h", "-V",
            "''", "0", "--", "---", "''", "%s%s", "--=--",
        ]
        for i in range(40):
            args = [rnd.choice(tokens) for _ in range(rnd.randint(1, 5))]
            with self.subTest(args=args):
                cp = self.cli(*args, timeout=15, env=no_display_env(self.env))
                self.assertNotEqual(cp.returncode, 101, f"panik: {args}\n{cp.stderr}")
                self.assertNotIn("panicked", (cp.stdout or "") + (cp.stderr or ""))
                # Controlled exits only (0/1/2); GUI-start path exits too when
                # GTK aborts without display — anything but a panic is fine.
                self.assertIsInstance(cp.returncode, int)


if __name__ == "__main__":
    unittest.main()
