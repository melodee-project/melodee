//! Streaming `tar` + `bzip2` → PostgreSQL `COPY` importer for `melodee_musicbrainz`
//! with atomic `mb_staging` → `mb_live` schema swap (ADR-0104).

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use bzip2::read::BzDecoder;
use sqlx::PgPool;
use tar::Archive;

use super::download::SnapshotFiles;
use super::{MIRROR_SCHEMA_VERSION, normalize_text, parse_wikidata_qid_from_url};

const COPY_FLUSH_BYTES: usize = 256 * 1024;

/// Summary returned after a successful atomic mirror import.
#[derive(Debug, Clone)]
pub struct ImportSummary {
    /// Imported snapshot ID.
    pub snapshot: String,
    /// Table row counts recorded in `mb_live.meta`.
    pub counts: BTreeMap<String, i64>,
}

/// Stream-import both `MusicBrainz` archives into `mb_staging`, build indexes,
/// and atomically swap `mb_staging` into `mb_live`.
#[allow(clippy::too_many_lines)]
pub async fn import_snapshot_to_postgres<F>(
    pool: &PgPool,
    files: &SnapshotFiles,
    mut on_phase: F,
) -> Result<ImportSummary, String>
where
    F: FnMut(&str, u8),
{
    on_phase("prepare_staging", 5);
    prepare_staging_schema(pool).await?;

    on_phase("load_core_archive", 15);
    stream_archive(pool, &files.core_path, ArchiveKind::Core).await?;

    on_phase("load_caa_archive", 55);
    stream_archive(pool, &files.caa_path, ArchiveKind::Caa).await?;

    on_phase("derive_tables", 70);
    derive_staging_tables(pool).await?;

    on_phase("build_indexes", 85);
    build_staging_indexes(pool).await?;

    on_phase("record_metadata", 95);
    let counts = collect_counts(pool).await?;
    write_staging_metadata(pool, files, &counts).await?;

    on_phase("atomic_swap", 98);
    swap_staging_to_live(pool).await?;

    on_phase("complete", 100);
    Ok(ImportSummary {
        snapshot: files.snapshot.clone(),
        counts,
    })
}

