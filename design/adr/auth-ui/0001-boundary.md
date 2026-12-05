# ADR 0001 — Independent UI, API-owned identity

**State:** inherited accepted direction (upstream ADR 0004, D14/D24).

Keep the existing React proof of concept and independent repository. `melodee-auth` is a Rust crate within the headless API; browser UI has no database or credential-verification service. Listener identity survives provider/credential changes. The UI presents only operations supported by server policy and contract. Same product covers ordinary listeners and administrators; Admin UI is not required for authentication. Trade-off: upstream API changes may block UI features; coordinate explicit contracts rather than duplicating behavior. No binary objects in databases, including credential objects. No new mandatory identity service.
