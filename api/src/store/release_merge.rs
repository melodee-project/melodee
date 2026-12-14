//! Consistency fingerprint for a standalone Release merge preview.

use std::fmt::Write as _;

use melodee_domain::public_id::{PublicId, kind};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};

use super::StoreError;

struct SideRow {
    public_id: String,
    revision: i64,
    title: String,
    kind: String,
    classification: String,
    original_year: i16,
    main_artist_id: i64,
}

struct MembershipRow {
    public_id: String,
    disc: i16,
    position: i16,
    is_addition: bool,
    display_title: Option<String>,
    track_public: String,
    track_title: String,
}

async fn load_in_transaction(
    tx: &mut Transaction<'_, Postgres>,
    source: PublicId<kind::Release>,
    target: PublicId<kind::Release>,
) -> Result<Option<String>, StoreError> {
    let mut fingerprint = String::new();
    for id in [source, target] {
        let row: Option<(String, i64, String, String, String, i16, i64)> = sqlx::query_as(
            "SELECT public_id::text, revision, title, release_kind, classification, \
                    original_year, main_artist_id \
             FROM release WHERE public_id = $1 AND retired_at IS NULL",
        )
        .bind(id.as_uuid())
        .fetch_optional(&mut **tx)
        .await?;
        let Some((public_id, revision, title, kind, classification, original_year, main_artist_id)) =
            row
        else {
            return Ok(None);
        };
        let side = SideRow {
            public_id,
            revision,
            title,
            kind,
            classification,
            original_year,
            main_artist_id,
        };
        writeln!(
            &mut fingerprint,
            "R|{}|{}|{}|{}|{}|{}|{}",
            side.public_id,
            side.revision,
            side.title,
            side.kind,
            side.classification,
            side.original_year,
            side.main_artist_id
        )
        .expect("writing to a string cannot fail");
        #[allow(clippy::type_complexity)]
        let memberships: Vec<(String, i16, i16, bool, Option<String>, String, String)> =
            sqlx::query_as(
                "SELECT m.public_id::text, m.disc_number, m.position, m.is_addition, \
                    m.display_title, t.public_id::text, t.title \
             FROM release_membership m JOIN track t ON t.id = m.track_id \
             WHERE m.release_id = (SELECT id FROM release WHERE public_id = $1) \
             ORDER BY m.disc_number, m.position, m.id",
            )
            .bind(id.as_uuid())
            .fetch_all(&mut **tx)
            .await?;
        for (
            membership_id,
            disc,
            position,
            is_addition,
            display_title,
            track_public,
            track_title,
        ) in memberships
        {
            let item = MembershipRow {
                public_id: membership_id,
                disc,
                position,
                is_addition,
                display_title,
                track_public,
                track_title,
            };
            writeln!(
                &mut fingerprint,
                "M|{}|{}|{}|{}|{}|{}|{}",
                item.public_id,
                item.disc,
                item.position,
                item.is_addition,
                item.display_title.as_deref().unwrap_or(""),
                item.track_public,
                item.track_title
            )
            .expect("writing to a string cannot fail");
        }
    }
    let digest = Sha256::digest(fingerprint.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(&mut hex, "{byte:02x}").expect("writing to a string cannot fail");
    }
    Ok(Some(hex))
}

/// Compute the read-only preview fingerprint for a pair of live Releases.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn fingerprint(
    pool: &PgPool,
    source: PublicId<kind::Release>,
    target: PublicId<kind::Release>,
) -> Result<Option<String>, StoreError> {
    let mut tx = pool.begin().await?;
    let value = load_in_transaction(&mut tx, source, target).await?;
    tx.commit().await?;
    Ok(value)
}

/// Reject a confirmation whose preview no longer describes the current state.
///
/// # Errors
/// Returns [`StoreError`] for database failure or a stale preview.
pub async fn require_current(
    tx: &mut Transaction<'_, Postgres>,
    source: PublicId<kind::Release>,
    target: PublicId<kind::Release>,
    supplied: &str,
) -> Result<(), StoreError> {
    let current = load_in_transaction(tx, source, target)
        .await?
        .ok_or(StoreError::NotFound)?;
    if current != supplied {
        return Err(StoreError::RevisionConflict {
            scope: "release merge preview".to_owned(),
        });
    }
    Ok(())
}