async fn exec(pool: &PgPool, sql: &'static str) -> Result<(), String> {
    sqlx::query(sql)
        .execute(pool)
        .await
        .map_err(|error| format!("SQL error: {error}"))?;
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn prepare_staging_schema(pool: &PgPool) -> Result<(), String> {
    // Best-effort pg_trgm for fast %wildcard% artist search.
    let _ = sqlx::query("CREATE EXTENSION IF NOT EXISTS pg_trgm")
        .execute(pool)
        .await;
    exec(pool, "DROP SCHEMA IF EXISTS mb_staging CASCADE").await?;
    exec(pool, "CREATE SCHEMA mb_staging").await?;

    let ddl = [
        "CREATE TABLE mb_staging.meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        "CREATE UNLOGGED TABLE mb_staging.artist (
            id BIGINT PRIMARY KEY,
            mbid TEXT NOT NULL,
            name TEXT NOT NULL,
            sort_name TEXT NOT NULL,
            name_norm TEXT NOT NULL,
            disambiguation TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.src_artist_credit_name (
            artist_credit BIGINT NOT NULL,
            position INTEGER NOT NULL,
            artist BIGINT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.release (
            id BIGINT PRIMARY KEY,
            mbid TEXT NOT NULL,
            name TEXT NOT NULL,
            name_norm TEXT NOT NULL,
            artist_credit BIGINT NOT NULL,
            release_group BIGINT NOT NULL,
            status INTEGER,
            disambiguation TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_status (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.src_release_country (
            release BIGINT NOT NULL,
            date_year SMALLINT,
            date_month SMALLINT,
            date_day SMALLINT
        )",
        "CREATE UNLOGGED TABLE mb_staging.src_release_unknown_country (
            release BIGINT NOT NULL,
            date_year SMALLINT,
            date_month SMALLINT,
            date_day SMALLINT
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_date (
            release BIGINT PRIMARY KEY,
            date_year SMALLINT NOT NULL,
            date_month SMALLINT,
            date_day SMALLINT
        )",
        "CREATE UNLOGGED TABLE mb_staging.src_release_group (
            id BIGINT PRIMARY KEY,
            mbid TEXT NOT NULL,
            name TEXT NOT NULL,
            name_norm TEXT NOT NULL,
            disambiguation TEXT NOT NULL,
            type_id INTEGER
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_group_primary_type (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_group_secondary_type (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_group_secondary_type_join (
            release_group BIGINT NOT NULL,
            secondary_type INTEGER NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_group (
            id BIGINT PRIMARY KEY,
            mbid TEXT NOT NULL,
            name TEXT NOT NULL,
            name_norm TEXT NOT NULL,
            disambiguation TEXT NOT NULL,
            primary_type TEXT,
            secondary_types TEXT NOT NULL,
            first_date_year SMALLINT,
            first_date_month SMALLINT,
            first_date_day SMALLINT,
            release_count INTEGER NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.artist_release (
            artist BIGINT NOT NULL,
            release BIGINT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.artist_release_group (
            artist BIGINT NOT NULL,
            release_group BIGINT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.medium (
            id BIGINT PRIMARY KEY,
            release BIGINT NOT NULL,
            position INTEGER NOT NULL,
            track_count INTEGER NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.track (
            medium BIGINT NOT NULL,
            position INTEGER NOT NULL,
            name TEXT NOT NULL,
            length INTEGER
        )",
        "CREATE UNLOGGED TABLE mb_staging.src_wikidata_url (
            id BIGINT PRIMARY KEY,
            qid TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.src_l_artist_url (
            artist BIGINT NOT NULL,
            url BIGINT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.artist_wikidata (
            artist BIGINT PRIMARY KEY,
            qid TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.caa_cover_art (
            id BIGINT NOT NULL,
            release BIGINT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.caa_cover_art_type (
            id BIGINT NOT NULL,
            type_id INTEGER NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.caa_art_type (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_cover (
            release BIGINT PRIMARY KEY
        )",
        "CREATE UNLOGGED TABLE mb_staging.release_group_cover (
            release_group BIGINT PRIMARY KEY
        )",
    ];
    for stmt in ddl {
        exec(pool, stmt).await?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum ArchiveKind {
    Core,
    Caa,
}

fn match_dump_entry(kind: ArchiveKind, raw_path: &str) -> Option<&'static str> {
    let trimmed = raw_path
        .trim_start_matches("./")
        .strip_prefix("mbdump/")
        .unwrap_or(raw_path.trim_start_matches("./"));
    match kind {
        ArchiveKind::Core => match trimmed {
            "artist" => Some("artist"),
            "artist_credit_name" => Some("artist_credit_name"),
            "release" => Some("release"),
            "release_status" => Some("release_status"),
            "release_country" => Some("release_country"),
            "release_unknown_country" => Some("release_unknown_country"),
            "release_group" => Some("release_group"),
            "release_group_primary_type" => Some("release_group_primary_type"),
            "release_group_secondary_type" => Some("release_group_secondary_type"),
            "release_group_secondary_type_join" => Some("release_group_secondary_type_join"),
            "medium" => Some("medium"),
            "track" => Some("track"),
            "url" => Some("url"),
            "l_artist_url" => Some("l_artist_url"),
            _ => None,
        },
        ArchiveKind::Caa => match trimmed
            .strip_prefix("cover_art_archive.")
            .unwrap_or(trimmed)
        {
            "cover_art" => Some("cover_art"),
            "cover_art_type" => Some("cover_art_type"),
            "art_type" => Some("art_type"),
            _ => None,
        },
    }
}

enum CopyMessage {
    Start(&'static str),
    Chunk(Vec<u8>),
    End,
}

fn copy_sql_for(table: &'static str) -> Result<&'static str, String> {
    match table {
        "artist" => Ok(
            "COPY mb_staging.artist (id, mbid, name, sort_name, name_norm, disambiguation) FROM STDIN",
        ),
        "artist_credit_name" => Ok(
            "COPY mb_staging.src_artist_credit_name (artist_credit, position, artist) FROM STDIN",
        ),
        "release" => Ok(
            "COPY mb_staging.release (id, mbid, name, name_norm, artist_credit, release_group, status, disambiguation) FROM STDIN",
        ),
        "release_status" => Ok("COPY mb_staging.release_status (id, name) FROM STDIN"),
        "release_country" => Ok(
            "COPY mb_staging.src_release_country (release, date_year, date_month, date_day) FROM STDIN",
        ),
        "release_unknown_country" => Ok(
            "COPY mb_staging.src_release_unknown_country (release, date_year, date_month, date_day) FROM STDIN",
        ),
        "release_group" => Ok(
            "COPY mb_staging.src_release_group (id, mbid, name, name_norm, disambiguation, type_id) FROM STDIN",
        ),
        "release_group_primary_type" => {
            Ok("COPY mb_staging.release_group_primary_type (id, name) FROM STDIN")
        }
        "release_group_secondary_type" => {
            Ok("COPY mb_staging.release_group_secondary_type (id, name) FROM STDIN")
        }
        "release_group_secondary_type_join" => Ok(
            "COPY mb_staging.release_group_secondary_type_join (release_group, secondary_type) FROM STDIN",
        ),
        "medium" => Ok("COPY mb_staging.medium (id, release, position, track_count) FROM STDIN"),
        "track" => Ok("COPY mb_staging.track (medium, position, name, length) FROM STDIN"),
        "url" => Ok("COPY mb_staging.src_wikidata_url (id, qid) FROM STDIN"),
        "l_artist_url" => Ok("COPY mb_staging.src_l_artist_url (artist, url) FROM STDIN"),
        "cover_art" => Ok("COPY mb_staging.caa_cover_art (id, release) FROM STDIN"),
        "cover_art_type" => Ok("COPY mb_staging.caa_cover_art_type (id, type_id) FROM STDIN"),
        "art_type" => Ok("COPY mb_staging.caa_art_type (id, name) FROM STDIN"),
        other => Err(format!("unsupported dump table {other}")),
    }
}

async fn stream_archive(
    pool: &PgPool,
    archive_path: &Path,
    kind: ArchiveKind,
) -> Result<(), String> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<CopyMessage>(8);
    let path_owned = archive_path.to_path_buf();
    let producer = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let file = File::open(&path_owned)
            .map_err(|error| format!("opening {}: {error}", path_owned.display()))?;
        let decoder = BzDecoder::new(BufReader::with_capacity(256 * 1024, file));
        let mut archive = Archive::new(decoder);
        let entries = archive
            .entries()
            .map_err(|error| format!("reading tar entries {}: {error}", path_owned.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("tar entry error: {error}"))?;
            let path_str = entry
                .path()
                .map_err(|error| format!("tar path error: {error}"))?
                .to_string_lossy()
                .into_owned();
            let Some(table) = match_dump_entry(kind, &path_str) else {
                continue;
            };
            let reader = BufReader::with_capacity(256 * 1024, entry);
            tx.blocking_send(CopyMessage::Start(table))
                .map_err(|_| format!("COPY consumer closed before {table}"))?;
            produce_table_chunks(table, reader, &tx)?;
            tx.blocking_send(CopyMessage::End)
                .map_err(|_| format!("COPY consumer closed at end of {table}"))?;
        }
        Ok(())
    });

    let mut conn = pool
        .acquire()
        .await
        .map_err(|error| format!("acquiring postgres connection: {error}"))?;
    let mut copy_err: Option<String> = None;
    while let Some(msg) = rx.recv().await {
        if let CopyMessage::Start(table) = msg {
            let copy_sql = match copy_sql_for(table) {
                Ok(sql) => sql,
                Err(error) => {
                    copy_err = Some(error);
                    break;
                }
            };
            let mut copy = match conn.copy_in_raw(copy_sql).await {
                Ok(copy) => copy,
                Err(error) => {
                    copy_err = Some(format!("starting COPY for {table}: {error}"));
                    break;
                }
            };
            while let Some(inner) = rx.recv().await {
                match inner {
                    CopyMessage::Chunk(bytes) => {
                        if let Err(error) = copy.send(bytes.as_slice()).await {
                            copy_err = Some(format!("sending COPY chunk for {table}: {error}"));
                            break;
                        }
                    }
                    CopyMessage::End => {
                        if let Err(error) = copy.finish().await {
                            copy_err = Some(format!("finishing COPY for {table}: {error}"));
                        }
                        break;
                    }
                    CopyMessage::Start(_) => {
                        copy_err = Some(format!("unexpected nested COPY start during {table}"));
                        break;
                    }
                }
            }
            if copy_err.is_some() {
                break;
            }
        }
    }
    drop(rx);
    let producer_res = producer
        .await
        .map_err(|error| format!("archive reader task failed: {error}"))?;
    if let Some(error) = copy_err {
        return Err(error);
    }
    producer_res
}

#[allow(clippy::too_many_lines)]
fn produce_table_chunks<R: BufRead>(
    table: &'static str,
    mut reader: R,
    tx: &tokio::sync::mpsc::Sender<CopyMessage>,
) -> Result<(), String> {
    let mut line = Vec::with_capacity(4096);
    let mut out = String::with_capacity(COPY_FLUSH_BYTES + 4096);
    loop {
        line.clear();
        let read = reader
            .read_until(b'\n', &mut line)
            .map_err(|error| format!("reading {table}: {error}"))?;
        if read == 0 {
            break;
        }
        if line.starts_with(b"\\.") {
            break;
        }
        while matches!(line.last(), Some(b'\n' | b'\r')) {
            line.pop();
        }
        if line.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        let cols: Vec<&str> = text.split('\t').collect();
        match table {
            "artist" if cols.len() >= 14 => {
                let name = unescape_copy(cols[2]);
                let name_norm = normalize_text(&name);
                push_copy_row(
                    &mut out,
                    &[
                        cols[0],
                        &cols[1].to_ascii_lowercase(),
                        &escape_copy(&name),
                        cols[3],
                        &escape_copy(&name_norm),
                        cols[13],
                    ],
                );
            }
            "artist_credit_name" if cols.len() >= 3 => {
                push_copy_row(&mut out, &[cols[0], cols[1], cols[2]]);
            }
            "release" if cols.len() >= 11 => {
                let name = unescape_copy(cols[2]);
                let name_norm = normalize_text(&name);
                push_copy_row(
                    &mut out,
                    &[
                        cols[0],
                        &cols[1].to_ascii_lowercase(),
                        &escape_copy(&name),
                        &escape_copy(&name_norm),
                        cols[3],
                        cols[4],
                        cols[5],
                        cols[10],
                    ],
                );
            }
            "release_status"
            | "release_group_primary_type"
            | "release_group_secondary_type"
            | "art_type"
            | "release_group_secondary_type_join"
            | "cover_art"
            | "cover_art_type"
                if cols.len() >= 2 =>
            {
                push_copy_row(&mut out, &[cols[0], cols[1]]);
            }
            "release_country" if cols.len() >= 5 => {
                push_copy_row(&mut out, &[cols[0], cols[2], cols[3], cols[4]]);
            }
            "release_unknown_country" if cols.len() >= 4 => {
                push_copy_row(&mut out, &[cols[0], cols[1], cols[2], cols[3]]);
            }
            "release_group" if cols.len() >= 6 => {
                let name = unescape_copy(cols[2]);
                let name_norm = normalize_text(&name);
                push_copy_row(
                    &mut out,
                    &[
                        cols[0],
                        &cols[1].to_ascii_lowercase(),
                        &escape_copy(&name),
                        &escape_copy(&name_norm),
                        cols[5],
                        cols[4],
                    ],
                );
            }
            "medium" if cols.len() >= 8 => {
                push_copy_row(&mut out, &[cols[0], cols[1], cols[2], cols[7]]);
            }
            "track" if cols.len() >= 9 => {
                push_copy_row(&mut out, &[cols[3], cols[4], cols[6], cols[8]]);
            }
            "url" if cols.len() >= 3 => {
                let url_val = unescape_copy(cols[2]);
                if let Some(qid) = parse_wikidata_qid_from_url(&url_val) {
                    push_copy_row(&mut out, &[cols[0], &qid]);
                }
            }
            "l_artist_url" if cols.len() >= 4 => {
                push_copy_row(&mut out, &[cols[2], cols[3]]);
            }
            _ => {}
        }
        if out.len() >= COPY_FLUSH_BYTES {
            let chunk = std::mem::take(&mut out).into_bytes();
            tx.blocking_send(CopyMessage::Chunk(chunk))
                .map_err(|_| format!("COPY consumer closed while streaming {table}"))?;
        }
    }
    if !out.is_empty() {
        tx.blocking_send(CopyMessage::Chunk(out.into_bytes()))
            .map_err(|_| format!("COPY consumer closed while flushing {table}"))?;
    }
    Ok(())
}

fn push_copy_row(out: &mut String, cols: &[&str]) {
    for (idx, col) in cols.iter().enumerate() {
        if idx > 0 {
            out.push('\t');
        }
        out.push_str(col);
    }
    out.push('\n');
}

fn unescape_copy(field: &str) -> String {
    if !field.contains('\\') {
        return field.to_owned();
    }
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn escape_copy(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

async fn derive_staging_tables(pool: &PgPool) -> Result<(), String> {
    let statements = [
        "INSERT INTO mb_staging.release_date (release, date_year, date_month, date_day)
         SELECT DISTINCT ON (release) release, date_year, date_month, date_day
         FROM (
             SELECT release, date_year, date_month, date_day FROM mb_staging.src_release_country
             UNION ALL
             SELECT release, date_year, date_month, date_day FROM mb_staging.src_release_unknown_country
         ) d
         WHERE date_year IS NOT NULL
         ORDER BY release, date_year, date_month NULLS LAST, date_day NULLS LAST",
        "DROP TABLE mb_staging.src_release_country, mb_staging.src_release_unknown_country",
        "INSERT INTO mb_staging.release_group (
             id, mbid, name, name_norm, disambiguation, primary_type,
             secondary_types, first_date_year, first_date_month, first_date_day, release_count
         )
         WITH sec AS (
             SELECT j.release_group, '|' || string_agg(t.name, '|' ORDER BY t.name) || '|' AS secondary_types
             FROM mb_staging.release_group_secondary_type_join j
             JOIN mb_staging.release_group_secondary_type t ON t.id = j.secondary_type
             GROUP BY j.release_group
         ),
         first_dates AS (
             SELECT DISTINCT ON (r.release_group)
                 r.release_group, rd.date_year, rd.date_month, rd.date_day
             FROM mb_staging.release r
             JOIN mb_staging.release_date rd ON rd.release = r.id
             ORDER BY r.release_group, rd.date_year, rd.date_month NULLS LAST, rd.date_day NULLS LAST
         ),
         counts AS (
             SELECT release_group, COUNT(*)::integer AS release_count
             FROM mb_staging.release
             GROUP BY release_group
         )
         SELECT g.id, g.mbid, g.name, g.name_norm, g.disambiguation, pt.name,
                COALESCE(sec.secondary_types, ''), fd.date_year, fd.date_month, fd.date_day,
                COALESCE(counts.release_count, 0)
         FROM mb_staging.src_release_group g
         LEFT JOIN mb_staging.release_group_primary_type pt ON pt.id = g.type_id
         LEFT JOIN sec ON sec.release_group = g.id
         LEFT JOIN first_dates fd ON fd.release_group = g.id
         LEFT JOIN counts ON counts.release_group = g.id",
        "DROP TABLE mb_staging.src_release_group, mb_staging.release_group_primary_type,
                    mb_staging.release_group_secondary_type, mb_staging.release_group_secondary_type_join",
        "INSERT INTO mb_staging.artist_release (artist, release)
         SELECT DISTINCT acn.artist, r.id
         FROM mb_staging.src_artist_credit_name acn
         JOIN mb_staging.release r ON r.artist_credit = acn.artist_credit",
        "INSERT INTO mb_staging.artist_release_group (artist, release_group)
         SELECT DISTINCT acn.artist, r.release_group
         FROM mb_staging.src_artist_credit_name acn
         JOIN mb_staging.release r ON r.artist_credit = acn.artist_credit",
        "DROP TABLE mb_staging.src_artist_credit_name",
        "INSERT INTO mb_staging.artist_wikidata (artist, qid)
         SELECT DISTINCT ON (l.artist) l.artist, u.qid
         FROM mb_staging.src_l_artist_url l
         JOIN mb_staging.src_wikidata_url u ON u.id = l.url
         ORDER BY l.artist, u.qid",
        "DROP TABLE mb_staging.src_l_artist_url, mb_staging.src_wikidata_url",
        "INSERT INTO mb_staging.release_cover (release)
         SELECT DISTINCT ca.release
         FROM mb_staging.caa_cover_art ca
         JOIN mb_staging.caa_cover_art_type cat ON cat.id = ca.id
         JOIN mb_staging.caa_art_type at ON at.id = cat.type_id
         JOIN mb_staging.release r ON r.id = ca.release
         WHERE LOWER(at.name) = 'front'",
        "INSERT INTO mb_staging.release_group_cover (release_group)
         SELECT DISTINCT r.release_group
         FROM mb_staging.release_cover rc
         JOIN mb_staging.release r ON r.id = rc.release",
        "DROP TABLE mb_staging.caa_cover_art, mb_staging.caa_cover_art_type, mb_staging.caa_art_type",
    ];
    for stmt in statements {
        exec(pool, stmt).await?;
    }
    Ok(())
}

async fn build_staging_indexes(pool: &PgPool) -> Result<(), String> {
    let indexes = [
        "CREATE UNIQUE INDEX artist_mbid_uq ON mb_staging.artist (mbid)",
        "CREATE INDEX artist_name_norm_idx ON mb_staging.artist (name_norm)",
        "CREATE INDEX artist_release_artist_idx ON mb_staging.artist_release (artist)",
        "CREATE INDEX artist_release_group_artist_idx ON mb_staging.artist_release_group (artist)",
        "CREATE UNIQUE INDEX release_mbid_uq ON mb_staging.release (mbid)",
        "CREATE INDEX release_group_idx ON mb_staging.release (release_group)",
        "CREATE UNIQUE INDEX release_group_mbid_uq ON mb_staging.release_group (mbid)",
        "CREATE INDEX medium_release_idx ON mb_staging.medium (release, position)",
        "CREATE INDEX track_medium_pos_idx ON mb_staging.track (medium, position)",
    ];
    for stmt in indexes {
        exec(pool, stmt).await?;
    }
    // Optional pg_trgm GIN index for fast %wildcard% artist search.
    let _ = sqlx::query(
        "CREATE INDEX artist_name_norm_trgm_idx ON mb_staging.artist USING gin (name_norm gin_trgm_ops)",
    )
    .execute(pool)
    .await;
    exec(pool, "ANALYZE").await?;
    Ok(())
}

async fn collect_counts(pool: &PgPool) -> Result<BTreeMap<String, i64>, String> {
    let tables: [(&str, &str); 7] = [
        ("artist", "SELECT COUNT(*)::bigint FROM mb_staging.artist"),
        ("release", "SELECT COUNT(*)::bigint FROM mb_staging.release"),
        (
            "release_group",
            "SELECT COUNT(*)::bigint FROM mb_staging.release_group",
        ),
        ("track", "SELECT COUNT(*)::bigint FROM mb_staging.track"),
        (
            "release_cover",
            "SELECT COUNT(*)::bigint FROM mb_staging.release_cover",
        ),
        (
            "release_group_cover",
            "SELECT COUNT(*)::bigint FROM mb_staging.release_group_cover",
        ),
        (
            "artist_wikidata",
            "SELECT COUNT(*)::bigint FROM mb_staging.artist_wikidata",
        ),
    ];
    let mut counts = BTreeMap::new();
    for (table, sql) in tables {
        let (count,): (i64,) = sqlx::query_as(sql)
            .fetch_one(pool)
            .await
            .map_err(|error| format!("counting mb_staging.{table}: {error}"))?;
        counts.insert(table.to_owned(), count);
    }
    Ok(counts)
}

async fn write_staging_metadata(
    pool: &PgPool,
    files: &SnapshotFiles,
    counts: &BTreeMap<String, i64>,
) -> Result<(), String> {
    let now_rfc3339: (String,) = sqlx::query_as(
        "SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| format!("reading timestamp: {error}"))?;
    let pairs = [
        ("schema_version", MIRROR_SCHEMA_VERSION.to_owned()),
        ("snapshot", files.snapshot.clone()),
        ("imported_at", now_rfc3339.0),
        ("core_sha256", files.core_sha256.clone()),
        ("caa_sha256", files.caa_sha256.clone()),
        (
            "counts",
            serde_json::to_string(counts).unwrap_or_else(|_| "{}".to_owned()),
        ),
    ];
    for (key, value) in pairs {
        sqlx::query("INSERT INTO mb_staging.meta (key, value) VALUES ($1, $2)")
            .bind(key)
            .bind(value)
            .execute(pool)
            .await
            .map_err(|error| format!("writing meta {key}: {error}"))?;
    }
    Ok(())
}

async fn swap_staging_to_live(pool: &PgPool) -> Result<(), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| format!("begin swap tx: {error}"))?;
    sqlx::query("DROP SCHEMA IF EXISTS mb_old CASCADE")
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("drop mb_old: {error}"))?;
    let (live_exists,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM information_schema.schemata WHERE schema_name = 'mb_live')",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| format!("checking mb_live: {error}"))?;
    if live_exists {
        sqlx::query("ALTER SCHEMA mb_live RENAME TO mb_old")
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("renaming mb_live: {error}"))?;
    }
    sqlx::query("ALTER SCHEMA mb_staging RENAME TO mb_live")
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("renaming mb_staging: {error}"))?;
    sqlx::query("DROP SCHEMA IF EXISTS mb_old CASCADE")
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("dropping mb_old: {error}"))?;
    tx.commit()
        .await
        .map_err(|error| format!("committing swap tx: {error}"))?;
    Ok(())
}
