//! Disposable-PostgreSQL Curation import, publication and score-generation tests.

use std::sync::atomic::{AtomicU64, Ordering};

use melodee_api::curations::import::{parse_delimited, parse_portable_json};
use melodee_api::store::curations::{
    CreatedImport, NewImport, PublishOutcome, archive_curation, create_import, export_portable,
    publish_import, restore_curation,
};
use melodee_api::{Database, StoreError};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::types::Uuid;
use sqlx::{AssertSqlSafe, PgPool};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run `make test-database`)",
        );
        let options: PgConnectOptions = base.parse().expect("PostgreSQL URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(base_name.starts_with("melodee_test"));
        let unique = format!(
            "{base_name}_{}_{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .expect("admin connection");
        let create = format!("CREATE DATABASE \"{unique}\"");
        sqlx::query(AssertSqlSafe(create))
            .execute(&admin)
            .await
            .expect("create isolated database");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&unique))
            .await
            .expect("isolated connection");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("apply migrations");
        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        let drop = format!("DROP DATABASE \"{}\" WITH (FORCE)", self.name);
        let _ = sqlx::query(AssertSqlSafe(drop)).execute(&self.admin).await;
        self.admin.close().await;
    }
}

fn envelope(edition_key: &str, second_rank: i32) -> String {
    format!(
        r#"{{
          "formatVersion": 1,
          "sourceKey": "editors",
          "sourceName": "Editors",
          "curationKey": "ranked-editorial",
          "editionKey": "{edition_key}",
          "title": "Editors' ranked choices",
          "classification": "editorial",
          "ordering": "ranked",
          "scoringSuggested": true,
          "entries": [
            {{"position":1,"rank":1,"artist":"North Window","release":"Paper Satellites","year":1980,"tier":null,"raw":"North Window — Paper Satellites (1980)"}},
            {{"position":2,"rank":{second_rank},"artist":"The Intervals","release":"Signal Fires","year":1980,"tier":null,"raw":"The Intervals — Signal Fires (1980)"}},
            {{"position":3,"rank":2,"artist":"Été Indien","release":"Lumière","year":1980,"tier":null,"raw":"Été Indien — Lumière (1980)"}}
          ]
        }}"#
    )
}

async fn import_envelope(db: &TestDb, text: &str) -> (CreatedImport, String) {
    let parsed = parse_portable_json(text.as_bytes()).expect("portable envelope");
    let metadata = parsed.metadata.expect("metadata");
    let created = create_import(
        &db.pool,
        NewImport {
            metadata: metadata.clone(),
            rows: parsed.rows.clone(),
            diagnostics: parsed.diagnostics.clone(),
            input_kind: "json".to_owned(),
            input_url: None,
            input_name: Some("test.melodee-curation.json".to_owned()),
            content_digest: None,
            requested_by: "test-admin".to_owned(),
        },
    )
    .await
    .expect("create import");
    (created, metadata.curation_key)
}

#[tokio::test]
async fn curation_schema_contains_no_binary_columns() {
    let db = TestDb::create().await;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name, data_type FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name LIKE 'curation%' \
           AND data_type = 'bytea'",
    )
    .fetch_all(&db.pool)
    .await
    .expect("query schema");
    assert!(
        rows.is_empty(),
        "curation tables must not contain bytea: {rows:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn portable_import_publishes_and_reimport_does_not_multiply_scores() {
    let db = TestDb::create().await;
    let text = envelope("1980", 2);
    let (created, _) = import_envelope(&db, &text).await;
    let outcome = publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish");
    let PublishOutcome::Published {
        curation_public_id,
        edition_public_id,
        generation_public_id: _,
    } = outcome
    else {
        panic!("first publication must publish");
    };

    let state: String = sqlx::query_scalar("SELECT state FROM curation WHERE public_id = $1")
        .bind(curation_public_id)
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "active");
    let active_generation: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_score_generation WHERE status = 'active'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("active generation count");
    assert_eq!(active_generation, 1);

    let contribution_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(score_micros), 0)::bigint FROM curation_contribution WHERE inclusion_state = 'scored'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("score sum");
    assert_eq!(contribution_total, 100_000_000 + 73_639_610 + 73_639_610);

    let (second, _) = import_envelope(&db, &text).await;
    let outcome = publish_import(&db.pool, second.public_id, second.revision, "test-admin")
        .await
        .expect("re-import");
    match outcome {
        PublishOutcome::Unchanged {
            edition_public_id: existing,
            ..
        } => {
            assert_eq!(existing, edition_public_id);
        }
        PublishOutcome::Published { .. } => panic!("identical content created a new edition"),
    }
    let edition_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_edition e JOIN curation c ON c.id = e.curation_id \
         WHERE c.public_id = $1",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("edition count");
    assert_eq!(edition_count, 1);
    let total_after: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(score_micros), 0)::bigint FROM curation_contribution",
    )
    .fetch_one(&db.pool)
    .await
    .expect("score sum after reimport");
    assert_eq!(total_after, contribution_total);
    db.cleanup().await;
}

#[tokio::test]
async fn new_edition_archive_restore_and_portable_export_preserve_history() {
    let db = TestDb::create().await;
    let (created, _) = import_envelope(&db, &envelope("1980", 2)).await;
    let PublishOutcome::Published {
        curation_public_id,
        edition_public_id: first_edition,
        ..
    } = publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish")
    else {
        panic!("expected publication");
    };

    let (changed, _) = import_envelope(&db, &envelope("1981", 1)).await;
    let outcome = publish_import(&db.pool, changed.public_id, changed.revision, "test-admin")
        .await
        .expect("publish changed edition");
    let PublishOutcome::Published {
        edition_public_id: second_edition,
        ..
    } = outcome
    else {
        panic!("changed edition must publish");
    };
    assert_ne!(first_edition, second_edition);

    let editions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_edition e JOIN curation c ON c.id = e.curation_id \
         WHERE c.public_id = $1",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("edition count");
    assert_eq!(editions, 2);

    let revision: i64 = sqlx::query_scalar("SELECT revision FROM curation WHERE public_id = $1")
        .bind(curation_public_id)
        .fetch_one(&db.pool)
        .await
        .expect("revision");
    archive_curation(&db.pool, curation_public_id, revision, "test-admin")
        .await
        .expect("archive");
    let archived_state: String =
        sqlx::query_scalar("SELECT state FROM curation WHERE public_id = $1")
            .bind(curation_public_id)
            .fetch_one(&db.pool)
            .await
            .expect("state");
    assert_eq!(archived_state, "archived");
    let archived_contributions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_contribution cc \
         JOIN curation c ON c.id = cc.curation_id \
         JOIN curation_score_generation g ON g.id = cc.generation_id \
         WHERE c.public_id = $1 AND g.status = 'active'",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("archived contributions");
    assert_eq!(archived_contributions, 0);

    let revision: i64 = sqlx::query_scalar("SELECT revision FROM curation WHERE public_id = $1")
        .bind(curation_public_id)
        .fetch_one(&db.pool)
        .await
        .expect("revision");
    restore_curation(&db.pool, curation_public_id, revision, "test-admin")
        .await
        .expect("restore");
    let restored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_contribution cc \
         JOIN curation c ON c.id = cc.curation_id \
         JOIN curation_score_generation g ON g.id = cc.generation_id \
         WHERE c.public_id = $1 AND g.status = 'active'",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("restored contributions");
    assert_eq!(restored, 3);

    let exported = export_portable(&db.pool, curation_public_id)
        .await
        .expect("export");
    assert_eq!(exported.format_version, 1);
    assert_eq!(exported.edition_key, "1981");
    assert_eq!(exported.entries.len(), 3);
    assert_eq!(exported.entries[1].rank, Some(1));
    db.cleanup().await;
}

