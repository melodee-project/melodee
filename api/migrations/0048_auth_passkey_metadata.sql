-- S3-01/A4 — Passkey credential metadata and passkey step-up ceremonies.
--
-- `label` is operator/account supplied display metadata (bounded, no secret).
-- Passkey step-up re-authenticates an existing interactive session with a real
-- WebAuthn assertion; it is a distinct ceremony purpose from enrollment and
-- account-level authentication. No binary column or credential material is added.

ALTER TABLE auth_passkey_credential ADD COLUMN label TEXT;

ALTER TABLE auth_passkey_credential
    ADD CONSTRAINT auth_passkey_credential_label_length CHECK (
        label IS NULL OR char_length(btrim(label)) BETWEEN 1 AND 100
    );

ALTER TABLE auth_passkey_ceremony
    DROP CONSTRAINT auth_passkey_ceremony_purpose_known;

ALTER TABLE auth_passkey_ceremony
    ADD CONSTRAINT auth_passkey_ceremony_purpose_known CHECK (
        purpose IN ('register', 'authenticate', 'step_up')
    );
