//! Optional AIR structured-decision boundary (S2-04).
//!
//! AIR is candidate-bound and advisory. The evaluator validates a strict JSON
//! response (no extra fields), enforces a timeout, and never converts a decision
//! into deletion or identity equivalence. A decision is stored as scoped evidence
//! with its model reference.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use melodee_domain::public_id::PublicId;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::store::StoreError;

/// Candidate kind in an AIR request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AirKind {
    /// Artist.
    Artist,
    /// Release.
    Release,
    /// Track.
    Track,
}

impl AirKind {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Release => "release",
            Self::Track => "track",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "artist" => Some(Self::Artist),
            "release" => Some(Self::Release),
            "track" => Some(Self::Track),
            _ => None,
        }
    }
}

/// Candidate-bound request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AirRequest {
    /// Candidate kind.
    pub candidate_kind: AirKind,
    /// Candidate public id.
    pub candidate_id: String,
    /// Subject kind.
    pub subject_kind: AirKind,
    /// Subject public id.
    pub subject_id: String,
    /// Compact evidence references (bounded).
    #[serde(default)]
    pub evidence_refs: Vec<String>,
}

/// AIR verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirDecisionKind {
    /// Accept the candidate for the subject.
    Accept,
    /// Reject the candidate for the subject.
    Reject,
    /// Insufficient evidence; abstain.
    Abstain,
}

impl AirDecisionKind {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Reject => "reject",
            Self::Abstain => "abstain",
        }
    }
}

/// Validated AIR response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirDecision {
    /// Candidate public id (must match the request).
    pub candidate_id: String,
    /// Verdict.
    pub decision: AirDecisionKind,
    /// Confidence in basis points (0–10,000).
    pub confidence_basis_points: u16,
    /// Stable reason.
    pub reason_code: String,
    /// Evidence references returned by the model.
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawResponse {
    candidate_id: String,
    decision: String,
    confidence_basis_points: u16,
    reason_code: String,
    #[serde(default)]
    evidence_refs: Vec<String>,
}

/// AIR evaluation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AirError {
    /// Request or response failed strict validation.
    Invalid(String),
    /// The client failed or timed out.
    Client(String),
    /// The response arrived after the deadline.
    Timeout,
    /// Persistence failed.
    Store(String),
}

impl core::fmt::Display for AirError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(detail) => write!(formatter, "AIR validation: {detail}"),
            Self::Client(detail) => write!(formatter, "AIR client: {detail}"),
            Self::Timeout => formatter.write_str("AIR client timed out"),
            Self::Store(detail) => write!(formatter, "AIR persistence: {detail}"),
        }
    }
}

impl core::error::Error for AirError {}

/// Asynchronous model client returning a JSON object.
pub type AirClient =
    Arc<dyn Fn(AirRequest) -> BoxFuture<'static, Result<String, String>> + Send + Sync>;

fn bounded(value: &str, max: usize) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed.len() <= max
}

fn valid_request(request: &AirRequest) -> Result<(), AirError> {
    Uuid::parse_str(&request.candidate_id)
        .map_err(|_| AirError::Invalid("candidateId is not a UUID".to_owned()))?;
    Uuid::parse_str(&request.subject_id)
        .map_err(|_| AirError::Invalid("subjectId is not a UUID".to_owned()))?;
    if request.evidence_refs.len() > 20
        || request
            .evidence_refs
            .iter()
            .any(|reference| !bounded(reference, 500))
    {
        return Err(AirError::Invalid(
            "evidenceRefs are empty/too many/too long".to_owned(),
        ));
    }
    Ok(())
}

fn parse_response(request: &AirRequest, raw: &str) -> Result<AirDecision, AirError> {
    let response: RawResponse = serde_json::from_str(raw)
        .map_err(|_| AirError::Invalid("response is not the strict AIR schema".to_owned()))?;
    if response.candidate_id != request.candidate_id {
        return Err(AirError::Invalid(
            "response candidateId does not match the request".to_owned(),
        ));
    }
    let decision = match response.decision.as_str() {
        "accept" => AirDecisionKind::Accept,
        "reject" => AirDecisionKind::Reject,
        "abstain" => AirDecisionKind::Abstain,
        _ => {
            return Err(AirError::Invalid(
                "decision must be accept, reject or abstain".to_owned(),
            ));
        }
    };
    if response.confidence_basis_points > 10_000 {
        return Err(AirError::Invalid(
            "confidenceBasisPoints exceeds 10000".to_owned(),
        ));
    }
    if !bounded(&response.reason_code, 100) {
        return Err(AirError::Invalid(
            "reasonCode is blank or too long".to_owned(),
        ));
    }
    if response.evidence_refs.len() > 20
        || response
            .evidence_refs
            .iter()
            .any(|reference| !bounded(reference, 500))
    {
        return Err(AirError::Invalid(
            "response evidence refs are invalid".to_owned(),
        ));
    }
    Ok(AirDecision {
        candidate_id: response.candidate_id,
        decision,
        confidence_basis_points: response.confidence_basis_points,
        reason_code: response.reason_code,
        evidence_refs: response.evidence_refs,
    })
}

