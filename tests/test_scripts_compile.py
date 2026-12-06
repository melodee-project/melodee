#!/usr/bin/env python3
"""Every repository script must parse, and every Python module must import.

This sweep is deliberately broad: a syntax error or broken import in any
helper under scripts/ is a distribution defect even when no other test
touches that file. The dev launcher pair (dev.py, dev_verify.py) is also
imported explicitly because dev_verify imports dev by module name, which
only works when scripts/ is on sys.path.
"""

from __future__ import annotations

import importlib.util
import subprocess
import sys
import unittest
import unittest.mock as mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"


def _import_module(path: Path) -> None:
    name = f"melodee_scripts_{path.stem}"
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise AssertionError(f"no import spec for {path}")
    module = importlib.util.module_from_spec(spec)
    # Register before executing: dataclasses resolves a string annotation
    # (`from __future__ import annotations`) through sys.modules[cls.__module__],
    # so an unregistered module makes `@dataclass` raise AttributeError on
    # CPython 3.11/3.13 instead of failing for a real reason.
    sys.modules[name] = module
    try:
        # CLI entry points must not execute on import; guard argv anyway.
        with mock.patch.object(sys, "argv", [str(path)]):
            spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)


class ScriptCompileSweep(unittest.TestCase):
    def test_every_python_script_compiles(self) -> None:
        scripts = sorted(SCRIPTS.glob("*.py"))
        self.assertGreater(len(scripts), 10, "the sweep found no scripts; the path is wrong")
        for path in scripts:
            with self.subTest(script=path.name):
                compile(path.read_text(encoding="utf-8"), str(path), "exec")

    def test_every_python_script_imports(self) -> None:
        for path in sorted(SCRIPTS.glob("*.py")):
            with self.subTest(script=path.name):
                _import_module(path)

    def test_dev_launcher_pair_imports(self) -> None:
        # dev_verify.py does `import dev`; the scripts directory must be importable.
        sys.path.insert(0, str(SCRIPTS))
        try:
            for name in ('dev', 'dev_verify'):
                with mock.patch.object(sys, 'argv', [name]):
                    importlib.import_module(name)
        finally:
            sys.path.remove(str(SCRIPTS))

    @unittest.skipIf(subprocess.run(["which", "node"], capture_output=True).returncode != 0,
                     "node is not installed")
    def test_every_node_script_parses(self) -> None:
        for path in sorted(SCRIPTS.glob("*.mjs")):
            with self.subTest(script=path.name):
                result = subprocess.run(
                    ["node", "--check", str(path)], capture_output=True, text=True,
                )
                self.assertEqual(result.returncode, 0, f"{path.name}: {result.stderr}")


if __name__ == "__main__":
    unittest.main()
