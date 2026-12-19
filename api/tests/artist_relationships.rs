//! Phase 2 & 3 integration suite for ADR-0063 (Artist Relationships & Relationship-Aware Search).
//!
//! Runs against a disposable PostgreSQL database (`MELODEE_TEST_DATABASE_URL`, via
//! `api/scripts/dev-db.sh` or `make -C api prechecks`).

use melodee_api::Database;
use melodee_api::store::artist_relationships::{
    self, CreateRelationshipInput, UpdateRelationshipInput,
};
use melodee_api::store::catalog::{self, NewRelease};
use melodee_api::store::deletion;
use melodee_api::store::query;
use melodee_domain::artist::{ArtistAlias, ArtistKind};
use melodee_domain::artist_relationship::{
    EvidenceSourceKind, PartialDate, RelationshipType, VerificationStatus,
};
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear, YearPrecision};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

async fn fresh_db() -> (PgPool, PgPool, String) {
    let base_url = std::env::var("MELODEE_TEST_DATABASE_URL")
        .expect("MELODEE_TEST_DATABASE_URL must be set to run database integration tests");
    let opts: PgConnectOptions = base_url.parse().expect("valid postgres URL");
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(opts.clone().database("postgres"))
        .await
        .expect("connect to postgres maintenance db");

    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let db_name = format!("melodee_test_ar_{}_{}", std::process::id(), seq);
    let create = format!("CREATE DATABASE \"{db_name}\"");
    sqlx::query(AssertSqlSafe(create))
        .execute(&admin_pool)
        .await
        .expect("create disposable test db");
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(opts.database(&db_name))
        .await
        .expect("connect to disposable test db");
    Database::from_pool(pool.clone())
        .apply_migrations()
        .await
        .expect("apply migrations 0000..0097");
    (pool, admin_pool, db_name)
}

async fn drop_db(pool: PgPool, admin_pool: PgPool, db_name: &str) {
    pool.close().await;
    let drop = format!("DROP DATABASE IF EXISTS \"{db_name}\" WITH (FORCE)");
    let _ = sqlx::query(AssertSqlSafe(drop)).execute(&admin_pool).await;
    admin_pool.close().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end constraint scenario
async fn constraints_multi_period_calendar_dates_and_symmetric_ordering() {
    let (pool, admin_url, db_name) = fresh_db().await;
    let a = catalog::resolve_or_create_artist(&pool, ArtistKind::Person, "Colin Hay", None)
        .await
        .expect("create a")
        .artist()
        .expect("artist a")
        .clone();
    let b = catalog::resolve_or_create_artist(&pool, ArtistKind::Group, "Men at Work", None)
        .await
        .expect("create b")
        .artist()
        .expect("artist b")
        .clone();

    // 1. Self-reference rejected.
    let self_err = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: a.public_id(),
            target_artist_id: a.public_id(),
            relationship_type: RelationshipType::MemberOf,
            start: PartialDate::default(),
            end: PartialDate::default(),
            ended: false,
            verification_status: VerificationStatus::Verified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "self test".to_owned(),
            evidence_confidence: None,
        },
        "admin",
    )
    .await;
    assert!(self_err.is_err(), "self-reference must be rejected");

    // 2. Invalid calendar date (1900-02-29 non-leap) rejected.
    let leap_err = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: a.public_id(),
            target_artist_id: b.public_id(),
            relationship_type: RelationshipType::MemberOf,
            start: PartialDate {
                year: Some(1900),
                month: Some(2),
                day: Some(29),
            },
            end: PartialDate::default(),
            ended: false,
            verification_status: VerificationStatus::Verified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "bad leap".to_owned(),
            evidence_confidence: None,
        },
        "admin",
    )
    .await;
    assert!(leap_err.is_err(), "invalid leap-year date must be rejected");

    // 3. Two distinct membership periods within the SAME calendar year (1985-01..03 and 1985-06..12) succeed!
    let p1 = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: a.public_id(),
            target_artist_id: b.public_id(),
            relationship_type: RelationshipType::MemberOf,
            start: PartialDate {
                year: Some(1985),
                month: Some(1),
                day: Some(1),
            },
            end: PartialDate {
                year: Some(1985),
                month: Some(3),
                day: Some(31),
            },
            ended: true,
            verification_status: VerificationStatus::Verified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "first 1985 tenure".to_owned(),
            evidence_confidence: None,
        },
        "admin",
    )
    .await
    .expect("first 1985 period");
    assert_eq!(p1.label, "Former member of");

    let p2 = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: a.public_id(),
            target_artist_id: b.public_id(),
            relationship_type: RelationshipType::MemberOf,
            start: PartialDate {
                year: Some(1985),
                month: Some(6),
                day: Some(1),
            },
            end: PartialDate {
                year: Some(1985),
                month: Some(12),
                day: Some(31),
            },
            ended: true,
            verification_status: VerificationStatus::Verified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "second 1985 tenure".to_owned(),
            evidence_confidence: None,
        },
        "admin",
    )
    .await
    .expect("second 1985 period within same calendar year");
    assert_ne!(p1.public_id, p2.public_id);

    // 4. Symmetric `collaborates_with` stored once; reverse direction collides as duplicate!
    let c1 = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: b.public_id(),
            target_artist_id: a.public_id(),
            relationship_type: RelationshipType::CollaboratesWith,
            start: PartialDate::default(),
            end: PartialDate::default(),
            ended: false,
            verification_status: VerificationStatus::Unverified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "collab".to_owned(),
            evidence_confidence: None,
        },
        "admin",
    )
    .await
    .expect("symmetric collab created");
    assert_eq!(c1.direction, "symmetric");

    let dup_sym = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: a.public_id(),
            target_artist_id: b.public_id(),
            relationship_type: RelationshipType::CollaboratesWith,
            start: PartialDate::default(),
            end: PartialDate::default(),
            ended: false,
            verification_status: VerificationStatus::Unverified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "reverse dup".to_owned(),
            evidence_confidence: None,
        },
        "admin",
    )
    .await;
    assert!(
        dup_sym.is_err(),
        "duplicate symmetric inverse must be rejected by NULLS NOT DISTINCT"
    );

    // 5. Automated enrichment cannot overwrite an administrative verified/rejected decision.
    let auto_err = artist_relationships::update_relationship(
        &pool,
        p1.public_id,
        &UpdateRelationshipInput {
            verification_status: Some(VerificationStatus::Unverified),
            automated_enrichment: true,
            ..Default::default()
        },
        "enrichment-bot",
    )
    .await;
    assert!(
        auto_err.is_err(),
        "automated enrichment must not overwrite verified decision"
    );

    drop_db(pool, admin_url, &db_name).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end acceptance scenario
