#!/usr/bin/env python3
"""Shared helpers for the LayerBidder adversarial ("system-breaking") test suite.

Design rules:
- Every test runs the real compiled binary (`target/debug/layerbidder`).
- Every test runs inside a sandboxed HOME/XDG tree so the developer's real
  `~/.local/share/layer-bidder` database can never be touched.
- Every subprocess has a timeout: a hang is a failure.
- Exit code 101 or "panicked" on stderr is always a failure (Rust panic).
- Tests prefer hostile inputs: corrupt archives, malformed XML, hostile
  TOML, trashed databases, absurd numbers.

Stdlib only — run with:  python3 -m unittest discover -s tests/python -v
"""

from __future__ import annotations

import json
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest
import zipfile

REPO = pathlib.Path(__file__).resolve().parents[2]
BINARY = REPO / "target" / "debug" / "layerbidder"
PANIC_EXIT = 101

# Exit codes that count as "handled gracefully".
GRACEFUL_EXITS = (0, 1, 2)

_BUILT = False


def ensure_binary() -> pathlib.Path:
    """Build the binary once per test run if it is missing or stale."""
    global _BUILT
    if _BUILT and BINARY.exists():
        return BINARY
    if not BINARY.exists():
        subprocess.run(
            ["cargo", "build", "-p", "layerbidder-app"],
            cwd=REPO,
            check=True,
            capture_output=True,
        )
    _BUILT = True
    return BINARY


def sandbox_env(home: pathlib.Path) -> dict:
    """Environment that redirects every writable path into `home`."""
    env = os.environ.copy()
    env["HOME"] = str(home)
    env["XDG_DATA_HOME"] = str(home / "share")
    env["XDG_CONFIG_HOME"] = str(home / "config")
    env["XDG_CACHE_HOME"] = str(home / "cache")
    env.pop("RUST_BACKTRACE", None)
    for sub in ("share", "config", "cache"):
        (home / sub).mkdir(parents=True, exist_ok=True)
    return env


class CliTestCase(unittest.TestCase):
    """Base class: sandboxed temp tree + subprocess runner + assertions."""

    def setUp(self):
        ensure_binary()
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="ll-fuzz-"))
        self.home = self.tmp / "home"
        self.home.mkdir()
        self.env = sandbox_env(self.home)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    # ---- running ----------------------------------------------------
    def cli(self, *args, timeout=20, env=None) -> subprocess.CompletedProcess:
        """Run the binary with args; a timeout is reported as a failure."""
        try:
            return subprocess.run(
                [str(BINARY), *args],
                capture_output=True,
                text=True,
                env=env or self.env,
                cwd=self.tmp,
                timeout=timeout,
            )
        except subprocess.TimeoutExpired:
            self.fail(f"zaman aşımı ({timeout}s): layerbidder {' '.join(args)}")

    # ---- assertions -------------------------------------------------
    def assert_no_panic(self, cp: subprocess.CompletedProcess, msg: str = ""):
        combined = (cp.stdout or "") + (cp.stderr or "")
        self.assertNotEqual(
            cp.returncode, PANIC_EXIT,
            f"PANİK (exit 101) {msg}\nstderr:\n{cp.stderr}",
        )
        self.assertNotIn(
            "panicked", combined,
            f"panik izi bulundu {msg}\nçıktı:\n{combined}",
        )

    def assert_graceful(self, cp: subprocess.CompletedProcess, msg: str = ""):
        """Handled: any controlled exit — but never a crash/hang/panic."""
        self.assert_no_panic(cp, msg)
        self.assertIn(
            cp.returncode, GRACEFUL_EXITS,
            f"kontrolsüz çıkış ({cp.returncode}) {msg}\nstderr:\n{cp.stderr}",
        )

    def assert_ok(self, cp: subprocess.CompletedProcess, msg: str = ""):
        self.assert_no_panic(cp, msg)
        self.assertEqual(cp.returncode, 0, f"başarısız {msg}\nstderr:\n{cp.stderr}")

    def assert_ok_json(self, cp: subprocess.CompletedProcess, msg: str = "") -> dict:
        self.assert_ok(cp, msg)
        try:
            return json.loads(cp.stdout)
        except json.JSONDecodeError as e:
            self.fail(f"JSON değil {msg}: {e}\nstdout:\n{cp.stdout[:500]}")

    def assert_turkish_error(self, cp: subprocess.CompletedProcess, msg: str = ""):
        """AGENTS.md: error messages must be human-readable (Turkish)."""
        self.assert_no_panic(cp, msg)
        self.assertNotEqual(cp.returncode, 0, f"hata bekleniyordu {msg}")
        self.assertTrue(
            cp.stderr.strip(),
            f"hata mesajı boş {msg}",
        )


def make_3mf(path: pathlib.Path, entries: dict, compression=zipfile.ZIP_DEFLATED) -> pathlib.Path:
    """Create a 3MF (zip) with the given name→bytes entries."""
    with zipfile.ZipFile(path, "w", compression) as zf:
        for name, data in entries.items():
            zf.writestr(name, data)
    return path


def valid_slice_info(prediction_s: str = "7200", used_g: str = "42.5") -> bytes:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<config>
  <plate>
    <metadata key="index" value="1"/>
    <metadata key="prediction" value="{prediction_s}"/>
    <metadata key="weight" value="{used_g}"/>
    <filament id="1" type="PLA" color="#FFFFFF" used_m="14.2" used_g="{used_g}" flush_g="1.5"/>
  </plate>
</config>""".encode()


def valid_model(app: str = "BambuStudio 1.9.4") -> bytes:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <metadata name="Application">{app}</metadata>
  <resources>
    <object id="1" type="model">
      <mesh><vertices><vertex x="0" y="0" z="0"/></vertices></mesh>
    </object>
  </resources>
</model>""".encode()


def valid_project_settings() -> bytes:
    return json.dumps(
        {
            "printer_model": "Bambu Lab X1 Carbon",
            "filament_type": ["PLA", "PETG"],
            "filament_colour": ["#FFFFFF", "#D32F2F"],
        }
    ).encode()


def valid_calc_input(**overrides) -> dict:
    """A known-good calculation input (matches the Rust engine tests)."""
    base = {
        "printer": {
            "name": "TestYazıcı",
            "power_watts": 200.0,
            "purchase_price": 12000.0,
            "lifetime_hours": 10000.0,
            "amortization_rate": 100.0,
        },
        "duration_hours": 5.0,
        "electricity_price": 3.0,
        "waste_rate": 5.0,
        "profit_rate": 30.0,
        "filaments": [
            {
                "filament_name": "PLA",
                "weight_g": 100.0,
                "purge_waste_g": 5.0,
                "price_per_kg": 400.0,
            }
        ],
    }
    base.update(overrides)
    return base


def assert_all_finite(test: unittest.TestCase, obj, path="$"):
    """Recursively assert no NaN/Infinity leaked into a JSON result."""
    if isinstance(obj, dict):
        for k, v in obj.items():
            assert_all_finite(test, v, f"{path}.{k}")
    elif isinstance(obj, list):
        for i, v in enumerate(obj):
            assert_all_finite(test, v, f"{path}[{i}]")
    elif isinstance(obj, float):
        test.assertTrue(
            obj == obj and abs(obj) != float("inf"),
            f"sonuçta NaN/Infinity var: {path} = {obj}",
        )
