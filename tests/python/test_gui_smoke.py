#!/usr/bin/env python3
"""GUI smoke test: the application must start without panicking.

The binary is a GApplication: if another instance is already running
(the developer testing manually), the new process activates it and exits
cleanly. Both outcomes are acceptable — a panic is not.

Skipped when no display server is available.
"""

from __future__ import annotations

import os
import signal
import subprocess
import time
import unittest

from helpers import BINARY, ensure_binary, sandbox_env


@unittest.skipUnless(
    os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY"),
    "ekran yok — GUI testi atlanıyor",
)
class GuiSmoke(unittest.TestCase):
    def setUp(self):
        ensure_binary()
        import pathlib
        import shutil
        import tempfile

        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="ll-gui-"))
        self.env = sandbox_env(self.tmp)

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_gui_starts_without_panic(self):
        proc = subprocess.Popen(
            [str(BINARY)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=self.env,
            cwd=self.tmp,
        )
        try:
            # Give it a moment: either it is still alive (primary instance)
            # or it already exited (activating an existing instance).
            time.sleep(3)
            rc = proc.poll()
            if rc is None:
                # Still running → good; shut it down.
                proc.send_signal(signal.SIGTERM)
                try:
                    out, err = proc.communicate(timeout=10)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    out, err = proc.communicate()
                combined = (out or b"") + (err or b"")
            else:
                out, err = proc.communicate(timeout=5)
                combined = (out or b"") + (err or b"")
                self.assertIn(rc, (0, -signal.SIGTERM, -signal.SIGKILL), f"exit={rc}: {err!r}")
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()

        text = combined.decode("utf-8", "replace")
        self.assertNotIn("panicked", text, f"GUI panik yaptı:\n{text}")


if __name__ == "__main__":
    unittest.main()
