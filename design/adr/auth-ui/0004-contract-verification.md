# ADR 0004 — Pinned API artifact and browser-to-CLI proof

**State:** accepted implementation for API 1.0.0; the joint CLI portion remains external.

Pin exact upstream OpenAPI artifact and source revision, generate typed client bindings, validate real responses and document incomplete schemas. Do not claim full types where contract uses generic objects. Separate fast deterministic tests from live integration. A3 requires real API, DB, isolated SMTP, HTTPS front door, browser and real CLI credential lifecycle, without an injected session or direct approval shortcut. Existing API/CLI reports are useful baseline evidence, not real browser proof. Fail missing dependencies transparently; do not invent routes or silently downgrade security. Production release remains independently reviewed, provider/client qualified and owner authorized.
