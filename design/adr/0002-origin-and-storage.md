# ADR 0002 — Candidate same-origin edge and storage layout

Status: proposed; not qualified or explicitly chosen by owner.

Use dedicated nginx HTTPS edge, API on internal HTTP with same origin public URL,
separate static UI containers, DB on private network and no non-edge host ports.
Use current upstream Auth UI template mount adapter, propose HTTP 8080 Admin UI
contract, preserve Origin/Sec-Fetch and cookies. Default loopback bind; operator
DNS and certificate. CLI same origin via internal DNS alias. Keep media and DB
persistent, stable volume mount paths, no binary Catalog blobs. First-install
migration explicit; start uses non-mutating schema check. No in-place automatic
legacy upgrade, default credentials or public exposure. Open questions and test
requirements are in COMPONENT-CONTRACTS and STATUS. Consider a supported external
proxy, automatic TLS and secret-file runtime contract once baseline is proven.
