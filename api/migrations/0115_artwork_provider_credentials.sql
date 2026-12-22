-- ADR-0100: shared provider credential-failure state. Invalid credentials are a
-- provider/configuration problem, not a per-owner no-match; the manager stops
-- retrying the provider across owners until the block expires.
ALTER TABLE artwork_provider_throttle
    ADD COLUMN credential_failed_until TIMESTAMPTZ;