async fn colin_hay_e2e_acceptance_search_ranking_inverse_non_recursion_and_lifecycle() {
    let (pool, admin_url, db_name) = fresh_db().await;

    // Seed mandatory acceptance entities (each with its own independent Release).
    let colin = catalog::resolve_or_create_artist(&pool, ArtistKind::Person, "Colin Hay", None)
        .await
        .expect("colin")
        .artist()
        .expect("colin")
        .clone();
    let colin_band =
        catalog::resolve_or_create_artist(&pool, ArtistKind::Group, "Colin Hay Band", None)
            .await
            .expect("colin_band")
            .artist()
            .expect("colin_band")
            .clone();
    let men_at_work =
        catalog::resolve_or_create_artist(&pool, ArtistKind::Group, "Men at Work", None)
            .await
            .expect("maw")
            .artist()
            .expect("maw")
            .clone();
    // 2-hop Artist (member of Men at Work) -> MUST NOT appear when searching "Colin Hay"!
    let greg_ham = catalog::resolve_or_create_artist(&pool, ArtistKind::Person, "Greg Ham", None)
        .await
        .expect("greg")
        .artist()
        .expect("greg")
        .clone();
    // Unverified candidate -> MUST NOT appear in listener search!
    let unverified_proj =
        catalog::resolve_or_create_artist(&pool, ArtistKind::Group, "Unverified Project", None)
            .await
            .expect("unv")
            .artist()
            .expect("unv")
            .clone();
    // Duplicate alias Artist for merge transfer test.
    let colin_dup =
        catalog::resolve_or_create_artist(&pool, ArtistKind::Person, "Hay, Colin", None)
            .await
            .expect("dup")
            .artist()
            .expect("dup")
            .clone();

    // Independent Releases per Artist.
    for (artist, title, year) in [
        (&colin, "Looking for Jack", 1987),
        (&colin_band, "Wayfaring Sons", 1990),
        (&men_at_work, "Business as Usual", 1981),
    ] {
        let nr = NewRelease {
            title,
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: ReleaseYear::new(year, YearPrecision::Year, None, None, 2026).expect("year"),
        };
        catalog::resolve_or_create_release(&pool, &nr)
            .await
            .expect("create release");
    }

    // Allowlisted ingestion alias + non-allowlisted internal alias.
    let ing_alias = ArtistAlias::new(colin.id(), "Colin J. Hay", "ingestion").expect("alias");
    catalog::add_artist_alias(&pool, &ing_alias)
        .await
        .expect("add ingestion alias");
    let internal_alias =
        ArtistAlias::new(colin.id(), "secret_internal_tag", "internal_debug").expect("alias");
    catalog::add_artist_alias(&pool, &internal_alias)
        .await
        .expect("add internal alias");

    // Verified relationships:
    // 1. Colin Hay --member_of--> Men at Work
    let rel_maw = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: colin.public_id(),
            target_artist_id: men_at_work.public_id(),
            relationship_type: RelationshipType::MemberOf,
            start: PartialDate {
                year: Some(1979),
                month: None,
                day: None,
            },
            end: PartialDate {
                year: Some(1986),
                month: None,
                day: None,
            },
            ended: true,
            verification_status: VerificationStatus::Verified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "Lead vocalist and co-founder of Men at Work".to_owned(),
            evidence_confidence: None,
        },
        "steven",
    )
    .await
    .expect("create colin->maw");

    // 2. Colin Hay Band --backing_band_of--> Colin Hay
    let _rel_band = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: colin_band.public_id(),
            target_artist_id: colin.public_id(),
            relationship_type: RelationshipType::BackingBandOf,
            start: PartialDate::default(),
            end: PartialDate::default(),
            ended: false,
            verification_status: VerificationStatus::Verified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "Colin Hay's backing band".to_owned(),
            evidence_confidence: None,
        },
        "steven",
    )
    .await
    .expect("create band->colin");

    // 3. Greg Ham --member_of--> Men at Work (2 hops from Colin Hay)
    let _rel_greg = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: greg_ham.public_id(),
            target_artist_id: men_at_work.public_id(),
            relationship_type: RelationshipType::MemberOf,
            start: PartialDate::default(),
            end: PartialDate::default(),
            ended: false,
            verification_status: VerificationStatus::Verified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Admin,
            evidence_source_ref: None,
            evidence_summary: "Band member".to_owned(),
            evidence_confidence: None,
        },
        "steven",
    )
    .await
    .expect("create greg->maw");

    // 4. Unverified relationship from Colin Hay -> Unverified Project (MUST NOT appear in search!)
    let _rel_unv = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: colin.public_id(),
            target_artist_id: unverified_proj.public_id(),
            relationship_type: RelationshipType::SideProjectOf,
            start: PartialDate::default(),
            end: PartialDate::default(),
            ended: false,
            verification_status: VerificationStatus::Unverified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Phase1CandidateImport,
            evidence_source_ref: None,
            evidence_summary: "unverified candidate".to_owned(),
            evidence_confidence: None,
        },
        "steven",
    )
    .await
    .expect("create unverified");

    // --- Acceptance Check 1: Native search for "colin hay" ---
    let page = query::search_page(
        &pool,
        0,
        "colin hay",
        20,
        true,
        false,
        false,
        None,
        None,
        None,
    )
    .await
    .expect("native search");
    let names: Vec<&str> = page
        .artists
        .iter()
        .map(|a| a.display_name.as_str())
        .collect();
    assert_eq!(
        names,
        vec!["Colin Hay", "Colin Hay Band", "Men at Work"],
        "Searching 'Colin Hay' must return Colin Hay (rank 0), Colin Hay Band (rank 2), Men at Work (rank 4), without 2-hop Greg Ham or Unverified Project"
    );
    assert_eq!(
        page.counts.artists, 3,
        "the total must match the complete bounded relationship result set"
    );

    // --- Acceptance Check 2: Centralized compat search (OpenSubsonic search3 / Jellyfin) ---
    let compat_ids = query::search_artist_ids_ranked(&pool, "Colin Hay", 20, 0)
        .await
        .expect("compat search");
    assert_eq!(
        compat_ids,
        vec![
            colin.public_id().as_uuid(),
            colin_band.public_id().as_uuid(),
            men_at_work.public_id().as_uuid()
        ]
    );

    // --- Acceptance Check 3: Inverse relationship discovery ("Men at Work" -> discovers Colin Hay & Greg Ham) ---
    let maw_ids = query::search_artist_ids_ranked(&pool, "Men at Work", 20, 0)
        .await
        .expect("inverse search");
    assert_eq!(maw_ids[0], men_at_work.public_id().as_uuid());
    assert!(maw_ids.contains(&colin.public_id().as_uuid()));
    assert!(maw_ids.contains(&greg_ham.public_id().as_uuid()));
    assert!(
        !maw_ids.contains(&colin_band.public_id().as_uuid()),
        "Colin Hay Band is 2 hops from Men at Work"
    );

    // --- Acceptance Check 4: Allowlisted alias match + non-allowlisted exclusion ---
    let alias_ids = query::search_artist_ids_ranked(&pool, "Colin J. Hay", 20, 0)
        .await
        .expect("alias search");
    assert_eq!(alias_ids[0], colin.public_id().as_uuid());
    assert!(alias_ids.contains(&men_at_work.public_id().as_uuid()));

    let blocked_alias_ids = query::search_artist_ids_ranked(&pool, "secret_internal_tag", 20, 0)
        .await
        .expect("internal alias search");
    assert!(
        blocked_alias_ids.is_empty(),
        "non-allowlisted alias scope must not match listener search"
    );

    // --- Acceptance Check 5: Protected relationship blocks merge (ADR-0063-C05) ---
    {
        let mut tx = pool.begin().await.expect("tx");
        let blocked = artist_relationships::transfer_relationships_on_merge(
            &mut tx,
            colin.id().raw(),
            men_at_work.id().raw(),
        )
        .await;
        assert!(
            blocked.is_err(),
            "verified relationship must block merging Colin Hay into Men at Work"
        );
        tx.rollback().await.expect("rollback");
    }

    // --- Acceptance Check 6: Genuine duplicate merge transfers & deduplicates relationships + evidence ---
    let _dup_rel = artist_relationships::create_relationship(
        &pool,
        &CreateRelationshipInput {
            source_artist_id: colin_dup.public_id(),
            target_artist_id: men_at_work.public_id(),
            relationship_type: RelationshipType::MemberOf,
            start: PartialDate {
                year: Some(1979),
                month: None,
                day: None,
            },
            end: PartialDate {
                year: Some(1986),
                month: None,
                day: None,
            },
            ended: true,
            verification_status: VerificationStatus::Unverified,
            notes: None,
            evidence_source_kind: EvidenceSourceKind::Phase1CandidateImport,
            evidence_source_ref: None,
            evidence_summary: "imported from duplicate".to_owned(),
            evidence_confidence: None,
        },
        "steven",
    )
    .await
    .expect("create dup rel");
    {
        let mut tx = pool.begin().await.expect("tx");
        let moved = artist_relationships::transfer_relationships_on_merge(
            &mut tx,
            colin_dup.id().raw(),
            colin.id().raw(),
        )
        .await
        .expect("genuine merge transfer");
        assert_eq!(moved, 1);
        tx.commit().await.expect("commit");
    }
    let colin_rels = artist_relationships::list_for_artist(&pool, colin.public_id(), false, true)
        .await
        .expect("list colin rels");
    let merged_maw = colin_rels
        .iter()
        .find(|r| r.public_id == rel_maw.public_id)
        .expect("surviving maw rel");
    assert_eq!(merged_maw.verification_status, "verified");
    assert_eq!(
        merged_maw.evidence.len(),
        2,
        "evidence from duplicate must be combined onto survivor"
    );

    // --- Acceptance Check 7: Deleting a relationship does not touch either Artist's releases ---
    artist_relationships::delete_relationship(&pool, rel_maw.public_id, "steven")
        .await
        .expect("delete rel");
    let colin_detail = query::artist_detail(&pool, colin.public_id().as_uuid())
        .await
        .expect("detail")
        .expect("colin exists");
    let maw_detail = query::artist_detail(&pool, men_at_work.public_id().as_uuid())
        .await
        .expect("detail")
        .expect("maw exists");
    assert_eq!(colin_detail.release_count, 1);
    assert_eq!(maw_detail.release_count, 1);

    // --- Acceptance Check 8: Deleting a related Artist cleans up its relationships cleanly ---
    let _ = deletion::delete_artist(&pool, greg_ham.public_id(), false, "steven")
        .await
        .expect("delete greg ham");
    let maw_rels_after =
        artist_relationships::list_for_artist(&pool, men_at_work.public_id(), false, false)
            .await
            .expect("maw rels after delete");
    assert_eq!(maw_rels_after.len(), 0);

    drop_db(pool, admin_url, &db_name).await;
}
