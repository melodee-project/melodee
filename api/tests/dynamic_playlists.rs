//! Disposable-database integration suite for dynamic playlists (DP-01–DP-05).
//!
//! Every identity, media fact and listener event is synthetic. The suite uses an
//! isolated database created from `MELODEE_TEST_DATABASE_URL` and drops it again.
#![allow(clippy::many_single_char_names)]

use std::sync::Arc;

use melodee_api::playlist::authorization::Actor;
use melodee_api::playlist::{
    definition as definition_service, evaluation as evaluation_service, import as import_service,
};
use melodee_api::store::playlists::{
    self as playlists_store, ManagementScope, ResultOrder, ResultPolicy, Visibility,
};
use melodee_api::store::{self, Database};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use tokio::sync::Barrier;

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable database \
             (run `scripts/dev-db.sh run --test dynamic_playlists`)",
        );
        let options: PgConnectOptions = base.parse().expect("database URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(
            base_name.starts_with("melodee_test"),
            "refusing database {base_name:?}"
        );
        let unique = format!(
            "{}_{}_{}",
            base_name,
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate().to_hyphenated()
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .expect("admin database");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin)
            .await
            .expect("create database");
        let pool = PgPoolOptions::new()
            .max_connections(12)
            .connect_with(options.database(&unique))
            .await
            .expect("test database");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("migrations");
        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        sqlx::query(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
            self.name
        )))
        .execute(&self.admin)
        .await
        .expect("drop database");
        self.admin.close().await;
    }
}

#[derive(Clone, Copy)]
struct Account {
    public: PublicId<kind::Account>,
    key: i64,
}

struct Fixture {
    a: Account,
    b: Account,
    c: Account,
    d: Account,
    e: Account,
    tracks: Vec<(i64, PublicId<kind::Track>)>,
}

fn now() -> Timestamp {
    Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    )
}

fn now_ms() -> i64 {
    i64::try_from(now().as_millis()).unwrap_or(i64::MAX)
}

async fn account(pool: &PgPool, name: &str) -> Account {
    let public = PublicId::<kind::Account>::generate();
    let (key,): (i64,) = sqlx::query_as(
        "INSERT INTO account (public_id, display_name) VALUES ($1, $2) RETURNING id",
    )
    .bind(public.as_uuid())
    .bind(name)
    .fetch_one(pool)
    .await
    .expect("account");
    Account { public, key }
}

async fn grant(pool: &PgPool, account: Account, capability: &str) {
    sqlx::query(
        "INSERT INTO account_capability (account_id, capability, granted_by) VALUES ($1, $2, 'test')",
    )
    .bind(account.key)
    .bind(capability)
    .execute(pool)
    .await
    .expect("capability");
}