/// Evaluate one candidate with a hard timeout and strict response validation.
///
/// # Errors
/// Returns [`AirError`] for invalid request/response, client failure or timeout.
pub async fn evaluate(
    client: &AirClient,
    request: AirRequest,
    timeout: std::time::Duration,
) -> Result<AirDecision, AirError> {
    valid_request(&request)?;
    let raw = tokio::time::timeout(timeout, client(request.clone()))
        .await
        .map_err(|_| AirError::Timeout)?
        .map_err(AirError::Client)?;
    parse_response(&request, &raw)
}

/// Persist an AIR decision as advisory evidence.
///
/// # Errors
/// Returns [`AirError::Store`] for invalid bindings or database failure.
pub async fn record(
    pool: &PgPool,
    request: &AirRequest,
    decision: &AirDecision,
    model_ref: &str,
    now: Timestamp,
) -> Result<PublicId<melodee_domain::kind::Decision>, AirError> {
    if decision.candidate_id != request.candidate_id {
        return Err(AirError::Invalid("candidate id mismatch".to_owned()));
    }
    if !bounded(model_ref, 200) {
        return Err(AirError::Invalid(
            "model reference is blank/too long".to_owned(),
        ));
    }
    let public_id = PublicId::<melodee_domain::kind::Decision>::generate();
    sqlx::query(
        "INSERT INTO air_decision \
         (public_id, candidate_kind, candidate_public_id, subject_kind, subject_public_id, \
          decision, confidence_basis_points, reason_code, evidence_ref, model_ref, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, \
                 to_timestamp($11::bigint / 1000.0))",
    )
    .bind(public_id.as_uuid())
    .bind(request.candidate_kind.as_str())
    .bind(
        Uuid::parse_str(&request.candidate_id)
            .map_err(|_| AirError::Invalid("candidate id".to_owned()))?,
    )
    .bind(request.subject_kind.as_str())
    .bind(
        Uuid::parse_str(&request.subject_id)
            .map_err(|_| AirError::Invalid("subject id".to_owned()))?,
    )
    .bind(decision.decision.as_str())
    .bind(i32::from(decision.confidence_basis_points))
    .bind(&decision.reason_code)
    .bind(decision.evidence_refs.first())
    .bind(model_ref)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .execute(pool)
    .await
    .map_err(|error| AirError::Store(StoreError::Database(error).to_string()))?;
    Ok(public_id)
}

/// Validate that a parsed kind token is recognized (used by adapters).
#[must_use]
pub fn kind_from_str(value: &str) -> Option<AirKind> {
    AirKind::parse(value)
}

/// Build a request with UUID validation for adapter use.
///
/// # Errors
/// Returns [`AirError::Invalid`] for malformed ids or missing evidence bounds.
pub fn request(
    candidate_kind: AirKind,
    candidate: PublicId<melodee_domain::kind::Track>,
    subject_kind: AirKind,
    subject: PublicId<melodee_domain::kind::Track>,
    evidence_refs: Vec<String>,
) -> Result<AirRequest, AirError> {
    let request = AirRequest {
        candidate_kind,
        candidate_id: candidate.to_hyphenated(),
        subject_kind,
        subject_id: subject.to_hyphenated(),
        evidence_refs,
    };
    valid_request(&request)?;
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn request() -> AirRequest {
        AirRequest {
            candidate_kind: AirKind::Track,
            candidate_id: "11111111-1111-4111-8111-111111111111".to_owned(),
            subject_kind: AirKind::Track,
            subject_id: "22222222-2222-4222-8222-222222222222".to_owned(),
            evidence_refs: vec!["acoustid:abc".to_owned()],
        }
    }

    fn client(raw: &'static str) -> AirClient {
        Arc::new(move |_request| Box::pin(async move { Ok(raw.to_owned()) }))
    }

    #[tokio::test]
    async fn strict_candidate_bound_response_is_accepted() {
        let raw = r#"{"candidateId":"11111111-1111-4111-8111-111111111111","decision":"reject","confidenceBasisPoints":8500,"reasonCode":"different_recording","evidenceRefs":["acoustid:abc"]}"#;
        let decision = evaluate(&client(raw), request(), Duration::from_secs(1))
            .await
            .expect("decision");
        assert_eq!(decision.decision, AirDecisionKind::Reject);
        assert_eq!(decision.confidence_basis_points, 8_500);
    }

    #[tokio::test]
    async fn wrong_candidate_extra_fields_and_bad_confidence_are_rejected() {
        for raw in [
            r#"{"candidateId":"99999999-9999-4999-8999-999999999999","decision":"accept","confidenceBasisPoints":9000,"reasonCode":"match","evidenceRefs":[]}"#,
            r#"{"candidateId":"11111111-1111-4111-8111-111111111111","decision":"accept","confidenceBasisPoints":9000,"reasonCode":"match","evidenceRefs":[],"delete":true}"#,
            r#"{"candidateId":"11111111-1111-4111-8111-111111111111","decision":"accept","confidenceBasisPoints":10001,"reasonCode":"match","evidenceRefs":[]}"#,
        ] {
            assert!(matches!(
                evaluate(&client(raw), request(), Duration::from_secs(1)).await,
                Err(AirError::Invalid(_))
            ));
        }
    }

    #[tokio::test]
    async fn timeout_is_a_distinct_failure() {
        let slow: AirClient = Arc::new(|_request| {
            Box::pin(async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                Ok("{}".to_owned())
            })
        });
        assert_eq!(
            evaluate(&slow, request(), Duration::from_millis(10)).await,
            Err(AirError::Timeout)
        );
    }
}
