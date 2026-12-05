# ADR 0004 — Native authentication and separate account UI

**Status:** Accepted direction; protocol/library implementation gates remain open. **Date:** 2026-11-28. **Decisions:** D14, D24.

## Context

The user wants smooth Google sign-in, passkeys, magic links and Android biometric convenience without a required external identity deployment or future dependence on one identity product's licensing choices. The API must remain headless. Existing compatibility clients impose their own login contracts.

## Decision

Implement narrow account/authentication capability in `melodee-auth` inside the API, using mature protocol/cryptographic libraries. Keep sign-in and account management in a separate auth UI. A stable Melodee user owns linked credentials and listener state. Native client flows and local biometric unlock are distinct controls.

Prove supported OpenSubsonic and Jellyfin authentication mechanisms early. Protocol credentials are explicitly separated from native sessions and scoped automation credentials. No provider password or passkey secret is repurposed as a compatibility password.

## Consequences

Owning authentication includes authorization-server, session, replay, recovery and revocation obligations; a Google client library alone is insufficient. Protected object persistence honors the no-binary-database rule. License review reduces dependency risk without guaranteeing future maintainers' choices. A real-client matrix, recovery exercises and security review are release gates.

Detailed contract: [authentication](../../../api/design/architecture/06-auth-and-security.md). Validation: V06–V07, V17, V20. Acceptance: A35–A39, A45, A52.

