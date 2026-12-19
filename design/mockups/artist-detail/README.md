# Artist view layout proposal

A layout proposal for the canonical Artist Overview tab. Status: **implemented**.
The static mockup remains in [index.html](index.html); [desktop.png](desktop.png)
is the 1600 px proposal rendering, and [mobile.png](mobile.png) shows the narrow
layout.

## Proposed layout

- **Releases moves into the wide left column**, below Identity and where the
  Listener state panel is today. It is now the primary content, not a narrow
  inspector.
- Releases opens in a **square-thumbnail grid**. The existing table remains
  available through the `Grid` / `Table` switch.
- **Missing artwork is a first-class row state**, not something inferred from an
  image. The panel header reports `2 of 7 without artwork`, the filter isolates
  those Releases, and each missing Release uses an amber outline, a `Missing`
  badge and an explicit `No artwork` cover placeholder. Releases with artwork
  keep a normal cover thumbnail and no warning treatment.
- **Listener state moves to the right rail and is compacted** to one row:
  the Heart state button and Rating select, with a one-line account-scope note.
  The long heart/status sentences are removed.
- Identity stays where it is; Field locks and the page note remain in the right
  rail. At narrow widths the order becomes Identity → Releases → Listener state
  → Field locks, so Releases still reads first.
- The right rail keeps the existing 356 px width. The release grid is responsive
  (five columns at 1600 px, two at phone width).

## Mock data

The page uses the Men at Work identity, seven Releases and listener state visible
in the production reference. Brazil and Super Hits are marked as missing
artwork to demonstrate the state; covers are generated placeholders, not album
art. All controls are inert in this mockup.

## Implementation outcome

The layout shipped in the Admin UI with the proposal's structure. The API added
the additive optional `Release.hasPrimaryArtwork` field, computed from the
Release's current primary artwork; the UI uses that field rather than inferring
missing artwork from a placeholder image. The implemented header and filter
counts are page-local while more Release pages exist, and the Table view keeps
an explicit missing-artwork marker. The current implementation uses the actual
Release covers and the API's artwork status instead of the generated covers in
this mockup.
