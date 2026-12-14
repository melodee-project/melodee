"""Repository-layout invariants that the root gate does not otherwise assert.

The first case exists because a consolidation-era commit once wrote a second,
complete copy of the Admin UI design kit at the repository root. It was never
referenced, drifted from the maintained component copy and still pointed at the
defunct pre-consolidation repository. Component design lives inside the
component (root ``AGENTS.md``, ``design/README.md``); a second copy is a defect.
"""

import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def tracked_files() -> list[str]:
    completed = subprocess.run(["git", "ls-files"], cwd=ROOT, check=True,
                               capture_output=True, text=True)
    return sorted(completed.stdout.splitlines())


class ComponentDesignLayoutTests(unittest.TestCase):
    def test_the_design_kit_has_exactly_one_copy_inside_the_admin_ui(self):
        copies = [path for path in tracked_files() if path.endswith("design-kit/README.md")]
        self.assertEqual(copies, ["admin-ui/design/design-kit/README.md"])

    def test_no_component_design_tree_is_duplicated_at_the_repository_root(self):
        # Every component `design/` directory is owned by that component; the
        # root `design/` holds distribution engineering only.
        root_design = ROOT / "design"
        self.assertFalse((root_design / "design-kit").exists())
        self.assertFalse((root_design / "adr").exists())


if __name__ == "__main__":
    unittest.main()
