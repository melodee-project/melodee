//! Disposable-PostgreSQL Curation import, publication and score-generation tests.

use std::sync::atomic::{AtomicU64, Ordering};

use melodee_api::curations::import::{parse_delimited, parse_portable_json};
use melodee_api::store::curations::{
    CreatedImport, NewImport, PublishOutcome, archive_curation, create_import, export_portable,
    publish_import, restore_curation,
};
use melodee_api::{Database, StoreError};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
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
    assert!(rows.is_empty(), "curation tables must not contain bytea: {rows:?}");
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
        PublishOutcome::Unchanged { edition_public_id: existing, .. } => {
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
    let archived_state: String = sqlx::query_scalar("SELECT state FROM curation WHERE public_id = $1")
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