#[tokio::test]
async fn invalid_rows_are_staged_but_cannot_be_published_until_repaired() {
    let db = TestDb::create().await;
    let csv = b"Position,Rank,Artist,Release,Year\n1,1,North Window,Paper Satellites,1980\n2,2,,Signal Fires,1980\n";
    let parsed = parse_delimited(csv, b',').expect("parse");

    // Supplying the metadata normally comes from the reviewed import form.
    let json = envelope("1981", 1);
    let metadata = parse_portable_json(json.as_bytes())
        .expect("metadata fixture")
        .metadata
        .expect("metadata");
    let created = create_import(
        &db.pool,
        NewImport {
            metadata,
            rows: parsed.rows,
            diagnostics: parsed.diagnostics,
            input_kind: "csv".to_owned(),
            input_url: None,
            input_name: Some("review.csv".to_owned()),
            content_digest: None,
            requested_by: "test-admin".to_owned(),
        },
    )
    .await
    .expect("create import");
    let outcome = publish_import(&db.pool, created.public_id, created.revision, "test-admin").await;
    assert!(matches!(outcome, Err(StoreError::InvalidInput(_))));
    let curation_count: i64 = sqlx::query_scalar("SELECT count(*) FROM curation")
        .fetch_one(&db.pool)
        .await
        .expect("curation count");
    assert_eq!(curation_count, 0);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn reconciliation_links_a_corroborated_release_and_fulfills_wanted() {
    use melodee_api::store::curation_collection::{reconcile, set_preference};
    use melodee_domain::public_id::{PublicId, kind};
    use melodee_domain::text::search_key;

    let db = TestDb::create().await;
    let (created, _) = import_envelope(&db, &envelope("1980", 2)).await;
    publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish");
    let reference_public_id: Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_reference r \
         WHERE r.title = 'Paper Satellites'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("reference");
    let state: String = sqlx::query_scalar(
        "SELECT o.state FROM curation_collection_observation o \
         JOIN curation_reference r ON r.id = o.reference_id WHERE r.public_id = $1",
    )
    .bind(reference_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("missing observation");
    assert_eq!(state, "missing");

    let armed = set_preference(
        &db.pool,
        reference_public_id,
        "wanted",
        Some("list order"),
        0,
        "test-admin",
    )
    .await
    .expect("wanted");
    assert_eq!(armed, 1);

    let artist_key = search_key("North Window")
        .expect("artist key")
        .as_str()
        .to_owned();
    let release_key = search_key("Paper Satellites")
        .expect("release key")
        .as_str()
        .to_owned();
    let artist_public = PublicId::<kind::Artist>::generate().as_uuid();
    let artist_id: i64 = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'group', 'North Window', $2) RETURNING id",
    )
    .bind(artist_public)
    .bind(&artist_key)
    .fetch_one(&db.pool)
    .await
    .expect("artist");
    let release_public = PublicId::<kind::Release>::generate().as_uuid();
    let release_id: i64 = sqlx::query_scalar(
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                              main_artist_id, original_year, year_precision) \
         VALUES ($1, 'Paper Satellites', $2, 'real', 'studio', $3, 1980, 'year') RETURNING id",
    )
    .bind(release_public)
    .bind(&release_key)
    .bind(artist_id)
    .fetch_one(&db.pool)
    .await
    .expect("release");
    let track_public = PublicId::<kind::Track>::generate().as_uuid();
    let track_id: i64 = sqlx::query_scalar(
        "INSERT INTO track (public_id, title, title_key) VALUES ($1, 'Track', 'track') RETURNING id",
    )
    .bind(track_public)
    .fetch_one(&db.pool)
    .await
    .expect("track");
    sqlx::query(
        "INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position) \
         VALUES ($1, $2, $3, 1, 1)",
    )
    .bind(PublicId::<kind::Membership>::generate().as_uuid())
    .bind(release_id)
    .bind(track_id)
    .execute(&db.pool)
    .await
    .expect("membership");

    let result = reconcile(&db.pool, "test-admin").await.expect("reconcile");
    assert!(result.linked_references >= 1);
    let state: String = sqlx::query_scalar(
        "SELECT o.state FROM curation_collection_observation o \
         JOIN curation_reference r ON r.id = o.reference_id WHERE r.public_id = $1",
    )
    .bind(reference_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("available observation");
    assert_eq!(state, "in_library");
    let preference: (String, Option<String>) = sqlx::query_as(
        "SELECT preference, fulfilled_at::text FROM curation_preference \
         JOIN curation_reference r ON r.id = curation_preference.reference_id \
         WHERE r.public_id = $1",
    )
    .bind(reference_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("preference");
    assert_eq!(preference.0, "neutral");
    assert!(preference.1.is_some());
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_fulfillment_event WHERE event_kind = 'wanted_fulfilled'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("wanted events");
    assert_eq!(event_count, 1);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn reference_merge_moves_targets_preferences_and_redirects_once() {
    use melodee_api::store::curation_collection::{merge_references, set_preference};

    let db = TestDb::create().await;
    let first = envelope("merge-a", 2).replace("Paper Satellites", "First Identity");
    let second = envelope("merge-b", 2).replace("Paper Satellites", "Second Identity");
    let (first_import, _) = import_envelope(&db, &first).await;
    publish_import(
        &db.pool,
        first_import.public_id,
        first_import.revision,
        "test-admin",
    )
    .await
    .expect("publish A");
    let (second_import, _) = import_envelope(&db, &second).await;
    publish_import(
        &db.pool,
        second_import.public_id,
        second_import.revision,
        "test-admin",
    )
    .await
    .expect("publish B");
    let target: (i64, Uuid, i64) = sqlx::query_as(
        "SELECT id, public_id, revision FROM curation_reference WHERE title = 'First Identity'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("A");
    let source: (i64, Uuid, i64) = sqlx::query_as(
        "SELECT id, public_id, revision FROM curation_reference WHERE title = 'Second Identity'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("B");
    set_preference(&db.pool, source.1, "wanted", None, 0, "test-admin")
        .await
        .expect("wanted B");
    let merged = merge_references(
        &db.pool,
        source.1,
        target.1,
        source.2,
        target.2,
        "test-admin",
        "same album",
    )
    .await
    .expect("merge");
    let source_state: (bool, i64) = sqlx::query_as(
        "SELECT retired_at IS NOT NULL, revision FROM curation_reference WHERE public_id = $1",
    )
    .bind(source.1)
    .fetch_one(&db.pool)
    .await
    .expect("source state");
    assert!(source_state.0);
    let redirects: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_reference_redirect WHERE from_reference_id = $1 AND to_reference_id = $2",
    )
    .bind(source.0)
    .bind(target.0)
    .fetch_one(&db.pool)
    .await
    .expect("redirects");
    assert_eq!(redirects, 1);
    let moved_targets: i64 =
        sqlx::query_scalar("SELECT count(*) FROM curation_entry_target WHERE reference_id = $1")
            .bind(target.0)
            .fetch_one(&db.pool)
            .await
            .expect("moved targets");
    assert!(moved_targets >= 2);
    let preference: String =
        sqlx::query_scalar("SELECT preference FROM curation_preference WHERE reference_id = $1")
            .bind(target.0)
            .fetch_one(&db.pool)
            .await
            .expect("moved preference");
    assert_eq!(preference, "wanted");

    melodee_api::store::curation_collection::split_merged_reference(
        &db.pool,
        merged.merge_id,
        "test-admin",
        "incorrect merge",
    )
    .await
    .expect("split merged reference");
    let redirects: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_reference_redirect WHERE from_reference_id = $1",
    )
    .bind(source.0)
    .fetch_one(&db.pool)
    .await
    .expect("redirects after split");
    assert_eq!(redirects, 0);
    let retired: bool =
        sqlx::query_scalar("SELECT retired_at IS NOT NULL FROM curation_reference WHERE id = $1")
            .bind(source.0)
            .fetch_one(&db.pool)
            .await
            .expect("source retirement");
    assert!(!retired);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn standalone_release_merge_repoints_a_curation_link_to_the_survivor() {
    use melodee_api::store::artist_merge::{ReleaseMergeRequest, merge_release_pair};
    use melodee_api::store::release_merge;
    use melodee_domain::public_id::{PublicId, kind};
    use melodee_domain::text::search_key;

    async fn release(pool: &PgPool, artist_id: i64, title: &str, suffix: &str) -> (Uuid, i64) {
        let public_id = PublicId::<kind::Release>::generate().as_uuid();
        let release_id: i64 = sqlx::query_scalar(
            "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                                  main_artist_id, original_year, year_precision) \
             VALUES ($1, $2, $3, 'real', 'studio', $4, 1980, 'year') RETURNING id",
        )
        .bind(public_id)
        .bind(title)
        .bind(search_key(title).expect("title key").as_str())
        .bind(artist_id)
        .fetch_one(pool)
        .await
        .expect("release");
        let track_public = PublicId::<kind::Track>::generate().as_uuid();
        let track_id: i64 = sqlx::query_scalar(
            "INSERT INTO track (public_id, title, title_key) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(track_public)
        .bind(format!("Track {suffix}"))
        .bind(format!("track {suffix}"))
        .fetch_one(pool)
        .await
        .expect("track");
        sqlx::query(
            "INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position) \
             VALUES ($1, $2, $3, 1, 1)",
        )
        .bind(PublicId::<kind::Membership>::generate().as_uuid())
        .bind(release_id)
        .bind(track_id)
        .execute(pool)
        .await
        .expect("membership");
        (public_id, release_id)
    }

    let db = TestDb::create().await;
    let artist_public = PublicId::<kind::Artist>::generate().as_uuid();
    let artist_id: i64 = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'group', 'North Window', $2) RETURNING id",
    )
    .bind(artist_public)
    .bind(search_key("North Window").expect("artist key").as_str())
    .fetch_one(&db.pool)
    .await
    .expect("artist");
    let (source_public, _source_id) =
        release(&db.pool, artist_id, "Paper Satellites", "source").await;
    let (target_public, _target_id) =
        release(&db.pool, artist_id, "Paper Satellites Deluxe", "target").await;

    let (created, _) = import_envelope(&db, &envelope("merge-release", 2)).await;
    publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish");
    let linked: Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_catalog_link l \
         JOIN curation_reference r ON r.id = l.reference_id \
         WHERE l.release_id = (SELECT id FROM release WHERE public_id = $1)",
    )
    .bind(source_public)
    .fetch_one(&db.pool)
    .await
    .expect("linked reference");
    let _ = linked;

    let fingerprint = release_merge::fingerprint(
        &db.pool,
        PublicId::<kind::Release>::from_uuid(source_public),
        PublicId::<kind::Release>::from_uuid(target_public),
    )
    .await
    .expect("fingerprint")
    .expect("live pair");
    merge_release_pair(
        &db.pool,
        &ReleaseMergeRequest {
            source: PublicId::<kind::Release>::from_uuid(source_public),
            target: PublicId::<kind::Release>::from_uuid(target_public),
            actor: "test-admin",
            reason: "same release",
            preview_fingerprint: &fingerprint,
        },
    )
    .await
    .expect("merge release");
    let survivor: Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_catalog_link l \
         JOIN curation_reference r ON r.id = l.reference_id \
         WHERE l.release_id = (SELECT id FROM release WHERE public_id = $1)",
    )
    .bind(target_public)
    .fetch_one(&db.pool)
    .await
    .expect("link repointed to survivor");
    let _ = survivor;
    let stale: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_catalog_link \
         WHERE release_id = (SELECT id FROM release WHERE public_id = $1)",
    )
    .bind(source_public)
    .fetch_one(&db.pool)
    .await
    .expect("stale links");
    assert_eq!(stale, 0);
    db.cleanup().await;
}

