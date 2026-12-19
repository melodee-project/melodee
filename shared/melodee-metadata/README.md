# melodee-metadata

Shared, bounded and I/O-free sidecar metadata discovery for Melodee ingestion
and offline CLI diagnostics. It parses supplied text, records typed evidence and
resolves field conflicts. Adapters own filesystem access, audio probes, source
identity and correction authority.

Published contracts:

- `schema/metadata-v2.schema.json` — normalized metadata interchange;
- `schema/diagnostic-report-v1.schema.json` — machine diagnostic report;
- `fixtures/cases.json` — reviewed, labelled fixtures and expectations.

The crate does not contain a server client, database driver, HTTP runtime or
catalog identity resolution. A generated metadata document is output, not a
source of executable or operator authority.
