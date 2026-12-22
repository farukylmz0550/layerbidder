#!/usr/bin/env python3
"""Database destruction tests.

Corrupt, lock, replace and mangle the SQLite file in every way we can
think of. The app must degrade with a Turkish error (exit 1), never a
panic, and must never touch anything outside its sandboxed XDG dirs.
"""

from __future__ import annotations

import os
import pathlib
import random
import sqlite3
import stat
import unittest

from helpers import CliTestCase


class DbCorruption(CliTestCase):
    def db_path(self) -> pathlib.Path:
        return self.tmp / "test.db"

    # ---- hostile file contents -----------------------------------------
    def test_random_bytes_as_db(self):
        db = self.db_path()
        rnd = random.Random(42)
        db.write_bytes(bytes(rnd.randrange(256) for _ in range(8192)))
        self.assert_graceful(self.cli("--db-check", "--db", str(db)), "rastgele bayt DB")

    def test_empty_file_is_fresh_db(self):
        db = self.db_path()
        db.write_bytes(b"")
        self.assert_ok(self.cli("--db-check", "--db", str(db)), "0 baytlık dosya")

    def test_text_file_as_db(self):
        db = self.db_path()
        db.write_text("bu bir veritabanı değil\n" * 100, encoding="utf-8")
        self.assert_graceful(self.cli("--db-check", "--db", str(db)), "metin dosyası")

    def test_truncated_valid_db(self):
        # Create a real DB, then cut it in half.
        db = self.db_path()
        self.assert_ok(self.cli("--db-check", "--db", str(db)), "ilk açılış")
        data = db.read_bytes()
        db.write_bytes(data[: len(data) // 2])
        self.assert_graceful(self.cli("--db-check", "--db", str(db)), "yarısı kesilmiş DB")

    def test_flipped_bytes_in_valid_db(self):
        db = self.db_path()
        self.assert_ok(self.cli("--db-check", "--db", str(db)), "ilk açılış")
        data = bytearray(db.read_bytes())
        rnd = random.Random(7)
        for _ in range(min(200, len(data) // 4)):
            data[rnd.randrange(len(data))] ^= 0xFF
        db.write_bytes(bytes(data))
        self.assert_graceful(self.cli("--db-check", "--db", str(db)), "baytları döndürülmüş DB")

    def test_foreign_schema_db(self):
        # A perfectly valid SQLite DB that is NOT ours.
        db = self.db_path()
        con = sqlite3.connect(db)
        con.execute("CREATE TABLE obec (id INTEGER PRIMARY KEY, ad TEXT)")
        con.execute("INSERT INTO obec (ad) VALUES ('başka uygulama')")
        con.commit()
        con.close()
        # Must either migrate it in place or refuse — but gracefully.
        self.assert_graceful(self.cli("--db-check", "--db", str(db)), "yabancı şema")

    def test_db_path_is_directory(self):
        d = self.tmp / "klosor.db"
        d.mkdir()
        self.assert_graceful(self.cli("--db-check", "--db", str(d)), "dizin olarak DB")

    def test_db_path_is_symlink_loop(self):
        link = self.tmp / "loop.db"
        link.symlink_to(link)
        self.assert_graceful(self.cli("--db-check", "--db", str(link)), "sözlüksel döngü")

    def test_readonly_parent_directory(self):
        if os.geteuid() == 0:
            self.skipTest("kök kullanıcısı chmod kısıtlamıyor")
        ro = self.tmp / "salt-okunur"
        ro.mkdir()
        os.chmod(ro, 0o555)
        try:
            cp = self.cli("--db-check", "--db", str(ro / "db.sqlite"))
            self.assert_graceful(cp, "salt-okunur dizin")
        finally:
            os.chmod(ro, 0o755)

    def test_wildly_long_path(self):
        deep = self.tmp
        for _ in range(30):
            deep = deep / ("c" * 100)
        self.assert_graceful(
            self.cli("--db-check", "--db", str(deep / "db.sqlite"), timeout=30),
            "aşırı uzun yol",
        )

    # ---- isolation: never touch the real system -------------------------
    def test_default_path_stays_in_sandbox(self):
        # No --db → must use XDG_DATA_HOME from the sandbox env.
        self.assert_ok(self.cli("--db-check"), "varsayılan yol")
        expected = self.home / "share" / "layer-bidder" / "layerbidder.db"
        self.assertTrue(expected.exists(), f"DB sandbox dışında: {expected}")

    def test_open_is_idempotent(self):
        db = self.db_path()
        self.assert_ok(self.cli("--db-check", "--db", str(db)), "1. açılış")
        self.assert_ok(self.cli("--db-check", "--db", str(db)), "2. açılış")
        self.assert_ok(self.cli("--db-check", "--db", str(db)), "3. açılış")

    def test_two_writers_do_not_panic(self):
        # Concurrent opens: WAL + busy_timeout must prevent a panic.
        db = self.db_path()
        import subprocess

        from helpers import BINARY, sandbox_env

        procs = [
            subprocess.Popen(
                [str(BINARY), "--db-check", "--db", str(db)],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                env=sandbox_env(self.home),
                cwd=self.tmp,
            )
            for _ in range(4)
        ]
        for p in procs:
            out, err = p.communicate(timeout=30)
            combined = (out + err).decode("utf-8", "replace")
            self.assertNotEqual(p.returncode, 101, f"eşzamanlı açılışta panik:\n{combined}")
            self.assertNotIn("panicked", combined)


if __name__ == "__main__":
    unittest.main()