#[tokio::test]
async fn combined_entry_split_preserves_the_parent_rank() {
    use melodee_api::curations::import::PortableTarget;

    let db = TestDb::create().await;
    let (created, _) = import_envelope(&db, &envelope("split-entry", 2)).await;
    publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish");
    let entry: (Uuid, i32) = sqlx::query_as(
        "SELECT e.public_id, e.published_rank FROM curation_entry e          WHERE e.printed_release = 'Paper Satellites'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("entry");
    let revision: i64 = sqlx::query_scalar(
        "UPDATE curation_entry_target t SET review_state = 'combined_review', \
                revision = revision + 1 \
         FROM curation_entry e WHERE t.entry_id = e.id AND e.public_id = $1 \
         RETURNING t.revision",
    )
    .bind(entry.0)
    .fetch_one(&db.pool)
    .await
    .expect("mark combined");
    melodee_api::store::curation_collection::split_combined_entry(
        &db.pool,
        entry.0,
        revision,
        &[
            PortableTarget {
                artist: "North Window".to_owned(),
                release: "Paper Satellites".to_owned(),
                year: Some(1980),
                musicbrainz_release_group_id: None,
                musicbrainz_release_id: None,
                musicbrainz_artist_id: None,
            },
            PortableTarget {
                artist: "North Window".to_owned(),
                release: "Paper Satellites Bonus".to_owned(),
                year: Some(1981),
                musicbrainz_release_group_id: None,
                musicbrainz_release_id: None,
                musicbrainz_artist_id: None,
            },
        ],
        "test-admin",
        "one row names two albums",
    )
    .await
    .expect("split combined entry");
    let rank: i32 =
        sqlx::query_scalar("SELECT e.published_rank FROM curation_entry e WHERE e.public_id = $1")
            .bind(entry.0)
            .fetch_one(&db.pool)
            .await
            .expect("rank");
    assert_eq!(rank, entry.1);
    let targets: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_entry_target t          JOIN curation_entry e ON e.id = t.entry_id WHERE e.public_id = $1",
    )
    .bind(entry.0)
    .fetch_one(&db.pool)
    .await
    .expect("targets");
    assert_eq!(targets, 2);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn qualification_policy_preview_and_apply_change_collection_without_scores() {
    use melodee_api::store::curation_collection::{
        QualificationPolicy, preview_qualification_policy, set_qualification_policy,
    };
    use melodee_domain::public_id::{PublicId, kind};
    use melodee_domain::text::search_key;

    let db = TestDb::create().await;
    let (created, _) = import_envelope(&db, &envelope("policy", 2)).await;
    publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish");
    let reference: (i64, Uuid) = sqlx::query_as(
        "SELECT id, public_id FROM curation_reference WHERE title = 'Paper Satellites'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("reference");
    let artist_public = PublicId::<kind::Artist>::generate().as_uuid();
    let artist_id: i64 = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'group', 'North Window', $2) RETURNING id",
    )
    .bind(artist_public)
    .bind(search_key("North Window").expect("artist key").as_str())
    .fetch_one(&db.pool)
    .await
    .expect("artist");
    let release_id: i64 = sqlx::query_scalar(
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                              main_artist_id, original_year, year_precision) \
         VALUES ($1, 'Paper Satellites', $2, 'real', 'compilation', $3, 1980, 'year') RETURNING id",
    )
    .bind(PublicId::<kind::Release>::generate().as_uuid())
    .bind(
        search_key("Paper Satellites")
            .expect("release key")
            .as_str(),
    )
    .bind(artist_id)
    .fetch_one(&db.pool)
    .await
    .expect("release");
    let track_public = PublicId::<kind::Track>::generate().as_uuid();
    let track_id: i64 = sqlx::query_scalar(
        "INSERT INTO track (public_id, title, title_key) VALUES ($1, 'Track', 'track') RETURNING id",
    )
    .bind(track_public)
    .fetch_one(&db.pool)
    .await
    .expect("track");
    sqlx::query(
        "INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position) \
         VALUES ($1, $2, $3, 1, 1)",
    )
    .bind(PublicId::<kind::Membership>::generate().as_uuid())
    .bind(release_id)
    .bind(track_id)
    .execute(&db.pool)
    .await
    .expect("membership");
    melodee_api::store::curation_collection::reconcile(&db.pool, "test-admin")
        .await
        .expect("initial reconcile");
    let before: i64 = sqlx::query_scalar(
        "SELECT score_micros FROM curation_contribution \
         JOIN curation_score_generation g ON g.id = curation_contribution.generation_id \
         WHERE g.status = 'active' AND reference_id = $1 LIMIT 1",
    )
    .bind(reference.0)
    .fetch_one(&db.pool)
    .await
    .expect("score before policy");
    let policy = QualificationPolicy {
        allow_compilations: false,
        ..QualificationPolicy::default()
    };
    let preview = preview_qualification_policy(&db.pool, "instance", 0, &policy)
        .await
        .expect("preview policy");
    assert_eq!(preview.current.in_library, 1);
    assert_eq!(preview.proposed.unavailable, 1);
    assert!(preview.changed >= 1);
    set_qualification_policy(&db.pool, "instance", 0, &policy, 1, "test-admin")
        .await
        .expect("apply policy");
    let state: String = sqlx::query_scalar(
        "SELECT state FROM curation_collection_observation WHERE reference_id = $1",
    )
    .bind(reference.0)
    .fetch_one(&db.pool)
    .await
    .expect("policy state");
    assert_eq!(state, "unavailable");
    let after: i64 = sqlx::query_scalar(
        "SELECT score_micros FROM curation_contribution \
         JOIN curation_score_generation g ON g.id = curation_contribution.generation_id \
         WHERE g.status = 'active' AND reference_id = $1 LIMIT 1",
    )
    .bind(reference.0)
    .fetch_one(&db.pool)
    .await
    .expect("score after policy");
    assert_eq!(before, after);
    let _ = reference.1;
    db.cleanup().await;
}