async fn track(pool: &PgPool, title: &str) -> (i64, PublicId<kind::Track>) {
    let public = PublicId::<kind::Track>::generate();
    let (key,): (i64,) = sqlx::query_as(
        "INSERT INTO track (public_id, title, title_key) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(public.as_uuid())
    .bind(title)
    .bind(playlists_store::title_key(title))
    .fetch_one(pool)
    .await
    .expect("track");
    (key, public)
}

async fn favorite(pool: &PgPool, account: Account, track: i64) {
    sqlx::query("INSERT INTO track_favorite (account_id, track_id) VALUES ($1, $2)")
        .bind(account.key)
        .bind(track)
        .execute(pool)
        .await
        .expect("favorite");
}

async fn rating(pool: &PgPool, account: Account, track: i64, value: i16) {
    sqlx::query("INSERT INTO track_rating (account_id, track_id, rating) VALUES ($1, $2, $3)")
        .bind(account.key)
        .bind(track)
        .bind(value)
        .execute(pool)
        .await
        .expect("rating");
}

async fn play(pool: &PgPool, account: Account, track: i64, count: i32, qualification: &str) {
    for index in 0..count {
        sqlx::query(
            "INSERT INTO listening_event \
             (public_id, listener_namespace, listener_id, event_namespace, event_value, \
              track_id, occurred_at, played_ms, playback_source, completion_status, \
              qualification, policy_revision) \
             VALUES ($1, 'account', $2, 'test', $3, $4, now(), 1000, 'native_api', \
                     'completed', $5, 1)",
        )
        .bind(PublicId::<kind::ListeningEvent>::generate().as_uuid())
        .bind(account.public.to_hyphenated())
        .bind(format!(
            "{}-{index}",
            PublicId::<kind::Track>::generate().to_hyphenated()
        ))
        .bind(track)
        .bind(qualification)
        .execute(pool)
        .await
        .expect("listening event");
    }
}

async fn seed(pool: &PgPool) -> Fixture {
    let a = account(pool, "A").await;
    let b = account(pool, "B").await;
    let c = account(pool, "C").await;
    let d = account(pool, "D").await;
    let e = account(pool, "E").await;
    grant(pool, c, "admin_catalog").await;
    grant(pool, d, "admin_catalog").await;
    let mut tracks = Vec::new();
    for title in [
        "T1 — Fjörd “One”",
        "T2 – Second",
        "T3 — Third",
        "T4 – Fourth",
        "T5 — Christmas",
        "T6 – Unavailable",
    ] {
        tracks.push(track(pool, title).await);
    }
    favorite(pool, a, tracks[0].0).await;
    favorite(pool, a, tracks[2].0).await;
    favorite(pool, b, tracks[1].0).await;
    rating(pool, a, tracks[0].0, 5).await;
    rating(pool, a, tracks[1].0, 2).await;
    rating(pool, b, tracks[1].0, 4).await;
    rating(pool, b, tracks[3].0, 5).await;
    play(pool, a, tracks[0].0, 3, "qualified").await;
    play(pool, a, tracks[1].0, 1, "qualified").await;
    play(pool, a, tracks[2].0, 2, "qualified").await;
    play(pool, b, tracks[3].0, 7, "qualified").await;
    play(pool, a, tracks[5].0, 1, "not_qualified").await;
    sqlx::query(
        "INSERT INTO historical_play_summary \
         (account_id, track_id, source_namespace, source_instance, play_count, played_ms) \
         VALUES ($1, $2, 'legacy-csharp', 'fixture', 999, 999000)",
    )
    .bind(a.key)
    .bind(tracks[3].0)
    .execute(pool)
    .await
    .expect("historical summary");
    sqlx::query(
        "INSERT INTO track_genre (track_id, genre_id) \
         SELECT $1, id FROM genre WHERE name = 'Christmas'",
    )
    .bind(tracks[4].0)
    .execute(pool)
    .await
    .expect("track genre");
    Fixture {
        a,
        b,
        c,
        d,
        e,
        tracks,
    }
}

fn actor(account: Account, admin: bool) -> Actor {
    Actor {
        account: account.public,
        account_key: account.key,
        admin_catalog: admin,
        scopes: None,
    }
}

fn definition_input(
    title: &str,
    query: &str,
    order: ResultOrder,
    max: i32,
) -> import_service::ParsedImport {
    import_service::ParsedImport {
        source: import_service::ImportSource {
            namespace: "test".to_owned(),
            instance: "fixture".to_owned(),
            reference: PublicId::<kind::Playlist>::generate().to_hyphenated(),
        },
        definition: definition_service::DefinitionInput {
            title: title.to_owned(),
            description: Some("synthetic".to_owned()),
            visibility: Visibility::Public,
            mql_version: "mql/1".to_owned(),
            mql_query: query.to_owned(),
            result_policy: ResultPolicy {
                order,
                max_tracks: max,
            },
        },
        is_active: true,
        warnings: Vec::new(),
        acknowledgements: Vec::new(),
    }
}

async fn create_personal(
    pool: &PgPool,
    account: Account,
    title: &str,
    query: &str,
    order: ResultOrder,
    max: i32,
) -> PublicId<kind::Playlist> {
    let parsed = definition_input(title, query, order, max);
    definition_service::create(
        pool,
        &actor(account, false),
        now(),
        ManagementScope::Personal,
        &parsed.definition,
        true,
    )
    .await
    .expect("create definition")
    .public_id
}

fn items_set(page: &evaluation_service::EvaluationPage) -> Vec<PublicId<kind::Track>> {
    let mut values: Vec<_> = page.items.iter().map(|item| item.track).collect();
    values.sort_by_key(|id| id.to_hyphenated());
    values
}

#[tokio::test]
async fn migration_lifecycle_authority_and_one_winner_concurrency() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let created = definition_service::create(
        &db.pool,
        &actor(fixture.c, true),
        now(),
        ManagementScope::Catalog,
        &definition_input(
            "Catalog template",
            "preference.favorite = true",
            ResultOrder::Random,
            100,
        )
        .definition,
        false,
    )
    .await
    .expect("catalog create");
    assert_eq!(created.management_scope, ManagementScope::Catalog);
    assert!(!created.is_active);
    // Another catalog administrator can maintain it; an ordinary listener cannot.
    let reader = definition_service::read(&db.pool, &actor(fixture.d, true), created.public_id)
        .await
        .expect("admin read");
    assert!(reader.permissions.can_edit);
    assert!(
        definition_service::read(&db.pool, &actor(fixture.a, false), created.public_id)
            .await
            .is_err()
    );
    // Inactive saved evaluation is refused.
    let error = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.d, true),
        now_ms(),
        created.public_id,
        created.revision,
        None,
        None,
        None,
    )
    .await
    .expect_err("inactive");
    assert!(matches!(error, evaluation_service::SessionError::Inactive));
    // Exactly one of two same-revision activations wins.
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let pool = db.pool.clone();
        let barrier = barrier.clone();
        let playlist = created.public_id;
        handles.push(tokio::spawn(async move {
            let actor = Actor {
                account: fixture.d.public,
                account_key: fixture.d.key,
                admin_catalog: true,
                scopes: None,
            };
            barrier.wait().await;
            definition_service::set_active(&pool, &actor, now(), playlist, 1, true).await
        }));
    }
    let mut winners = 0;
    let mut conflicts = 0;
    for handle in handles {
        match handle.await.expect("join") {
            Ok(_) => winners += 1,
            Err(definition_service::DefinitionError::RevisionConflict) => conflicts += 1,
            Err(other) => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!((winners, conflicts), (1, 1));
    let resolved = definition_service::read(&db.pool, &actor(fixture.d, true), created.public_id)
        .await
        .expect("read");
    assert!(resolved.summary.is_active);
    assert_eq!(resolved.summary.revision, 2);
    // Retired definitions cannot be reactivated.
    definition_service::retire(
        &db.pool,
        &actor(fixture.d, true),
        now(),
        created.public_id,
        resolved.summary.revision,
    )
    .await
    .expect("retire");
    assert!(
        definition_service::read(&db.pool, &actor(fixture.d, true), created.public_id)
            .await
            .is_err()
    );
    db.cleanup().await;
}

#[tokio::test]
async fn personal_favorites_are_evaluated_for_the_requesting_listener_and_page_stably() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "My favorites",
        "preference.favorite = true",
        ResultOrder::Random,
        100,
    )
    .await;
    let opened = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        Some(2),
        None,
    )
    .await
    .expect("A evaluation");
    assert_eq!(items_set(&opened.items_set_page()), {
        let mut values = vec![fixture.tracks[0].1, fixture.tracks[2].1];
        values.sort_by_key(|id| id.to_hyphenated());
        values
    });
    let b = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.b, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("B evaluation");
    assert_eq!(b.items.len(), 1);
    assert_eq!(b.items[0].track, fixture.tracks[1].1);
    let e = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.e, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("E evaluation");
    assert_eq!(e.items.len(), 0);
    assert_eq!(e.header.result_count, Some(0));
    // Stable page traversal with mixed sizes.
    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let size = if cursor.is_some() { 1 } else { 2 };
        let page = evaluation_service::read_page(
            &db.pool,
            &actor(fixture.a, false),
            now_ms(),
            opened.header.public_id,
            Some(size),
            cursor.as_deref(),
        )
        .await
        .expect("page");
        seen.extend(page.items.iter().map(|item| item.ordinal));
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen, vec![1, 2]);
    db.cleanup().await;
}

