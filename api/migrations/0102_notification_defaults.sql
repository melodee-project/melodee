-- Give existing administrators the in-app security/operations inbox by default.
--
-- Notification channels were opt-in, so an administrator who never opened
-- Notification Preferences received no in-app evidence of job failures, storage
-- problems or security events. Warning severity keeps routine informational
-- events out while making failures and credential/session changes visible. The
-- row is a default, not a policy lock: an administrator may disable it or raise
-- the threshold from Notification Preferences.

INSERT INTO notification_subscription (account_id, channel, minimum_severity, enabled)
SELECT DISTINCT a.id, 'in_app', 'warning', TRUE
FROM account a
JOIN account_capability c ON c.account_id = a.id AND c.revoked_at IS NULL
WHERE a.status = 'active'
  AND c.capability IN (
      'admin_jobs', 'admin_catalog', 'admin_storage',
      'admin_providers', 'admin_reports', 'admin_accounts'
  )
  AND NOT EXISTS (
      SELECT 1 FROM notification_subscription s
      WHERE s.account_id = a.id AND s.channel = 'in_app'
  )
ON CONFLICT (account_id, channel) DO NOTHING;