#[tokio::test]
async fn curation_reconcile_requests_coalesce_and_the_handler_completes_one_job() {
    use melodee_api::job_handlers::LibraryHandlers;
    use melodee_api::jobs_runtime::run_once_kind;
    use melodee_api::store::curation_collection::enqueue_reconcile;
    use melodee_domain::jobs::JobKind;
    use melodee_domain::reporting::Timestamp;

    let db = TestDb::create().await;
    let (created, _) = import_envelope(&db, &envelope("coalesce", 2)).await;
    publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish");
    let first = enqueue_reconcile(&db.pool, "test-admin")
        .await
        .expect("first request");
    let second = enqueue_reconcile(&db.pool, "test-admin")
        .await
        .expect("second request");
    assert_eq!(first, second);
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job WHERE kind = 'curation_reconcile' \
         AND state IN ('queued', 'running')",
    )
    .fetch_one(&db.pool)
    .await
    .expect("queued jobs");
    assert_eq!(queued, 1);
    let watermark: i64 =
        sqlx::query_scalar("SELECT watermark FROM curation_reconcile_watermark WHERE id = 1")
            .fetch_one(&db.pool)
            .await
            .expect("watermark");
    assert_eq!(watermark, 2);
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("millis"),
    );
    let report = run_once_kind(
        &db.pool,
        "test-worker",
        &LibraryHandlers::new(),
        now,
        60_000,
        JobKind::CurationReconcile,
    )
    .await
    .expect("run curation reconciliation")
    .expect("a claimed job");
    assert_eq!(report.state, "succeeded");
    let processed: bool = sqlx::query_scalar(
        "SELECT processed_at IS NOT NULL FROM curation_reconcile_watermark WHERE id = 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("processed watermark");
    assert!(processed);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn url_import_job_fetches_and_extracts_ranked_html() {
    use melodee_api::curations::fetch::CurationFetchSettings;
    use melodee_api::curations::import::ImportMetadata;
    use melodee_api::job_handlers::LibraryHandlers;
    use melodee_api::jobs_runtime::run_once_kind;
    use melodee_api::store::curations::get_import;
    use melodee_api::store::jobs::enqueue_with_argument;
    use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
    use melodee_domain::reporting::Timestamp;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let address = listener.local_addr().expect("mock address");
    let body = include_str!("../../design/curations/examples/ranked.html");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buffer = [0_u8; 4096];
        let _ = socket.read(&mut buffer).await;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.expect("write");
    });
    let url = format!(
        "http://127.0.0.1:{}/digitaldreamdoor/best.html",
        address.port()
    );

    let db = TestDb::create().await;
    let metadata = ImportMetadata {
        source_key: String::new(),
        source_name: String::new(),
        curation_key: String::new(),
        edition_key: String::new(),
        title: String::new(),
        classification: String::new(),
        ordering: String::new(),
        scoring_suggested: false,
        curator: None,
        source_url: None,
        period: None,
        market: None,
        criteria: None,
        updated: None,
        published: None,
        genre: None,
        tags: Vec::new(),
        expected_size: None,
        weight_suggested: None,
        description: None,
        exclusions: Vec::new(),
        extensions: None,
    };
    let created = create_import(
        &db.pool,
        NewImport {
            metadata,
            rows: Vec::new(),
            diagnostics: Vec::new(),
            input_kind: "url".to_owned(),
            input_url: Some(url.clone()),
            input_name: None,
            content_digest: None,
            requested_by: "test-admin".to_owned(),
        },
    )
    .await
    .expect("create URL import");
    let job = JobId::generate();
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("millis"),
    );
    enqueue_with_argument(
        &db.pool,
        job,
        JobKind::CurationImport,
        0,
        &[ResourceClass::Cpu],
        now,
        &format!("{{\"importId\":\"{}\"}}", created.public_id),
    )
    .await
    .expect("enqueue import job");
    let fetch = CurationFetchSettings {
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..CurationFetchSettings::default()
    };
    let report = run_once_kind(
        &db.pool,
        "test-worker",
        &LibraryHandlers::new().with_curation_fetch(fetch),
        now,
        60_000,
        JobKind::CurationImport,
    )
    .await
    .expect("run import job")
    .expect("claimed import job");
    assert_eq!(report.state, "succeeded");
    let record = get_import(&db.pool, created.public_id)
        .await
        .expect("stored import");
    assert_eq!(record.status, "ready");
    assert_eq!(record.rows.len(), 3);
    assert_eq!(record.metadata.ordering, "ranked");
    assert_eq!(record.rows[0].source_rank, Some(1));
    assert_eq!(record.rows[1].source_rank, Some(2));
    assert_eq!(record.rows[2].source_rank, Some(2));
    assert_eq!(record.rows[0].printed_artist, "North Window");
    let curations: i64 = sqlx::query_scalar("SELECT count(*) FROM curation")
        .fetch_one(&db.pool)
        .await
        .expect("curation count");
    assert_eq!(curations, 0);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn scheduled_refresh_creates_review_draft_without_replacing_the_edition() {
    use melodee_api::curations::fetch::CurationFetchSettings;
    use melodee_api::job_handlers::LibraryHandlers;
    use melodee_api::jobs_runtime::run_once_kind;
    use melodee_api::store::jobs::enqueue;
    use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
    use melodee_domain::public_id::{PublicId, kind};
    use melodee_domain::reporting::Timestamp;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let address = listener.local_addr().expect("mock address");
    let body = include_str!("../../design/curations/examples/ranked.html");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buffer = [0_u8; 4096];
        let _ = socket.read(&mut buffer).await;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.expect("write");
    });
    let url = format!(
        "http://127.0.0.1:{}/digitaldreamdoor/refresh.html",
        address.port()
    );

    let db = TestDb::create().await;
    let (created, _) = import_envelope(&db, &envelope("refresh", 2)).await;
    let melodee_api::store::curations::PublishOutcome::Published {
        curation_public_id,
        edition_public_id,
        ..
    } = publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish")
    else {
        panic!("initial edition must publish");
    };
    let source_id: i64 = sqlx::query_scalar(
        "SELECT s.id FROM curation_source s JOIN curation c ON c.source_id = s.id \
         WHERE c.public_id = $1",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("source");
    let schedule_id: i64 = sqlx::query_scalar(
        "INSERT INTO job_schedule (public_id, kind, interval_ms, next_run_at, updated_by) \
         VALUES ($1, 'curation_refresh_check', 3600000, now(), 'test') RETURNING id",
    )
    .bind(PublicId::<kind::Job>::generate().as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("schedule");
    sqlx::query(
        "UPDATE curation_source SET canonical_origin = $2, refresh_schedule_id = $3, \
                trusted_refresh = FALSE, last_content_digest = 'old' WHERE id = $1",
    )
    .bind(source_id)
    .bind(&url)
    .bind(schedule_id)
    .execute(&db.pool)
    .await
    .expect("configure source");
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM curation_import_run")
        .fetch_one(&db.pool)
        .await
        .expect("imports before");
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("millis"),
    );
    let job = JobId::generate();
    enqueue(
        &db.pool,
        job,
        JobKind::CurationRefreshCheck,
        0,
        &[ResourceClass::Cpu],
        now,
    )
    .await
    .expect("enqueue refresh");
    let fetch = CurationFetchSettings {
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..CurationFetchSettings::default()
    };
    let report = run_once_kind(
        &db.pool,
        "test-worker",
        &LibraryHandlers::new().with_curation_fetch(fetch),
        now,
        60_000,
        JobKind::CurationRefreshCheck,
    )
    .await
    .expect("run refresh")
    .expect("claimed refresh");
    assert_eq!(report.state, "succeeded");
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM curation_import_run")
        .fetch_one(&db.pool)
        .await
        .expect("imports after");
    assert_eq!(after, before + 1);
    let active: Uuid = sqlx::query_scalar(
        "SELECT e.public_id FROM curation_edition e JOIN curation c ON c.id = e.curation_id \
         WHERE c.public_id = $1 AND c.active_edition_id = e.id",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("active edition");
    assert_eq!(active, edition_public_id);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn trusted_refresh_auto_publishes_within_threshold_and_notifies_once() {
    use melodee_api::curations::fetch::CurationFetchSettings;
    use melodee_api::job_handlers::LibraryHandlers;
    use melodee_api::jobs_runtime::run_once_kind;
    use melodee_api::store::jobs::enqueue;
    use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
    use melodee_domain::public_id::{PublicId, kind};
    use melodee_domain::reporting::Timestamp;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let address = listener.local_addr().expect("mock address");
    let body = include_str!("../../design/curations/examples/ranked.html");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buffer = [0_u8; 4096];
        let _ = socket.read(&mut buffer).await;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.expect("write");
    });
    let url = format!(
        "http://127.0.0.1:{}/digitaldreamdoor/trusted.html",
        address.port()
    );

    let db = TestDb::create().await;
    let (created, _) = import_envelope(&db, &envelope("trusted", 2)).await;
    let melodee_api::store::curations::PublishOutcome::Published {
        curation_public_id,
        edition_public_id: first_edition,
        ..
    } = publish_import(&db.pool, created.public_id, created.revision, "test-admin")
        .await
        .expect("publish")
    else {
        panic!("initial edition must publish");
    };
    let source_id: i64 = sqlx::query_scalar(
        "SELECT s.id FROM curation_source s JOIN curation c ON c.source_id = s.id \
         WHERE c.public_id = $1",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("source");
    let schedule_id: i64 = sqlx::query_scalar(
        "INSERT INTO job_schedule (public_id, kind, interval_ms, next_run_at, updated_by) \
         VALUES ($1, 'curation_refresh_check', 3600000, now(), 'test') RETURNING id",
    )
    .bind(PublicId::<kind::Job>::generate().as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("schedule");
    sqlx::query(
        "UPDATE curation_source SET canonical_origin = $2, refresh_schedule_id = $3, \
                trusted_refresh = TRUE, trusted_max_delta_pct = 10, \
                last_content_digest = 'old' WHERE id = $1",
    )
    .bind(source_id)
    .bind(&url)
    .bind(schedule_id)
    .execute(&db.pool)
    .await
    .expect("configure source");
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("millis"),
    );
    enqueue(
        &db.pool,
        JobId::generate(),
        JobKind::CurationRefreshCheck,
        0,
        &[ResourceClass::Cpu],
        now,
    )
    .await
    .expect("enqueue refresh");
    let fetch = CurationFetchSettings {
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..CurationFetchSettings::default()
    };
    let report = run_once_kind(
        &db.pool,
        "test-worker",
        &LibraryHandlers::new().with_curation_fetch(fetch),
        now,
        60_000,
        JobKind::CurationRefreshCheck,
    )
    .await
    .expect("run refresh")
    .expect("claimed refresh");
    assert_eq!(report.state, "succeeded");
    let active: Uuid = sqlx::query_scalar(
        "SELECT e.public_id FROM curation_edition e JOIN curation c ON c.id = e.curation_id \
         WHERE c.public_id = $1 AND c.active_edition_id = e.id",
    )
    .bind(curation_public_id)
    .fetch_one(&db.pool)
    .await
    .expect("active edition");
    assert_ne!(active, first_edition);
    let notifications: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notification_event WHERE event_kind = 'curation.refresh'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("notifications");
    assert_eq!(notifications, 1);
    db.cleanup().await;
}

async fn insert_test_curation_reference(
    pool: &sqlx::PgPool,
    artist: &str,
    artist_key: &str,
    title: &str,
    title_key: &str,
) -> Uuid {
    let public_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO curation_reference \
         (public_id, preferred_artist, artist_key, title, title_key, canonical_title_key) \
         VALUES ($1, $2, $3, $4, $5, $5)",
    )
    .bind(public_id)
    .bind(artist)
    .bind(artist_key)
    .bind(title)
    .bind(title_key)
    .execute(pool)
    .await
    .expect("curation reference");
    public_id
}

