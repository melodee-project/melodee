//! S0-06 authentication mechanics suite (spike scope).
//!
//! Proves the in-process security contract: opaque tokens stored only as digests,
//! rotation with family replay detection, one-winner concurrent refresh, one-time
//! challenges, and PKCE S256. Provider flows, real browsers/devices and the
//! compatibility credential matrix are out of scope and recorded as gaps.

use melodee_api::auth::{
    AccountId, AuthError, CodeVerifier, DEFAULT_SESSION_ABSOLUTE_MS, DEFAULT_SESSION_ROTATION_MS,
    OneTimeChallenge, SessionStore, challenge_for, verify_challenge,
};
use melodee_domain::reporting::Timestamp;

fn at(ms: u64) -> Timestamp {
    Timestamp::from_millis(ms)
}

fn issue(store: &mut SessionStore) -> melodee_api::auth::IssuedSession {
    store
        .issue(
            AccountId::generate(),
            "magic_link",
            at(1_000),
            DEFAULT_SESSION_ROTATION_MS,
            DEFAULT_SESSION_ABSOLUTE_MS,
        )
        .expect("issue session")
}

#[test]
fn session_tokens_are_digest_only_and_expire() {
    let mut store = SessionStore::new();
    let issued = issue(&mut store);
    let session = store
        .authenticate(issued.token.expose(), at(2_000))
        .expect("authenticate");
    assert_ne!(session.digest.to_hex(), issued.token.expose());
    assert_eq!(
        store.authenticate(issued.token.expose(), at(u64::MAX / 2)),
        Err(AuthError::Expired)
    );
    assert_eq!(
        store.authenticate(&"f".repeat(64), at(2_000)),
        Err(AuthError::UnknownToken)
    );
    assert_eq!(
        store.authenticate("not-a-token", at(2_000)),
        Err(AuthError::UnknownToken)
    );
}

#[test]
fn refresh_rotation_detects_replay_and_revokes_the_family() {
    let mut store = SessionStore::new();
    let first = issue(&mut store);
    let second = store
        .rotate(first.token.expose(), at(2_000), DEFAULT_SESSION_ROTATION_MS)
        .expect("rotate");
    assert_eq!(second.session.generation, 1);
    assert_eq!(second.session.family, first.session.family);

    // Replaying the consumed token is treated as theft.
    assert_eq!(
        store.authenticate(first.token.expose(), at(3_000)),
        Err(AuthError::ReplayDetected)
    );
    assert!(store.is_family_revoked(second.session.family));
    assert_eq!(
        store.authenticate(second.token.expose(), at(3_000)),
        Err(AuthError::Revoked)
    );
}

#[test]
fn concurrent_refresh_applies_to_one_worker_only() {
    let mut store = SessionStore::new();
    let issued = issue(&mut store);
    let winner = store
        .rotate(
            issued.token.expose(),
            at(2_000),
            DEFAULT_SESSION_ROTATION_MS,
        )
        .expect("first refresh");
    let loser = store.rotate(
        issued.token.expose(),
        at(2_001),
        DEFAULT_SESSION_ROTATION_MS,
    );
    assert_eq!(loser, Err(AuthError::ReplayDetected));
    assert!(store.is_family_revoked(winner.session.family));
}

#[test]
fn logout_revokes_every_session_in_the_family() {
    let mut store = SessionStore::new();
    let first = issue(&mut store);
    let second = store
        .rotate(first.token.expose(), at(2_000), DEFAULT_SESSION_ROTATION_MS)
        .expect("rotate");
    store
        .revoke(second.token.expose(), at(3_000))
        .expect("logout");
    assert_eq!(
        store.authenticate(second.token.expose(), at(4_000)),
        Err(AuthError::Revoked)
    );
    assert_eq!(
        store.authenticate(first.token.expose(), at(4_000)),
        Err(AuthError::Revoked)
    );
}

#[test]
fn magic_link_and_device_challenges_are_consumed_once() {
    let mut challenge =
        OneTimeChallenge::issue("magic_link", at(1_000), 300_000).expect("challenge");
    challenge
        .challenge
        .consume(challenge.secret.expose(), at(2_000))
        .expect("first consumption");
    assert!(
        challenge
            .challenge
            .consume(challenge.secret.expose(), at(2_001))
            .is_err()
    );

    let mut expired = OneTimeChallenge::issue("device_code", at(1_000), 1_000).expect("challenge");
    assert!(
        expired
            .challenge
            .consume(expired.secret.expose(), at(500_000))
            .is_err()
    );
}

#[test]
fn pkce_s256_round_trip_uses_the_rfc_vector() {
    let verifier =
        CodeVerifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").expect("verifier");
    let challenge = challenge_for(&verifier);
    assert_eq!(
        challenge.expose(),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert!(verify_challenge(&verifier, &challenge));
    let tampered =
        CodeVerifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXl").expect("verifier");
    assert!(!verify_challenge(&tampered, &challenge));
}
