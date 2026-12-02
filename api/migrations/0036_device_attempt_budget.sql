-- S3-03 — Approval attempt budget for device user codes.
--
-- An authenticated account may approve/deny only a bounded number of device
-- grants in a window, limiting user-code guessing from a compromised session.

CREATE TABLE auth_device_attempt (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    attempted_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX auth_device_attempt_window_idx
    ON auth_device_attempt (account_id, attempted_at);