async fn seed_test_artist_and_release(pool: &sqlx::PgPool) -> (i64, i64, Uuid) {
    let artist_public = Uuid::now_v7();
    let artist_id: i64 = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'group', 'Queensryche', 'queensryche') RETURNING id",
    )
    .bind(artist_public)
    .fetch_one(pool)
    .await
    .expect("artist");
    let release_public = Uuid::now_v7();
    let release_id: i64 = sqlx::query_scalar(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, original_year) \
         VALUES ($1, 'Operation: Mindcrime', 'operation-mindcrime', 'real', 'studio', $2, 1988) \
         RETURNING id",
    )
    .bind(release_public)
    .bind(artist_id)
    .fetch_one(pool)
    .await
    .expect("release");
    (artist_id, release_id, release_public)
}

#[tokio::test]
async fn confirm_reference_candidate_adds_missing_artist_and_release_aliases() {
    use melodee_api::store::curation_collection::confirm_reference_candidate;

    let db = TestDb::create().await;
    let (artist_id, release_id, release_public) = seed_test_artist_and_release(&db.pool).await;

    let ref1_public = insert_test_curation_reference(
        &db.pool,
        "Queensrÿche (US)",
        "queensryche-us",
        "Operation Mindcrime (Remaster)",
        "operation-mindcrime-remaster",
    )
    .await;
    confirm_reference_candidate(&db.pool, ref1_public, release_public, "admin")
        .await
        .expect("confirm ref1");
    let artist_aliases: Vec<(String, String)> =
        sqlx::query_as("SELECT name, scope FROM artist_alias WHERE artist_id = $1 ORDER BY name")
            .bind(artist_id)
            .fetch_all(&db.pool)
            .await
            .expect("artist aliases");
    assert_eq!(
        artist_aliases,
        vec![("Queensrÿche (US)".to_owned(), "curation".to_owned())]
    );
    let release_aliases: Vec<(String, String)> =
        sqlx::query_as("SELECT name, scope FROM release_alias WHERE release_id = $1 ORDER BY name")
            .bind(release_id)
            .fetch_all(&db.pool)
            .await
            .expect("release aliases");
    assert_eq!(
        release_aliases,
        vec![(
            "Operation Mindcrime (Remaster)".to_owned(),
            "curation".to_owned()
        )]
    );
    db.cleanup().await;
}