#[tokio::test]
async fn community_consent_membership_and_revocation_invalidation() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Community rated",
        "community.has_rating = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let empty = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.e, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("no consent");
    assert_eq!(empty.items.len(), 0);
    store::community_sharing::set(&db.pool, fixture.a.public.as_uuid(), true, 0, now())
        .await
        .expect("A consent");
    let only_a = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.e, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("A only");
    assert_eq!(
        items_set(&only_a.items_set_page()),
        vec![fixture.tracks[0].1, fixture.tracks[1].1,]
    );
    let session = only_a.header.public_id;
    store::community_sharing::set(&db.pool, fixture.b.public.as_uuid(), true, 0, now())
        .await
        .expect("B consent");
    let both = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.e, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("both");
    let mut expected = vec![
        fixture.tracks[0].1,
        fixture.tracks[1].1,
        fixture.tracks[3].1,
    ];
    expected.sort_by_key(|id| id.to_hyphenated());
    assert_eq!(items_set(&both.items_set_page()), expected);
    // Withdrawing consent invalidates the older community session on its next read.
    store::community_sharing::set(&db.pool, fixture.a.public.as_uuid(), false, 1, now())
        .await
        .expect("withdraw");
    let error = evaluation_service::read_page(
        &db.pool,
        &actor(fixture.e, false),
        now_ms(),
        session,
        None,
        None,
    )
    .await
    .expect_err("privacy changed");
    assert!(matches!(
        error,
        evaluation_service::SessionError::PrivacyChanged
    ));
    let new = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.e, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("after withdrawal");
    assert_eq!(
        items_set(&new.items_set_page()),
        vec![fixture.tracks[1].1, fixture.tracks[3].1,]
    );
    db.cleanup().await;
}

#[tokio::test]
async fn cap_one_hundred_across_four_pages_with_more_matches_and_top_played_order() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    for index in 0..250 {
        let (key, _) = track(&db.pool, &format!("Generated {index:03}")).await;
        favorite(&db.pool, fixture.a, key).await;
    }
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Capped favorites",
        "preference.favorite = true",
        ResultOrder::Random,
        100,
    )
    .await;
    let opened = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("cap");
    assert_eq!(opened.header.result_count, Some(100));
    assert_eq!(opened.header.has_more_matches, Some(true));
    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let page = evaluation_service::read_page(
            &db.pool,
            &actor(fixture.a, false),
            now_ms(),
            opened.header.public_id,
            Some(25),
            cursor.as_deref(),
        )
        .await
        .expect("page");
        seen.extend(page.items.iter().map(|item| item.track.to_hyphenated()));
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen.len(), 100);
    let unique: std::collections::HashSet<_> = seen.iter().collect();
    assert_eq!(unique.len(), 100);
    // Top played uses only qualified current-account events and excludes the imported summary.
    let top = create_personal(
        &db.pool,
        fixture.a,
        "Top played",
        "history.play_count > 0",
        ResultOrder::PlayCountDesc,
        100,
    )
    .await;
    let top_page = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        top,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("top");
    let ordered: Vec<_> = top_page.items.iter().map(|item| item.track).collect();
    assert_eq!(
        ordered,
        vec![
            fixture.tracks[0].1,
            fixture.tracks[2].1,
            fixture.tracks[1].1,
        ]
    );
    db.cleanup().await;
}

