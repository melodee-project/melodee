# Third-party notices

The Melodee documentation website is built with third-party open-source
packages. Full license texts are shipped in each package under `node_modules/`
and are not modified by this repository.

## Attribution and data

- **caniuse-lite** — CC-BY-4.0. Browser compatibility data used by Browserslist;
  not modified. Source: <https://github.com/browserslist/caniuse-lite>.
- **argparse** — Python-2.0. Source: <https://github.com/nodeca/argparse>.

## Weak-copyleft dependencies

- **elkjs** — EPL-2.0 (selected from `EPL-2.0 OR GPL-3.0-or-later`). Used by
  Mermaid for graph layout; unmodified. Source: <https://github.com/kieler/elkjs>.
- **lunr-languages** — MPL-1.1. Language support for local search; unmodified.
  Source: <https://github.com/MihaiValentin/lunr-languages>.
- **dompurify** — Apache-2.0 (selected from `MPL-2.0 OR Apache-2.0`). HTML
  sanitization used by Mermaid; unmodified. Source: <https://github.com/cure53/DOMPurify>.

## Per-package license metadata corrections

These packages omit an SPDX `license` field in `package.json`; the reviewed
license text is shipped in the package:

- **eval** — MIT (`node_modules/eval/LICENSE`).
- **format** — MIT (`node_modules/format/Readme.md`).
- **khroma** — MIT (`node_modules/khroma/license`).
- **require-like** — MIT (`node_modules/require-like/License`).

The machine-readable policy and exceptions are in [`licensing.json`](licensing.json).
Dependency changes are reviewed by `npm run prechecks`; generated bundles keep
these notices available from the repository.