#[tokio::test]
async fn confirm_reference_candidate_skips_existing_or_exact_aliases() {
    use melodee_api::store::curation_collection::confirm_reference_candidate;
    use melodee_domain::artist::ArtistAlias;
    use melodee_domain::ids::{ArtistId, ReleaseId};
    use melodee_domain::release::ReleaseAlias;

    let db = TestDb::create().await;
    let (artist_id, release_id, release_public) = seed_test_artist_and_release(&db.pool).await;

    let existing_artist_alias = ArtistAlias::new(
        ArtistId::new(artist_id).expect("artist id"),
        "Alt Band Name",
        "editorial",
    )
    .expect("alias");
    sqlx::query(
        "INSERT INTO artist_alias (artist_id, name, name_key, scope) VALUES ($1, $2, $3, $4)",
    )
    .bind(artist_id)
    .bind(existing_artist_alias.name().as_str())
    .bind(existing_artist_alias.name_key().as_str())
    .bind(existing_artist_alias.scope())
    .execute(&db.pool)
    .await
    .expect("insert editorial artist alias");
    let existing_release_alias = ReleaseAlias::new(
        ReleaseId::new(release_id).expect("release id"),
        "Alt Album Name",
        "editorial",
    )
    .expect("alias");
    sqlx::query(
        "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(release_id)
    .bind(existing_release_alias.name().as_str())
    .bind(existing_release_alias.name_key().as_str())
    .bind(existing_release_alias.scope())
    .execute(&db.pool)
    .await
    .expect("insert editorial release alias");

    for (artist, artist_key, title, title_key) in [
        (
            "Alt Band Name",
            "alt-band-name",
            "Alt Album Name",
            "alt-album-name",
        ),
        (
            "Queensryche",
            "queensryche",
            "Operation: Mindcrime",
            "operation-mindcrime",
        ),
    ] {
        let ref_public =
            insert_test_curation_reference(&db.pool, artist, artist_key, title, title_key).await;
        confirm_reference_candidate(&db.pool, ref_public, release_public, "admin")
            .await
            .expect("confirm ref");
    }

    let final_artist_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artist_alias WHERE artist_id = $1")
            .bind(artist_id)
            .fetch_one(&db.pool)
            .await
            .expect("artist alias count");
    let final_release_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_alias WHERE release_id = $1")
            .bind(release_id)
            .fetch_one(&db.pool)
            .await
            .expect("release alias count");
    assert_eq!(final_artist_count, 1);
    assert_eq!(final_release_count, 1);

    db.cleanup().await;
}

async fn seed_alias_match_artist(pool: &sqlx::PgPool, name: &str, key: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'group', $2, $3) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(name)
    .bind(key)
    .fetch_one(pool)
    .await
    .expect("artist")
}