trait ItemsSetPage {
    fn items_set_page(&self) -> evaluation_service::EvaluationPage;
}

impl ItemsSetPage for evaluation_service::OpenedEvaluation {
    fn items_set_page(&self) -> evaluation_service::EvaluationPage {
        evaluation_service::EvaluationPage {
            header: self.header.clone(),
            items: self.items.clone(),
            next_cursor: self.next_cursor.clone(),
        }
    }
}

#[tokio::test]
async fn expiry_and_quota_bounds_are_enforced_and_reclaimed() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Quota",
        "preference.favorite = true",
        ResultOrder::Random,
        100,
    )
    .await;
    let mut sessions = Vec::new();
    for _ in 0..5 {
        let opened = evaluation_service::begin_saved(
            &db.pool,
            &actor(fixture.a, false),
            now_ms(),
            playlist,
            1,
            None,
            Some(25),
            None,
        )
        .await
        .expect("live session");
        sessions.push(opened.header.public_id);
    }
    let sixth = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect_err("quota");
    assert!(matches!(sixth, evaluation_service::SessionError::Quota));
    // Expiry is a fixed instant, not sliding; a stale session is inaccessible.
    sqlx::query(
        "UPDATE playlist_evaluation SET created_at = now() - interval '20 minutes', \
                expires_at = now() - interval '1 second' WHERE public_id = $1",
    )
    .bind(sessions[0].as_uuid())
    .execute(&db.pool)
    .await
    .expect("expire");
    let error = evaluation_service::read_page(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        sessions[0],
        None,
        None,
    )
    .await
    .expect_err("expired");
    assert!(matches!(error, evaluation_service::SessionError::Expired));
    let removed = store::playlist_evaluations::cleanup(&db.pool, now_ms(), 20)
        .await
        .expect("cleanup");
    assert_eq!(removed, 1);
    evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("capacity reclaimed");
    db.cleanup().await;
}

#[tokio::test]
async fn canonical_merge_invalidates_a_frozen_evaluation_and_fresh_identity_deduplicates() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Merge",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let opened = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("session");
    assert_eq!(opened.items.len(), 2);
    store::correction::merge_tracks(
        &db.pool,
        fixture.tracks[0].1,
        fixture.tracks[2].1,
        "test",
        "synthetic merge",
    )
    .await
    .expect("merge");
    let error = evaluation_service::read_page(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        opened.header.public_id,
        None,
        None,
    )
    .await
    .expect_err("catalog changed");
    assert!(matches!(
        error,
        evaluation_service::SessionError::CatalogChanged
    ));
    let fresh = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("fresh");
    assert_eq!(fresh.items.len(), 1);
    assert_eq!(fresh.items[0].track, fixture.tracks[2].1);
    db.cleanup().await;
}

