//! Disposable integration fixture, compiled against the pinned API crate.
//!
//! This is not a production endpoint. It uses the API's own migration runner,
//! its documented controlled-test contact helper and its storage-volume
//! registration path to prepare an empty throwaway installation. It creates no
//! session, cookie, credential or device approval.
//!
//! Build/run: copy this file to `<api>/examples/seed_fixture.rs` in the exported
//! pinned tree, then `cargo run --release --locked --example seed_fixture`.
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use melodee_api::auth::{AccountId, magic_link};
use melodee_api::storage::Volume;
use melodee_api::store::storage::{self as storage_store, NewVolume};
use melodee_api::store::{Database, favorites};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::types::Uuid;

async fn ensure_account(
    database: &Database,
    account_id: Uuid,
    email: &str,
    display_name: &str,
) -> Result<AccountId, Box<dyn std::error::Error>> {
    let account = AccountId::from_public(PublicId::<kind::Account>::from_uuid(account_id));
    favorites::ensure_account(database.pool(), account.public_id(), display_name).await?;
    magic_link::add_contact(
        database.pool(),
        account,
        email,
        true,
        Timestamp::from_millis(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_millis() as u64),
        ),
    )
    .await?;
    Ok(account)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database_url = std::env::var("MELODEE_DATABASE_URL")?;
    let account_id: Uuid = std::env::var("SEED_ACCOUNT_ID")?.parse()?;
    let email = std::env::var("SEED_EMAIL")?;
    let display_name =
        std::env::var("SEED_DISPLAY_NAME").unwrap_or_else(|_| "Integration Listener".to_owned());

    let database = Database::connect(&database_url).await?;
    database.apply_migrations().await?;

    ensure_account(&database, account_id, &email, &display_name).await?;

    if let (Ok(second_id), Ok(second_email)) = (
        std::env::var("SEED_SECOND_ACCOUNT_ID"),
        std::env::var("SEED_SECOND_EMAIL"),
    ) {
        let second_id: Uuid = second_id.parse()?;
        let second_account = ensure_account(
            &database,
            second_id,
            &second_email,
            "Integration Second Listener",
        )
        .await?;
        // A second path keeps the cross-account ownership check independent of
        // the last-usable-path guard.
        magic_link::add_contact(
            database.pool(),
            second_account,
            "second-alt@example.test",
            true,
            Timestamp::from_millis(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_millis() as u64),
            ),
        )
        .await?;
    }

    if let Ok(volume_path) = std::env::var("SEED_VOLUME_PATH") {
        let root = Path::new(&volume_path);
        std::fs::create_dir_all(root)?;
        let volume = Volume::initialise(root, PublicId::<kind::StorageVolume>::generate())?;
        let mount = root.to_string_lossy().to_string();
        storage_store::register_volume(
            database.pool(),
            &NewVolume {
                public_id: volume.public_id(),
                name: "integration-auth",
                kind: "local",
                mount_path: &mount,
                identity_marker: ".melodee-volume",
                filesystem_device: None,
            },
        )
        .await?;
    }

    println!("seeded disposable accounts, contacts and writable volume");
    Ok(())
}
