# Developing metadata parsers

The shared implementation is the Rust crate
[`shared/melodee-metadata`](https://github.com/melodee-project/melodee/blob/main/shared/melodee-metadata/README.md). It is used by
the API and by the local CLI commands. It has its own workspace and lockfile and
depends only on serialization and Unicode normalization. It has no filesystem,
network, database, async-runtime, media or credential dependency.

## Boundaries

Parsers implement `MetadataParser`:

```rust
pub trait MetadataParser: Send + Sync {
    fn descriptor(&self) -> &'static ParserDescriptor;
    fn detect(&self, input: &ParserInput<'_>) -> Detection;
    fn parse(&self, input: &ParserInput<'_>, context: &ParseContext<'_>) -> ParseOutput;
}
```

`ParserInput` contains a safe relative name, extension hint, decoded text and the
adapter-assigned role. A parser may read only that input and optional read-only
context. It must not inspect the filesystem, fetch a URL, query the database,
request a canonical entity or mutate a document.

`ParseOutput` contains typed claims, format structure separated from descriptive
fields, diagnostics and capability (`metadata`, `inventory`, or `verification`).
Detection confidence is an evidence rank, not a probability. Field confidence is
a separate category. The resolver applies field precedence and equivalence; a
parser cannot grant operator authority.

## Add a format or verified version

1. Add a module under `shared/melodee-metadata/src/parsers/`. Reuse family helpers
   only where the syntax is genuinely shared. A layout that is known to be
   incompatible needs its own handler and positive version evidence.
2. Give the parser a stable `ParserDescriptor` ID, family, extensions, positive
   signatures, supported observed versions, fields and capabilities. Do not claim
   unobserved vendor versions. The generic fallback IDs are explicit and must
   remain conservative.
3. Return claims with the correct semantic field, source class, source location
   and original value when normalization changes the display value. Report
   missing external context separately from malformed content.
4. Register the parser in `Registry::production()`. Registration order is not
   significant, duplicate IDs fail, and equal evidence must report ambiguity.
5. Add a sanitized, redistributable fixture. The fixture manifest at
   `shared/melodee-metadata/fixtures/cases.json` records the applicable parser,
   outcome, reason-code requirements, release values and track expectations.
   Expectations are reviewed values, not generated from the implementation.
6. Run the crate's own tests and lint, then both consumer gates.

```bash
cargo test --manifest-path shared/melodee-metadata/Cargo.toml --locked
cargo clippy --manifest-path shared/melodee-metadata/Cargo.toml --all-targets --locked -- -D warnings
cargo fmt --manifest-path shared/melodee-metadata/Cargo.toml -- --check
```

A test-only parser is constructed with `Registry::new` and is never registered
in production. That is how version-dispatch and unsupported-major behavior are
proved without claiming a vendor layout. The supplied fictional files under
`design/test-sidecar-files/06-version-dispatch` are not production support.

## Claims and resolution

A field key is a release, disc, or document-local track target. A track reference
combines disc, position, safe relative file and segment. A correction must
resolve to one target; a repeated number does not authorize a first-match guess.

The resolver compares values with field semantics:

- text normalization composes Unicode, folds case, and normalizes typographic
  quotes/dashes and whitespace;
- artist comparison recognizes `Last, First` versus `First Last` without
  rewriting the display value;
- title comparison ignores selected trailing release-type markers.

Non-equivalent competing strong claims are retained as conflicts. Deterministic
precedence may supply a display value, but an unresolved conflict keeps readiness
false. A weak filename, directory, or fallback value fills an absence and never
overrides a stronger claim. A generic rip-log date and an extraction/verification
date cannot establish a release year.

## Document and schemas

`MetadataDocumentV2` is the versioned interchange model. Resolved fields are
separate from sources, provenance, conflicts, read-only applied corrections and
extensions. Locations are one-based lines or JSON pointers. Persisted provenance
uses safe relative paths and never host paths, raw bodies, credentials or timing.
Serialization is deterministic; arrays have semantic ordering and maps are
ordered.

The canonical schema is
[`metadata-v2.schema.json`](https://github.com/melodee-project/melodee/blob/main/shared/melodee-metadata/schema/metadata-v2.schema.json).
The CLI report has a separate schema,
[`diagnostic-report-v1.schema.json`](https://github.com/melodee-project/melodee/blob/main/shared/melodee-metadata/schema/diagnostic-report-v1.schema.json).
JSON Schema covers shape and scalar ranges. The Rust semantic validator
additionally checks duplicate positions, safe paths, authority context, override
targets, unsupported versions and bounded output. A document can be valid and
partial; ingestion readiness is a separate evaluation.

Changing the document shape requires a new schema version and an explicit
compatibility decision. Do not add a field to v2 and let an older reader ignore
it silently. Unknown standard v2 fields are rejected; extension data belongs in
the namespaced `extensions` object and cannot affect resolution.

Versioned and legacy inputs are separate. An unversioned file is interpreted
with the existing aliases. An explicit unsupported `schemaVersion` fails and is
never reinterpreted as legacy. A generated v2 document is output and is not
consumed recursively as evidence. Only the reserved operator file can carry
authoritative corrections, and its authority comes from the adapter role.

## Ingestion staging

The API adapter resolves every sidecar/tag/name claim into the typed document,
serializes it into a private per-run staging file outside watched inputs, parses
and validates that file, and lets Release/Track construction read the validated
``MetadataDocumentV2``. The guard removes the file on success, errors and future
cancellation. A staging failure is diagnostic only; the already typed bounded
result remains available so valid audio is not blocked by a temporary-file
problem. Staging files are never included in watcher signatures, operator files,
receipts or cleanup decisions.

## Packaging

The crate is a source dependency, not a published package. The API and CLI
Dockerfiles receive it through the named BuildKit context `melodee-metadata`;
Compose and the image build helpers supply the repository source. The CLI source
archive contains sibling `cli/` and `shared/melodee-metadata/` directories so the
reviewed relative path dependency needs no generated manifest or duplicate copy.
When a new consumer is added, supply the context and include the crate in its
source archive and CI change scope.

## Limits and failure behavior

Use the shared constants in `model.rs`. Do not raise a consumer limit silently.
Parsing must refuse binary input before text parsers, bound reads and decoded
size, bound line lengths, tracks, playlists, claims and diagnostics, and retain
exact totals when detail is truncated. A safety limit is an explicit outcome.
A malformed optional sidecar is a diagnostic and must not invalidate otherwise
valid audio; unsafe required boundaries remain ingestion errors.

Fixtures must never contain private music, real exports, credentials or
unredacted personal paths. Include original bytes or a deterministic generator,
encoding and line-ending notes, the expected detection and outcome, and a source
label (`synthetic`, observed/public sanitized, or fictional/test-only).