async fn seed_alias_match_release(
    pool: &sqlx::PgPool,
    artist_id: i64,
    title: &str,
    title_key: &str,
    year: i16,
) -> (i64, Uuid) {
    let release_public = Uuid::now_v7();
    let release_id: i64 = sqlx::query_scalar(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, original_year) \
         VALUES ($1, $2, $3, 'real', 'studio', $4, $5) RETURNING id",
    )
    .bind(release_public)
    .bind(title)
    .bind(title_key)
    .bind(artist_id)
    .bind(year)
    .fetch_one(pool)
    .await
    .expect("release");
    (release_id, release_public)
}

async fn linked_release_public_id(pool: &sqlx::PgPool, reference_public_id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar(
        "SELECT r.public_id FROM curation_catalog_link l \
         JOIN curation_reference cr ON cr.id = l.reference_id \
         JOIN release r ON r.id = l.release_id WHERE cr.public_id = $1",
    )
    .bind(reference_public_id)
    .fetch_optional(pool)
    .await
    .expect("linked release")
}

#[tokio::test]
async fn reconciliation_auto_matches_via_artist_and_release_aliases() {
    use melodee_api::store::curation_collection::reconcile;

    let db = TestDb::create().await;
    let artist_id = seed_alias_match_artist(&db.pool, "Queensryche", "queensryche").await;
    let (release_id, release_public) = seed_alias_match_release(
        &db.pool,
        artist_id,
        "Operation: Mindcrime",
        "operation-mindcrime",
        1988,
    )
    .await;
    sqlx::query(
        "INSERT INTO artist_alias (artist_id, name, name_key, scope) VALUES ($1, 'Queensrÿche', 'queensryche-alt', 'curation')",
    )
    .bind(artist_id)
    .execute(&db.pool)
    .await
    .expect("artist alias");
    sqlx::query(
        "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
         VALUES ($1, $2, 'Operation Mindcrime (Deluxe)', 'operation-mindcrime-deluxe', 'curation')",
    )
    .bind(Uuid::now_v7())
    .bind(release_id)
    .execute(&db.pool)
    .await
    .expect("release alias");

    let mut should_link = Vec::new();
    for (artist, artist_key, title, title_key) in [
        (
            "Queensrÿche",
            "queensryche-alt",
            "Operation Mindcrime (Deluxe)",
            "operation-mindcrime-deluxe",
        ),
        (
            "Queensrÿche",
            "queensryche-alt",
            "Operation: Mindcrime",
            "operation-mindcrime",
        ),
        (
            "Queensryche",
            "queensryche",
            "Operation Mindcrime (Deluxe)",
            "operation-mindcrime-deluxe",
        ),
    ] {
        should_link.push(
            insert_test_curation_reference(&db.pool, artist, artist_key, title, title_key).await,
        );
    }

    // Ambiguous artist alias shared across two artists must NOT auto-link.
    let other_artist = seed_alias_match_artist(&db.pool, "Other Band", "other-band").await;
    for aid in [artist_id, other_artist] {
        sqlx::query(
            "INSERT INTO artist_alias (artist_id, name, name_key, scope) VALUES ($1, 'Shared Alias', 'shared-alias', 'curation')",
        )
        .bind(aid)
        .execute(&db.pool)
        .await
        .expect("shared artist alias");
    }
    let ambiguous_ref = insert_test_curation_reference(
        &db.pool,
        "Shared Alias",
        "shared-alias",
        "Operation: Mindcrime",
        "operation-mindcrime",
    )
    .await;
    sqlx::query("UPDATE curation_reference SET original_year = 1988")
        .execute(&db.pool)
        .await
        .expect("set year");

    reconcile(&db.pool, "test-admin").await.expect("reconcile");
    for reference_public_id in should_link {
        assert_eq!(
            linked_release_public_id(&db.pool, reference_public_id).await,
            Some(release_public)
        );
    }
    assert_eq!(
        linked_release_public_id(&db.pool, ambiguous_ref).await,
        None
    );

    db.cleanup().await;
}

