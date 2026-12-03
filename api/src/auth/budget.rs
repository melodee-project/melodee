//! Shared fixed-window request budgets.
//!
//! One durable table backs both per-contact ceremony budgets and the admission
//! budgets applied to anonymous authentication work. A budget row is created or
//! incremented only while it is below its limit, so concurrent requests cannot
//! overshoot by a read-then-write race. Rows are pruned by the periodic auth
//! cleanup task.

use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;

use crate::store::StoreError;

/// Consume one unit of a fixed-window budget.
///
/// Returns `true` when the request is within budget and `false` when the window
/// is exhausted. The window is aligned to `window_ms` boundaries so every caller
/// with the same scope shares one window.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn consume(
    pool: &PgPool,
    scope: &str,
    key: &str,
    limit: u32,
    window_ms: u64,
    now: Timestamp,
) -> Result<bool, StoreError> {
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let window_ms_i64 = i64::try_from(window_ms).unwrap_or(i64::MAX).max(1);
    let window = (now_ms / window_ms_i64) * window_ms_i64;
    let row: Option<(i32,)> = sqlx::query_as(
        "INSERT INTO auth_request_budget (scope, budget_key, window_start, requests) \
         VALUES ($4, $1, to_timestamp($2::bigint / 1000.0), 1) \
         ON CONFLICT (scope, budget_key, window_start) DO UPDATE \
         SET requests = auth_request_budget.requests + 1 \
         WHERE auth_request_budget.requests < $3 RETURNING requests",
    )
    .bind(key)
    .bind(window)
    .bind(i32::try_from(limit).unwrap_or(i32::MAX))
    .bind(scope)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Anonymous-authentication admission policy.
///
/// `per_source` and `global` are evaluated independently: both must admit the
/// request. Values are deliberately generous enough for ordinary use (including
/// several clients behind one address) while bounding durable row creation and
/// outbound mail/provider work under a flood.
#[derive(Debug, Clone, Copy)]
pub struct Admission {
    /// Budget scope name, stable across releases.
    pub scope: &'static str,
    /// Window length in milliseconds.
    pub window_ms: u64,
    /// Requests allowed per client source per window.
    pub per_source: u32,
    /// Requests allowed across every source per window.
    pub global: u32,
}

/// Magic-link and recovery request admission (per hour).
pub const MAGIC_LINK_REQUEST: Admission = Admission {
    scope: "admission.magic_link",
    window_ms: 60 * 60 * 1_000,
    per_source: 30,
    global: 600,
};

/// Device-code creation admission (per hour).
pub const DEVICE_CODE_START: Admission = Admission {
    scope: "admission.device_code",
    window_ms: 60 * 60 * 1_000,
    per_source: 30,
    global: 600,
};

/// Passkey sign-in ceremony creation admission (per hour).
pub const PASSKEY_START: Admission = Admission {
    scope: "admission.passkey_start",
    window_ms: 60 * 60 * 1_000,
    per_source: 60,
    global: 1_200,
};

/// Google sign-in transaction creation admission (per hour).
pub const GOOGLE_START: Admission = Admission {
    scope: "admission.google_start",
    window_ms: 60 * 60 * 1_000,
    per_source: 60,
    global: 1_200,
};

/// Google sign-in token exchange admission. A verified token is expensive
/// (JWKS verification); the window still allows retries after a transient
/// provider failure.
pub const GOOGLE_TOKEN: Admission = Admission {
    scope: "admission.google_token",
    window_ms: 10 * 60 * 1_000,
    per_source: 60,
    global: 1_200,
};

/// Device-token polling admission. A legitimate CLI polls about once per
/// advertised interval (5 s), which is 120 polls per ten minutes; this leaves
/// headroom while bounding a flood of distinct unknown codes.
pub const DEVICE_TOKEN: Admission = Admission {
    scope: "admission.device_token",
    window_ms: 10 * 60 * 1_000,
    per_source: 240,
    global: 4_800,
};

/// Anonymous invitation acceptance admission (per hour).
pub const INVITATION_ACCEPT: Admission = Admission {
    scope: "admission.invitation_accept",
    window_ms: 60 * 60 * 1_000,
    per_source: 30,
    global: 600,
};

/// Administrator bootstrap admission (per hour). Bootstrap is a one-time setup
/// path, so the bound is intentionally small.
pub const BOOTSTRAP: Admission = Admission {
    scope: "admission.bootstrap",
    window_ms: 60 * 60 * 1_000,
    per_source: 5,
    global: 20,
};

impl Admission {
    /// Admit one request from `source`.
    ///
    /// # Errors
    /// Returns [`StoreError`] for database failure.
    pub async fn admit(
        &self,
        pool: &PgPool,
        source: &str,
        now: Timestamp,
    ) -> Result<bool, StoreError> {
        let source_key = format!("source:{source}");
        if !consume(
            pool,
            self.scope,
            &source_key,
            self.per_source,
            self.window_ms,
            now,
        )
        .await?
        {
            return Ok(false);
        }
        consume(pool, self.scope, "global", self.global, self.window_ms, now).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admission_policies_are_ordered_and_positive() {
        for policy in [
            MAGIC_LINK_REQUEST,
            DEVICE_CODE_START,
            PASSKEY_START,
            GOOGLE_START,
            GOOGLE_TOKEN,
            DEVICE_TOKEN,
            INVITATION_ACCEPT,
            BOOTSTRAP,
        ] {
            assert!(policy.window_ms > 0);
            assert!(policy.per_source > 0);
            assert!(policy.global >= policy.per_source);
        }
    }
}
