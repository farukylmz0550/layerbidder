#!/usr/bin/env python3
"""Adversarial 3MF import tests — every way a file can misbehave.

The parser must never panic, never hang and never write outside its
sandbox; bad files either fail with a Turkish error (exit 1) or degrade
gracefully to an empty/partial extraction (exit 0).
"""

from __future__ import annotations

import json
import os
import pathlib
import random
import struct
import unittest
import zipfile

from helpers import (
    CliTestCase,
    make_3mf,
    valid_model,
    valid_project_settings,
    valid_slice_info,
)


class ImportAdversarial(CliTestCase):
    # ---- completely broken containers --------------------------------
    def test_random_bytes(self):
        rnd = random.Random(0xBADF00D)
        blob = bytes(rnd.randrange(256) for _ in range(4096))
        f = self.tmp / "garbage.3mf"
        f.write_bytes(blob)
        self.assert_graceful(self.cli("--import", str(f)), "rastgele baytlar")

    def test_empty_file(self):
        f = self.tmp / "empty.3mf"
        f.write_bytes(b"")
        self.assert_graceful(self.cli("--import", str(f)), "boş dosya")

    def test_truncated_zip(self):
        f = make_3mf(
            self.tmp / "trunc.3mf",
            {"Metadata/slice_info.config": valid_slice_info(), "3D/3dmodel.model": valid_model()},
        )
        data = f.read_bytes()
        f.write_bytes(data[: len(data) // 2])
        self.assert_graceful(self.cli("--import", str(f)), "yarısı kesilmiş zip")

    def test_text_file_with_3mf_extension(self):
        f = self.tmp / "fake.3mf"
        f.write_text("bu bir zip değil, sadece metin\n" * 100, encoding="utf-8")
        self.assert_graceful(self.cli("--import", str(f)), "düz metin")

    def test_empty_zip(self):
        f = self.tmp / "empty.zip.3mf"
        with zipfile.ZipFile(f, "w"):
            pass
        self.assert_graceful(self.cli("--import", str(f)), "içi boş zip")

    def test_missing_file(self):
        self.assert_graceful(self.cli("--import", str(self.tmp / "yok.3mf")), "eksik dosya")

    def test_directory_as_file(self):
        d = self.tmp / "klasor.3mf"
        d.mkdir()
        self.assert_graceful(self.cli("--import", str(d)), "dizin")

    # ---- hostile zip content -----------------------------------------
    def test_path_traversal_entries(self):
        # Archive claims to write outside; the parser must only read.
        f = make_3mf(
            self.tmp / "evil.3mf",
            {
                "../../pwned.txt": b"hack",
                "/etc/pwned.txt": b"hack",
                "..\\..\\win.txt": b"hack",
                "3D/3dmodel.model": valid_model(),
            },
        )
        self.assert_graceful(self.cli("--import", str(f)), "path traversal")
        self.assertFalse(
            (self.tmp.parent / "pwned.txt").exists(),
            "zip yolu sandbox dışına yazıldı!",
        )

    def test_zip_bomb_small_budget(self):
        # 16 MB of zeros compresses to a few KB; parser must survive.
        f = self.tmp / "bomb.3mf"
        with zipfile.ZipFile(f, "w", zipfile.ZIP_DEFLATED) as zf:
            zf.writestr("Metadata/slice_info.config", b"\x00" * (16 * 1024 * 1024))
        self.assert_graceful(self.cli("--import", str(f), timeout=30), "zip bomb")

    def test_many_entries(self):
        entries = {f"dir{i}/file.txt": b"x" * 64 for i in range(3000)}
        entries["3D/3dmodel.model"] = valid_model()
        f = make_3mf(self.tmp / "many.3mf", entries)
        self.assert_graceful(self.cli("--import", str(f), timeout=30), "3000 girdi")

    def test_duplicate_entries(self):
        f = self.tmp / "dup.3mf"
        with zipfile.ZipFile(f, "w") as zf:
            zf.writestr("3D/3dmodel.model", valid_model(app="A"))
            zf.writestr("3D/3dmodel.model", valid_model(app="B"))
        self.assert_graceful(self.cli("--import", str(f)), "yinelenen girdi")

    def test_symlink_entry(self):
        f = self.tmp / "link.3mf"
        with zipfile.ZipFile(f, "w") as zf:
            info = zipfile.ZipInfo("3D/3dmodel.model")
            info.external_attr = 0o120777 << 16  # symlink
            zf.writestr(info, "../../etc/passwd")
        self.assert_graceful(self.cli("--import", str(f)), "sembolik link girdisi")

    def test_windows_path_separator(self):
        # Some slicers on Windows emit backslash paths.
        f = make_3mf(
            self.tmp / "win.3mf",
            {"Metadata\\slice_info.config": valid_slice_info(), "3D\\3dmodel.model": valid_model()},
        )
        self.assert_graceful(self.cli("--import", str(f)), "ters eğik çizgi yol")

    # ---- hostile XML inside -------------------------------------------
    def test_malformed_xml(self):
        f = make_3mf(
            self.tmp / "badxml.3mf",
            {"Metadata/slice_info.config": b"<config><plate><metadata", "3D/3dmodel.model": valid_model()},
        )
        self.assert_graceful(self.cli("--import", str(f)), "kesik XML")

    def test_unclosed_tag_soup(self):
        soup = ("<plate>" * 5000).encode() + ("<metadata key='x'/>" * 5000).encode()
        f = make_3mf(self.tmp / "soup.3mf", {"Metadata/slice_info.config": soup})
        self.assert_graceful(self.cli("--import", str(f), timeout=30), "içe kapanmayan etiket çorbası")

    def test_xml_entity_expansion_bomb(self):
        # Billion-laughs style; quick-xml must not expand entities.
        bomb = (
            b'<?xml version="1.0"?>'
            b'<!DOCTYPE lolz ['
            b'<!ENTITY lol "lol">'
            + b"".join(
                f'<!ENTITY lol{i} "{"".join(f"&lol{j};" for j in range(i))}">'.encode()
                for i in range(1, 15)
            )
            + b']><config><plate><metadata key="prediction" value="&lol14;"/></plate></config>'
        )
        f = make_3mf(self.tmp / "entity.3mf", {"Metadata/slice_info.config": bomb})
        self.assert_graceful(self.cli("--import", str(f), timeout=30), "XML entity bombası")

    def test_deeply_nested_xml(self):
        depth = 20000
        xml = ("<a>" * depth) + "</a>" * depth
        f = make_3mf(self.tmp / "deep.3mf", {"Metadata/slice_info.config": xml.encode()})
        self.assert_graceful(self.cli("--import", str(f), timeout=30), "20 bin iç içe etiket")

    def test_non_utf8_config(self):
        f = make_3mf(
            self.tmp / "latin1.3mf",
            {
                "Metadata/slice_info.config": b"<config>\xff\xfe\xfa\xc4\xd6\xdc</config>",
                "3D/3dmodel.model": valid_model(),
            },
        )
        self.assert_graceful(self.cli("--import", str(f)), "geçersiz UTF-8")

    def test_numeric_garbage_in_fields(self):
        xml = (
            b'<config><plate><metadata key="prediction" value="NaN"/>'
            b'<metadata key="weight" value="1e999"/>'
            b'<filament id="1" used_g="-inf" flush_g="abc"/></plate></config>'
        )
        f = make_3mf(self.tmp / "num.3mf", {"Metadata/slice_info.config": xml})
        self.assert_graceful(self.cli("--import", str(f)), "sayısal çöp alanlar")

    def test_huge_attribute(self):
        xml = b'<config><plate><metadata key="prediction" value="' + b"9" * 100_000 + b'"/></plate></config>'
        f = make_3mf(self.tmp / "attr.3mf", {"Metadata/slice_info.config": xml})
        self.assert_graceful(self.cli("--import", str(f), timeout=30), "dev attribute")

    def test_project_settings_hostile_json(self):
        cases = [
            b'{"printer_model": ' * 500,               # broken nesting
            b'{"filament_type": ["' + b"A" * 100_000,  # truncated huge string
            b"\x00\x01\x02binary",                     # binary
            b'{"printer_model": {"nested": true}}',     # wrong type
        ]
        for i, payload in enumerate(cases):
            with self.subTest(case=i):
                f = make_3mf(
                    self.tmp / f"ps{i}.3mf",
                    {"Metadata/project_settings.config": payload, "3D/3dmodel.model": valid_model()},
                )
                self.assert_graceful(self.cli("--import", str(f)), f"hostile JSON #{i}")

    # ---- sane input must still work ------------------------------------
    def test_valid_file_extracts_metadata(self):
        f = make_3mf(
            self.tmp / "iyi.3mf",
            {
                "Metadata/slice_info.config": valid_slice_info(),
                "Metadata/project_settings.config": valid_project_settings(),
                "3D/3dmodel.model": valid_model(),
            },
        )
        out = self.assert_ok_json(self.cli("--import", str(f)), "geçerli dosya")
        self.assertEqual(out["slicer"], "BambuStudio 1.9.4")
        self.assertAlmostEqual(out["duration_hours"], 2.0, places=5)
        self.assertEqual(len(out["filaments"]), 1)
        self.assertAlmostEqual(out["filaments"][0]["weight_g"], 42.5, places=5)
        self.assertAlmostEqual(out["filaments"][0]["purge_waste_g"], 1.5, places=5)

    def test_unsliced_project_is_graceful(self):
        # Valid zip, but nothing sliced yet → exit 0 with empty/partial data.
        f = make_3mf(
            self.tmp / "kesilmemis.3mf",
            {"3D/3dmodel.model": valid_model(app="Cura 5.6.0")},
        )
        out = self.assert_ok_json(self.cli("--import", str(f)), "kesilmemiş proje")
        self.assertEqual(out["slicer"], "Cura 5.6.0")


if __name__ == "__main__":
    unittest.main()