#[tokio::test]
async fn reconciliation_auto_matches_yearless_reference_when_unambiguous() {
    use melodee_api::store::curation_collection::reconcile;

    let db = TestDb::create().await;

    let unique_artist_id =
        seed_alias_match_artist(&db.pool, "Unique Artist", "unique-artist").await;
    let (_, unique_release_public) = seed_alias_match_release(
        &db.pool,
        unique_artist_id,
        "Unique Album",
        "unique-album",
        1999,
    )
    .await;

    let dup_artist_id = seed_alias_match_artist(&db.pool, "Dup Artist", "dup-artist").await;
    seed_alias_match_release(
        &db.pool,
        dup_artist_id,
        "Shared Title",
        "shared-title",
        1995,
    )
    .await;
    seed_alias_match_release(
        &db.pool,
        dup_artist_id,
        "Shared Title",
        "shared-title",
        2005,
    )
    .await;

    let unique_ref = insert_test_curation_reference(
        &db.pool,
        "Unique Artist",
        "unique-artist",
        "Unique Album",
        "unique-album",
    )
    .await;
    let ambiguous_ref = insert_test_curation_reference(
        &db.pool,
        "Dup Artist",
        "dup-artist",
        "Shared Title",
        "shared-title",
    )
    .await;
    sqlx::query("UPDATE curation_reference SET original_year = NULL WHERE public_id = ANY($1)")
        .bind([unique_ref, ambiguous_ref])
        .execute(&db.pool)
        .await
        .expect("clear year");

    reconcile(&db.pool, "test-admin").await.expect("reconcile");

    assert_eq!(
        linked_release_public_id(&db.pool, unique_ref).await,
        Some(unique_release_public)
    );
    assert_eq!(
        linked_release_public_id(&db.pool, ambiguous_ref).await,
        None
    );

    db.cleanup().await;
}

#[tokio::test]
async fn reconciliation_auto_matches_across_mbid_fallback_edition_folding_and_typography() {
    use melodee_api::store::curation_collection::{reconcile, reference_candidates};

    let db = TestDb::create().await;

    let artist_id = seed_alias_match_artist(&db.pool, "Gun's & Roses", "gun's & roses").await;
    let (release_id, release_public) = seed_alias_match_release(
        &db.pool,
        artist_id,
        "Appetite for Destruction (Deluxe Edition)",
        "appetite for destruction (deluxe edition)",
        1987,
    )
    .await;
    sqlx::query(
        "INSERT INTO artist_alias (artist_id, name, name_key, scope) \
         VALUES ($1, 'Guns N’ Roses', 'guns n’ roses', 'curation')",
    )
    .bind(artist_id)
    .execute(&db.pool)
    .await
    .expect("artist alias");
    sqlx::query(
        "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
         VALUES ($1, $2, 'Appetite (Remastered)', 'appetite (remastered)', 'curation')",
    )
    .bind(Uuid::now_v7())
    .bind(release_id)
    .execute(&db.pool)
    .await
    .expect("release alias");

    // 1. MBID fallback + typographic apostrophe + edition folding + 1-year drift.
    let ref_mbid_fallback = insert_test_curation_reference(
        &db.pool,
        "Guns N' Roses",
        "guns n' roses",
        "Appetite for Destruction",
        "appetite for destruction",
    )
    .await;
    sqlx::query(
        "UPDATE curation_reference \
         SET mb_artist_id = $2, mb_release_group_id = $3, original_year = 1988 \
         WHERE public_id = $1",
    )
    .bind(ref_mbid_fallback)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&db.pool)
    .await
    .expect("set mbids and year");

    // 2. Release alias folded match ("appetite" matches alias "appetite (remastered)").
    let ref_alias_folded = insert_test_curation_reference(
        &db.pool,
        "Gun’s & Roses",
        "gun’s & roses",
        "Appetite",
        "appetite",
    )
    .await;
    sqlx::query("UPDATE curation_reference SET original_year = 1987 WHERE public_id = $1")
        .bind(ref_alias_folded)
        .execute(&db.pool)
        .await
        .expect("set year");

    // Candidate discovery should surface the release via alias/edition-folding before linking.
    let candidates = reference_candidates(&db.pool, ref_alias_folded)
        .await
        .expect("candidates");
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].release_id, release_public.to_string());
    assert_eq!(candidates[0].reason, "release_alias");

    reconcile(&db.pool, "test-admin").await.expect("reconcile");

    assert_eq!(
        linked_release_public_id(&db.pool, ref_mbid_fallback).await,
        Some(release_public)
    );
    assert_eq!(
        linked_release_public_id(&db.pool, ref_alias_folded).await,
        Some(release_public)
    );

    db.cleanup().await;
}

#[tokio::test]
async fn reconciliation_year_drift_links_single_release_and_skips_ambiguous() {
    use melodee_api::store::curation_collection::reconcile;

    let db = TestDb::create().await;

    let artist_id = seed_alias_match_artist(&db.pool, "Solo Year", "solo year").await;
    let (_, release_public) =
        seed_alias_match_release(&db.pool, artist_id, "Debut Album", "debut album", 1971).await;
    let ref_single = insert_test_curation_reference(
        &db.pool,
        "Solo Year",
        "solo year",
        "Debut Album",
        "debut album",
    )
    .await;

    let dup_artist_id = seed_alias_match_artist(&db.pool, "Multi Year", "multi year").await;
    seed_alias_match_release(
        &db.pool,
        dup_artist_id,
        "Greatest Hits",
        "greatest hits",
        1990,
    )
    .await;
    seed_alias_match_release(
        &db.pool,
        dup_artist_id,
        "Greatest Hits",
        "greatest hits",
        2000,
    )
    .await;
    let ref_ambig_year = insert_test_curation_reference(
        &db.pool,
        "Multi Year",
        "multi year",
        "Greatest Hits",
        "greatest hits",
    )
    .await;
    sqlx::query("UPDATE curation_reference SET original_year = 1972 WHERE public_id = $1")
        .bind(ref_single)
        .execute(&db.pool)
        .await
        .expect("set single drift year");
    sqlx::query("UPDATE curation_reference SET original_year = 1995 WHERE public_id = $1")
        .bind(ref_ambig_year)
        .execute(&db.pool)
        .await
        .expect("set ambiguous year");

    reconcile(&db.pool, "test-admin").await.expect("reconcile");

    assert_eq!(
        linked_release_public_id(&db.pool, ref_single).await,
        Some(release_public)
    );
    assert_eq!(
        linked_release_public_id(&db.pool, ref_ambig_year).await,
        None
    );

    db.cleanup().await;
}
