# Auth UI architecture decisions

These records implement or propose local consequences of the API's accepted ADRs
0004/0009/0010/0011; they do not supersede them. Owner review is required for proposed
choices.

Record creation, routing, numbering and the status vocabulary are governed by the
root [distribution ADR rules](../../../design/adr/README.md) and the root
`AGENTS.md`. Use the next free number in this directory and update this index in
the same change that adds or retires a record.

| ADR | Decision | State |
|---|---|---|
| [0001](0001-boundary.md) | Separate browser UI, API-owned auth | Inherited accepted direction |
| [0002](0002-web-stack.md) | Incremental typed frontend + same-origin delivery | Accepted implementation |
| [0003](0003-browser-security.md) | Deliberate confirmation and bound consent | Accepted implementation |
| [0004](0004-contract-verification.md) | Pinned contract and real vertical proof | Accepted implementation |
| [0005](0005-passkey-browser-boundary.md) | Cookie-only passkeys, sign-in, labels and step-up | Accepted implementation for 1.0.0 |
| [0006](0006-release-versioning.md) | CalVer, separate API contract declaration and release metadata | Accepted implementation |