fn submission(name: &str, mode: Option<&str>) -> import_service::ImportSubmission {
    let text = match name {
        "starred" => include_str!("fixtures/dynamic_playlists/users-starred-songs.json"),
        "rated-community" => include_str!("fixtures/dynamic_playlists/rated-songs.json"),
        _ => panic!("unknown fixture"),
    };
    import_service::ImportSubmission {
        document: serde_json::from_str(text).expect("json"),
        mode: mode.map(str::to_owned),
        target_playlist_id: None,
        revision: None,
        source_override: Some(import_service::SourceOverride {
            namespace: "legacy-csharp".to_owned(),
            instance: "dynamic-playlist-example-fixture".to_owned(),
        }),
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn import_preview_apply_replay_noop_conflict_and_acknowledgement() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let first = import_service::preview(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        &submission("starred", None),
        now(),
    )
    .await
    .expect("preview");
    assert_eq!(first.decision, "create");
    assert!(first.can_apply);
    let plan = PublicId::<kind::Operation>::from_uuid(first.plan_id.expect("plan"));
    let acknowledgements: Vec<String> = first
        .acknowledgements
        .iter()
        .map(|code| (*code).to_owned())
        .collect();
    let (playlist, revision) = import_service::apply(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        plan,
        &acknowledgements,
        "apply-key-1",
        now(),
    )
    .await
    .expect("apply");
    assert_eq!(revision, 1);
    let resolved = definition_service::read(&db.pool, &actor(fixture.a, false), playlist)
        .await
        .expect("definition");
    assert_eq!(resolved.summary.title, "Your Favorite Tracks");
    assert_eq!(
        resolved.summary.result_policy.expect("policy").max_tracks,
        100
    );
    // Replaying the plan is one effect.
    let replay = import_service::apply(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        plan,
        &acknowledgements,
        "apply-key-1",
        now(),
    )
    .await
    .expect("replay");
    assert_eq!(replay, (playlist, 1));
    // Identical mapped content is a noop rather than a second identity.
    let again = import_service::preview(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        &submission("starred", None),
        now(),
    )
    .await
    .expect("noop preview");
    assert_eq!(again.decision, "noop");
    assert!(!again.can_apply);
    // Changed mapped content is a conflict; explicit copy creates a new identity.
    let mut changed = submission("starred", None);
    changed.document["comment"] = serde_json::Value::String("changed content".to_owned());
    let conflict = import_service::preview(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        &changed,
        now(),
    )
    .await
    .expect("conflict preview");
    assert_eq!(conflict.decision, "conflict");
    assert!(!conflict.can_apply);
    let copy = import_service::preview(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        &submission("starred", Some("copy")),
        now(),
    )
    .await
    .expect("copy preview");
    assert_eq!(copy.decision, "copy");
    assert!(copy.can_apply);
    // Community conversion requires explicit acknowledgements before apply.
    let community = import_service::preview(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        &submission("rated-community", None),
        now(),
    )
    .await
    .expect("community preview");
    assert!(
        community
            .acknowledgements
            .contains(&"community_ratings_opt_in_only")
    );
    let missing = import_service::apply(
        &db.pool,
        &actor(fixture.a, false),
        ManagementScope::Personal,
        PublicId::<kind::Operation>::from_uuid(community.plan_id.expect("plan")),
        &Vec::<String>::new(),
        "apply-key-2",
        now(),
    )
    .await
    .expect_err("acknowledgement required");
    assert!(matches!(
        missing,
        import_service::ImportError::AcknowledgementRequired
    ));
    db.cleanup().await;
}

#[tokio::test]
async fn metadata_list_does_not_allocate_evaluations_and_snapshot_is_complete() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    for index in 0..250 {
        let (key, _) = track(&db.pool, &format!("Snapshot {index:03}")).await;
        favorite(&db.pool, fixture.a, key).await;
    }
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Snapshot cap",
        "preference.favorite = true",
        ResultOrder::Random,
        100,
    )
    .await;
    let filter = melodee_api::store::playlists::DefinitionFilter {
        view: melodee_api::store::playlists::DefinitionView::Mine,
        q: None,
        active: None,
        visibility: None,
        result_order: None,
        sort: melodee_api::store::playlists::DefinitionSort::TitleAsc,
        after_title_key: None,
        after_updated_ms: None,
        after_public_id: None,
        limit: 25,
    };
    definition_service::list(&db.pool, &actor(fixture.a, false), &filter)
        .await
        .expect("list");
    let (count,): (i64,) = sqlx::query_as("SELECT count(*)::bigint FROM playlist_evaluation")
        .fetch_one(&db.pool)
        .await
        .expect("count");
    assert_eq!(count, 0, "listing must not execute or allocate evaluations");
    let opened = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        Some(25),
        None,
    )
    .await
    .expect("page");
    assert_eq!(opened.items.len(), 25);
    let snapshot = evaluation_service::snapshot(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        opened.header.public_id,
    )
    .await
    .expect("snapshot");
    assert_eq!(snapshot.items.len(), 100);
    let first: Vec<_> = snapshot.items.iter().map(|item| item.ordinal).collect();
    assert_eq!(first, (1..=100).collect::<Vec<_>>());
    // Definition export requires a policy and preserves the source identity.
    let resolved = definition_service::read(&db.pool, &actor(fixture.a, false), playlist)
        .await
        .expect("read");
    let document = melodee_api::playlist::export::definition_document(&resolved.summary, "fixture")
        .expect("definition document");
    assert_eq!(document.schema, "melodee-dynamic-playlist/1");
    assert_eq!(document.result_policy.max_tracks, 100);
    assert_eq!(document.mql_query, "preference.favorite = true");
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn automatic_exclusions_apply_before_cap_and_unavailable_occurrences_are_preserved() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    // A dislikes T3 and excludes the Christmas genre; explicit mode ignores both.
    sqlx::query("INSERT INTO track_dislike (account_id, track_id) VALUES ($1, $2)")
        .bind(fixture.a.key)
        .bind(fixture.tracks[2].0)
        .execute(&db.pool)
        .await
        .expect("dislike");
    sqlx::query(
        "INSERT INTO account_genre_exclusion (account_id, genre_id) \
         SELECT $1, id FROM genre WHERE name = 'Christmas'",
    )
    .bind(fixture.a.key)
    .execute(&db.pool)
    .await
    .expect("genre exclusion");
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "All titles",
        "track.title contains 'T'",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let explicit = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        Some("explicit"),
        None,
        None,
    )
    .await
    .expect("explicit");
    assert!(
        explicit
            .items
            .iter()
            .any(|item| item.track == fixture.tracks[2].1)
    );
    assert!(
        explicit
            .items
            .iter()
            .any(|item| item.track == fixture.tracks[4].1)
    );
    let automatic = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        Some("automatic"),
        None,
        None,
    )
    .await
    .expect("automatic");
    assert!(
        !automatic
            .items
            .iter()
            .any(|item| item.track == fixture.tracks[2].1)
    );
    assert!(
        !automatic
            .items
            .iter()
            .any(|item| item.track == fixture.tracks[4].1)
    );
    // Disabling autoplay makes automatic mode fail explicitly, not silently empty.
    sqlx::query(
        "INSERT INTO account_listener_preference (account_id, autoplay_enabled) \
         VALUES ($1, false) ON CONFLICT (account_id) DO UPDATE SET autoplay_enabled = false",
    )
    .bind(fixture.a.key)
    .execute(&db.pool)
    .await
    .expect("preference");
    let disabled = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        Some("automatic"),
        None,
        None,
    )
    .await
    .expect_err("autoplay disabled");
    assert!(matches!(
        disabled,
        evaluation_service::SessionError::AutoplayDisabled
    ));
    // T6 has no playable media; the frozen occurrence stays with available=false.
    let unavailable = explicit
        .items
        .iter()
        .find(|item| item.track == fixture.tracks[5].1)
        .expect("T6 selected");
    assert!(!unavailable.available);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn protocol_compat_reuses_requester_membership_and_bounds_list_summaries() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Protocol favorites",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    // A and B see their own private favorite membership through one shared service.
    let a = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        "explicit",
        true,
    )
    .await
    .expect("A compat")
    .expect("dynamic");
    assert_eq!(a.items.len(), 2);
    assert!(a.items.iter().any(|item| item.track == fixture.tracks[0].1));
    assert!(a.items.iter().any(|item| item.track == fixture.tracks[2].1));
    // The same account/source/mode reuses the frozen sequence.
    let again = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        "explicit",
        true,
    )
    .await
    .expect("reuse")
    .expect("dynamic");
    assert_eq!(again.header.public_id, a.header.public_id);
    let b = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.b, false),
        now_ms(),
        playlist,
        "explicit",
        true,
    )
    .await
    .expect("B compat")
    .expect("dynamic");
    assert_eq!(b.items.len(), 1);
    assert_eq!(b.items[0].track, fixture.tracks[1].1);
    // A nonzero continuation after expiry must require a restart, not a new shuffle.
    sqlx::query(
        "UPDATE playlist_evaluation SET created_at = now() - interval '20 minutes', \
                expires_at = now() - interval '1 second' WHERE public_id = $1",
    )
    .bind(a.header.public_id.as_uuid())
    .execute(&db.pool)
    .await
    .expect("expire");
    let stale = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        "explicit",
        false,
    )
    .await
    .expect_err("restart required");
    assert!(matches!(
        stale,
        evaluation_service::SessionError::Expired
            | evaluation_service::SessionError::DefinitionChanged
    ));
    // Dynamic membership cannot be mutated through the stored-entry path.
    let mutation = playlists_store::add_entry(
        &db.pool,
        fixture.a.public.as_uuid(),
        now(),
        playlist,
        a.summary.revision,
        fixture.tracks[1].1,
        None,
        None,
        None,
    )
    .await
    .expect_err("dynamic mutation rejected");
    assert!(matches!(mutation, store::StoreError::InvalidState { .. }));
    // One batched summary query returns capped counts for several definitions.
    let duplicate = create_personal(
        &db.pool,
        fixture.a,
        "Protocol favorites duplicate",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let distinct = create_personal(
        &db.pool,
        fixture.a,
        "Protocol rated",
        "preference.rating > 0",
        ResultOrder::RatingDesc,
        100,
    )
    .await;
    let targets: Vec<_> = [playlist, duplicate, distinct]
        .iter()
        .map(|playlist| {
            let program = parse_program("preference.favorite = true");
            (
                *playlist,
                program,
                ResultPolicy {
                    order: ResultOrder::TitleAsc,
                    max_tracks: 100,
                },
            )
        })
        .collect();
    let summaries =
        evaluation_service::bounded_summaries(&db.pool, &actor(fixture.a, false), &targets)
            .await
            .expect("summaries");
    assert_eq!(summaries.len(), 3, "every target receives a summary");
    let first = summaries.get(&playlist).expect("first summary");
    assert_eq!(first.result_count, 2);
    assert!(first.known_duration_ms >= 0);
    // ADR-0038: identical signatures share one evaluation and summary.
    let shared = summaries.get(&duplicate).expect("duplicate summary");
    assert_eq!(shared.result_count, first.result_count);
    assert_eq!(shared.known_duration_ms, first.known_duration_ms);
    assert!(summaries.contains_key(&distinct));
    db.cleanup().await;
}

fn parse_program(query: &str) -> melodee_api::mql::Program {
    melodee_api::mql::parse(query).expect("program")
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn protocol_faults_cover_private_inactive_legacy_and_foreign_evaluations() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    // Another account cannot read a private personal definition.
    let mut private_input = definition_input(
        "Private",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .definition;
    private_input.visibility = Visibility::Private;
    let private = definition_service::create(
        &db.pool,
        &actor(fixture.a, false),
        now(),
        ManagementScope::Personal,
        &private_input,
        true,
    )
    .await
    .expect("private");
    let error = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.b, false),
        now_ms(),
        private.public_id,
        "explicit",
        true,
    )
    .await
    .expect_err("private");
    assert!(matches!(error, evaluation_service::SessionError::NotFound));
    // An inactive definition is refused for saved compatibility evaluation.
    let inactive = create_personal(
        &db.pool,
        fixture.a,
        "Inactive",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    definition_service::set_active(
        &db.pool,
        &actor(fixture.a, false),
        now(),
        inactive,
        1,
        false,
    )
    .await
    .expect("deactivate");
    let error = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        inactive,
        "explicit",
        true,
    )
    .await
    .expect_err("inactive");
    assert!(matches!(error, evaluation_service::SessionError::Inactive));
    // A legacy null-policy definition is an explicit protocol fault, never empty.
    let legacy = playlists_store::create(
        &db.pool,
        fixture.a.public.as_uuid(),
        now(),
        &playlists_store::NewPlaylist {
            title: "Legacy".to_owned(),
            description: None,
            kind: playlists_store::PlaylistKind::Dynamic,
            visibility: playlists_store::Visibility::Public,
            mql_query: Some("preference.favorite = true".to_owned()),
            concert: playlists_store::ConcertInfo::default(),
            management_scope: ManagementScope::Personal,
            is_active: true,
            result_policy: None,
        },
    )
    .await
    .expect("legacy");
    let error = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        legacy.public_id,
        "explicit",
        true,
    )
    .await
    .expect_err("legacy policy");
    assert!(matches!(
        error,
        evaluation_service::SessionError::PolicyRequired
    ));
    // A foreign account cannot page another account's evaluation.
    let owned_playlist = create_personal(
        &db.pool,
        fixture.a,
        "Foreign evaluation",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let owned = evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        owned_playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("owned");
    let error = evaluation_service::read_page(
        &db.pool,
        &actor(fixture.b, false),
        now_ms(),
        owned.header.public_id,
        None,
        None,
    )
    .await
    .expect_err("foreign");
    assert!(matches!(error, evaluation_service::SessionError::NotFound));
    db.cleanup().await;
}

#[tokio::test]
async fn protocol_rechecks_live_catalog_authority_after_revocation() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let mut input = definition_input(
        "Catalog private",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .definition;
    input.visibility = Visibility::Private;
    let created = definition_service::create(
        &db.pool,
        &actor(fixture.c, true),
        now(),
        ManagementScope::Catalog,
        &input,
        true,
    )
    .await
    .expect("catalog definition");
    // The authorized catalog administrator gets a compatibility evaluation.
    let opened = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.c, true),
        now_ms(),
        created.public_id,
        "explicit",
        true,
    )
    .await
    .expect("authorized")
    .expect("dynamic");
    assert_eq!(opened.summary.public_id, created.public_id);
    // Revoking the live capability denies the same retained session/source.
    let denied = evaluation_service::compat_saved(
        &db.pool,
        &actor(fixture.c, false),
        now_ms(),
        created.public_id,
        "explicit",
        true,
    )
    .await
    .expect_err("capability revoked");
    assert!(matches!(denied, evaluation_service::SessionError::NotFound));
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn jellyfin_adapter_returns_each_listeners_own_membership_and_bounded_pages() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
    use std::sync::Arc;
    use tower::ServiceExt;

    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Jellyfin favorites",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let credential_a = store::compat::create(
        &db.pool,
        fixture.a.public.as_uuid(),
        "jellyfin",
        "A jellyfin",
        now(),
    )
    .await
    .expect("A credential");
    let credential_b = store::compat::create(
        &db.pool,
        fixture.b.public.as_uuid(),
        "jellyfin",
        "B jellyfin",
        now(),
    )
    .await
    .expect("B credential");
    let api = Arc::new(NativeApi::new(db.pool.clone(), VolumeRegistry::new()));
    let app = router_with_state(AppState::with_api(
        BuildInfo::new("melodee-api", "test"),
        api,
    ));
    let get = |uri: &str, token: &str| {
        Request::builder()
            .uri(uri)
            .header("x-emby-token", token)
            .body(Body::empty())
            .expect("request")
    };
    let list = app
        .clone()
        .oneshot(get("/Playlists", &credential_a.secret))
        .await
        .expect("list");
    assert_eq!(list.status(), StatusCode::OK);
    let body = axum::body::to_bytes(list.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("json");
    let row = body["Items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["Name"] == "Jellyfin favorites")
        .expect("definition listed");
    assert_eq!(row["ChildCount"], 2, "A sees A's favorites");
    let id = row["Id"].as_str().expect("id").to_owned();
    let first = app
        .clone()
        .oneshot(get(&format!("/Playlists/{id}"), &credential_a.secret))
        .await
        .expect("first detail");
    assert_eq!(first.status(), StatusCode::OK);
    let detail_uri = format!("/Playlists/{id}?startIndex=1&limit=1");
    let detail = app
        .clone()
        .oneshot(get(&detail_uri, &credential_a.secret))
        .await
        .expect("detail");
    assert_eq!(detail.status(), StatusCode::OK);
    let body = axum::body::to_bytes(detail.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(body["TotalRecordCount"], 2);
    assert_eq!(body["StartIndex"], 1);
    assert_eq!(body["Items"].as_array().expect("items").len(), 1);
    let b_list = app
        .clone()
        .oneshot(get("/Playlists", &credential_b.secret))
        .await
        .expect("b list");
    let body = axum::body::to_bytes(b_list.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("json");
    let b_row = body["Items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["Name"] == "Jellyfin favorites")
        .expect("definition listed for B");
    assert_eq!(b_row["ChildCount"], 1, "B sees B's favorites");
    // Dynamic entry mutation is rejected with a protocol fault, not success.
    let add = Request::builder()
        .method("POST")
        .uri(format!(
            "/Playlists/{id}/Items?ids={}",
            fixture.tracks[0].1.to_hyphenated()
        ))
        .header("x-emby-token", &credential_a.secret)
        .body(Body::empty())
        .expect("request");
    let response = app.oneshot(add).await.expect("add");
    assert!(
        response.status().is_client_error() || response.status().is_server_error(),
        "dynamic entry mutation must not succeed"
    );
    let _ = (playlist, header::CONTENT_TYPE);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn opensubsonic_adapter_returns_personal_membership_and_complete_bounded_playlist() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
    use std::sync::Arc;
    use tower::ServiceExt;

    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Subsonic favorites",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let credential_a = store::compat::create(
        &db.pool,
        fixture.a.public.as_uuid(),
        "subsonic",
        "A subsonic",
        now(),
    )
    .await
    .expect("A credential");
    let credential_b = store::compat::create(
        &db.pool,
        fixture.b.public.as_uuid(),
        "subsonic",
        "B subsonic",
        now(),
    )
    .await
    .expect("B credential");
    let api = Arc::new(NativeApi::new(db.pool.clone(), VolumeRegistry::new()));
    let app = router_with_state(AppState::with_api(
        BuildInfo::new("melodee-api", "test"),
        api,
    ));
    let get = |uri: String| {
        Request::builder()
            .uri(uri)
            .body(Body::empty())
            .expect("request")
    };
    let list = app
        .clone()
        .oneshot(get(format!(
            "/rest/getPlaylists?apiKey={}&f=json",
            credential_a.secret
        )))
        .await
        .expect("list");
    assert_eq!(list.status(), StatusCode::OK);
    let body = axum::body::to_bytes(list.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("json");
    let row = body["subsonic-response"]["playlists"]["playlist"]
        .as_array()
        .expect("playlists")
        .iter()
        .find(|row| row["name"] == "Subsonic favorites")
        .expect("definition listed");
    assert_eq!(row["songCount"], 2);
    let id = row["id"].as_str().expect("id").to_owned();
    let detail = app
        .clone()
        .oneshot(get(format!(
            "/rest/getPlaylist?apiKey={}&id={id}&f=json",
            credential_a.secret
        )))
        .await
        .expect("detail");
    assert_eq!(detail.status(), StatusCode::OK);
    let body = axum::body::to_bytes(detail.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("json");
    let playlist_json = &body["subsonic-response"]["playlist"];
    assert_eq!(playlist_json["songCount"], 2);
    assert_eq!(playlist_json["entry"].as_array().expect("entries").len(), 2);
    // B's private favorite membership is its own.
    let b_list = app
        .clone()
        .oneshot(get(format!(
            "/rest/getPlaylists?apiKey={}&f=json",
            credential_b.secret
        )))
        .await
        .expect("b list");
    let body = axum::body::to_bytes(b_list.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("json");
    let b_row = body["subsonic-response"]["playlists"]["playlist"]
        .as_array()
        .expect("playlists")
        .iter()
        .find(|row| row["name"] == "Subsonic favorites")
        .expect("definition listed for B");
    assert_eq!(b_row["songCount"], 1);
    let _ = playlist;
    db.cleanup().await;
}

#[tokio::test]
async fn abandoned_building_reservation_is_reclaimed_after_five_seconds() {
    let db = TestDb::create().await;
    let fixture = seed(&db.pool).await;
    let playlist = create_personal(
        &db.pool,
        fixture.a,
        "Abandoned build",
        "preference.favorite = true",
        ResultOrder::TitleAsc,
        100,
    )
    .await;
    let playlist_key = playlists_store::internal_id(&db.pool, playlist)
        .await
        .expect("internal")
        .expect("playlist");
    let orphan = PublicId::<kind::PlaylistEvaluation>::generate();
    sqlx::query(
        "INSERT INTO playlist_evaluation \
         (public_id, account_id, playlist_id, saved_revision, mql_version, order_key, \
          max_tracks, selection_mode, state, created_at, expires_at, request_digest) \
         VALUES ($1, $2, $3, 1, 'mql/1', 'title_asc', 100, 'explicit', 'building', \
                 now() - interval '6 seconds', now() + interval '15 minutes', $4)",
    )
    .bind(orphan.as_uuid())
    .bind(fixture.a.key)
    .bind(playlist_key)
    .bind("0".repeat(64))
    .execute(&db.pool)
    .await
    .expect("orphan header");
    // A new reservation reclaims the abandoned build instead of counting it live.
    evaluation_service::begin_saved(
        &db.pool,
        &actor(fixture.a, false),
        now_ms(),
        playlist,
        1,
        None,
        None,
        None,
    )
    .await
    .expect("new session");
    let (count,): (i64,) =
        sqlx::query_as("SELECT count(*)::bigint FROM playlist_evaluation WHERE public_id = $1")
            .bind(orphan.as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("count");
    assert_eq!(
        count, 0,
        "abandoned building header reclaimed after five seconds"
    );
    db.cleanup().await;
}
