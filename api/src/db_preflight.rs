//! Read-only PostgreSQL deployment preflight for bundled and external modes.
//!
//! The command validates the actual configured server with the same `SQLx`
//! connector and credentials the API uses. It performs no schema or data writes
//! and never prints the connection URL or password.

use std::fmt::Write as _;

use sqlx::{PgPool, Row};

use crate::{Database, Settings};

/// The credential role being validated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Migration/bootstrap/backup role: needs DDL authority over the Melodee schema.
    Migration,
    /// Long-running API role: needs connectivity and DML, never cluster privileges.
    Runtime,
}

impl Role {
    /// Parse a command-line role name.
    ///
    /// # Errors
    /// Returns a usage error for an unknown role.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "migration" => Ok(Self::Migration),
            "runtime" => Ok(Self::Runtime),
            other => Err(format!(
                "unknown preflight role {other:?}; use migration or runtime"
            )),
        }
    }
}

/// Usage text.
pub const USAGE: &str = "\
Usage: melodee-api db preflight --role migration|runtime

Validates the configured PostgreSQL database without writing. The migration
role must be able to create the Melodee schema and pg_trgm extension; the runtime
role must connect and hold ordinary DML privileges without cluster privileges.
The connection comes from MELODEE_DATABASE_URL and is never printed.

";

/// Observed, credential-free database capabilities.
///
/// Each boolean is an independent observation from PostgreSQL; folding them into
/// an enum would make the read-only report and role checks less direct.
#[allow(clippy::struct_excessive_bools)]
struct Capabilities {
    server_version: String,
    major: i32,
    database: String,
    user: String,
    superuser: bool,
    createdb: bool,
    createrole: bool,
    replication: bool,
    bypassrls: bool,
    can_connect: bool,
    can_create: bool,
    can_temp: bool,
    schema_usage: bool,
    schema_create: bool,
    trigram_installed: bool,
    trigram_available: bool,
    ledger_present: bool,
    ssl: bool,
    tls_required: bool,
    inaccessible_tables: i64,
    inaccessible_sequences: i64,
}

/// Run the read-only preflight and return a credential-free report.
///
/// # Errors
/// Returns a human-readable, secret-free message when a prerequisite fails.
pub async fn run(settings: &Settings, role: Role) -> Result<String, String> {
    let database = settings
        .database()
        .ok_or_else(|| "MELODEE_DATABASE_URL is required for db preflight".to_owned())?;
    let db = Database::connect(database.expose())
        .await
        .map_err(|error| format!("database connection failed: {error}"))?;
    let capabilities = inspect(db.pool(), database.expose()).await?;
    validate(role, &capabilities)?;
    Ok(report(&capabilities))
}

async fn inspect(pool: &PgPool, raw_url: &str) -> Result<Capabilities, String> {
    let server_version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await
        .map_err(|error| format!("could not read server version: {error}"))?;
    let version_row = sqlx::query("SELECT current_setting('server_version_num')::int AS num")
        .fetch_one(pool)
        .await
        .map_err(|error| format!("could not read server version number: {error}"))?;
    let version_num: i32 = version_row
        .try_get("num")
        .map_err(|error| format!("could not decode server version: {error}"))?;
    let major = version_major(version_num);
    if !supported_major(major) {
        return Err(format!(
            "PostgreSQL {server_version} is older than the supported floor (15); \
             upgrade the server or choose a supported external database"
        ));
    }

    let identity = sqlx::query(
        "SELECT current_database() AS database_name, current_user AS user_name, \
         r.rolsuper, r.rolcreatedb, r.rolcreaterole, r.rolreplication, r.rolbypassrls \
         FROM pg_roles r WHERE r.rolname = current_user",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| format!("could not read role identity: {error}"))?;
    let privileges = sqlx::query(
        "SELECT has_database_privilege(current_database(), 'CONNECT') AS can_connect, \
         has_database_privilege(current_database(), 'CREATE') AS can_create, \
         has_database_privilege(current_database(), 'TEMP') AS can_temp, \
         has_schema_privilege(current_schema(), 'USAGE') AS schema_usage, \
         has_schema_privilege(current_schema(), 'CREATE') AS schema_create",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| format!("could not read database privileges: {error}"))?;
    let extensions = sqlx::query(
        "SELECT EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'pg_trgm') AS installed, \
         EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'pg_trgm') AS available",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| format!("could not read extension state: {error}"))?;
    let ledger: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.schema_migration')::text")
            .fetch_one(pool)
            .await
            .map_err(|error| format!("could not inspect the migration ledger: {error}"))?;
    let ledger_present = ledger.is_some();
    let ssl: bool = sqlx::query_scalar(
        "SELECT COALESCE((SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()), false)",
    )
    .fetch_one(pool)
    .await
    .unwrap_or(false);
    let (inaccessible_tables, inaccessible_sequences) =
        dml_privileges(pool, ledger_present).await?;
    let raw_url = raw_url.to_ascii_lowercase();
    let tls_required = raw_url.contains("sslmode=require")
        || raw_url.contains("sslmode=verify-ca")
        || raw_url.contains("sslmode=verify-full");

    Ok(Capabilities {
        server_version,
        major,
        database: identity.try_get("database_name").unwrap_or_default(),
        user: identity.try_get("user_name").unwrap_or_default(),
        superuser: identity.try_get("rolsuper").unwrap_or(false),
        createdb: identity.try_get("rolcreatedb").unwrap_or(false),
        createrole: identity.try_get("rolcreaterole").unwrap_or(false),
        replication: identity.try_get("rolreplication").unwrap_or(false),
        bypassrls: identity.try_get("rolbypassrls").unwrap_or(false),
        can_connect: privileges.try_get("can_connect").unwrap_or(false),
        can_create: privileges.try_get("can_create").unwrap_or(false),
        can_temp: privileges.try_get("can_temp").unwrap_or(false),
        schema_usage: privileges.try_get("schema_usage").unwrap_or(false),
        schema_create: privileges.try_get("schema_create").unwrap_or(false),
        trigram_installed: extensions.try_get("installed").unwrap_or(false),
        trigram_available: extensions.try_get("available").unwrap_or(false),
        ledger_present,
        ssl,
        tls_required,
        inaccessible_tables,
        inaccessible_sequences,
    })
}

fn version_major(version_num: i32) -> i32 {
    version_num / 10_000
}

fn supported_major(major: i32) -> bool {
    major >= 15
}

async fn dml_privileges(pool: &PgPool, ledger_present: bool) -> Result<(i64, i64), String> {
    if !ledger_present {
        return Ok((0, 0));
    }
    let tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p') \
         AND NOT has_table_privilege(current_user, c.oid, 'SELECT,INSERT,UPDATE,DELETE')",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| format!("could not inspect table privileges: {error}"))?;
    let sequences: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'public' AND c.relkind = 'S' \
         AND NOT has_sequence_privilege(current_user, c.oid, 'USAGE,SELECT')",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| format!("could not inspect sequence privileges: {error}"))?;
    Ok((tables, sequences))
}

fn validate(role: Role, capabilities: &Capabilities) -> Result<(), String> {
    let user = &capabilities.user;
    let database = &capabilities.database;
    if !capabilities.can_connect {
        return Err(format!(
            "{user} cannot CONNECT to {database}; grant CONNECT to the configured role"
        ));
    }
    if capabilities.tls_required && !capabilities.ssl {
        return Err(
            "the connection URL requires TLS but the server reports an unencrypted connection; \
             check sslmode, the server certificate and sslrootcert"
                .to_owned(),
        );
    }
    if !capabilities.trigram_available {
        return Err(
            "pg_trgm is not available on this server; install the contrib package or \
             choose a supported server"
                .to_owned(),
        );
    }
    match role {
        Role::Migration => {
            if !capabilities.schema_create {
                return Err(format!(
                    "{user} cannot create objects in schema current_schema(); grant CREATE \
                     on the Melodee schema to the migration role"
                ));
            }
            if !capabilities.trigram_installed && !capabilities.can_create {
                return Err(format!(
                    "{user} cannot install the trusted pg_trgm extension in {database}; \
                     grant CREATE on the database or pre-create the extension as an administrator"
                ));
            }
        }
        Role::Runtime => {
            if !capabilities.can_temp {
                return Err(format!(
                    "{user} cannot create temporary objects in {database}; grant TEMP"
                ));
            }
            if !capabilities.schema_usage {
                return Err(
                    "the runtime role has no USAGE on schema current_schema(); grant USAGE"
                        .to_owned(),
                );
            }
            if capabilities.superuser
                || capabilities.createdb
                || capabilities.createrole
                || capabilities.replication
                || capabilities.bypassrls
            {
                return Err(format!(
                    "{user} holds cluster-level privileges; the runtime role must be \
                     NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS"
                ));
            }
            if capabilities.ledger_present
                && (capabilities.inaccessible_tables > 0 || capabilities.inaccessible_sequences > 0)
            {
                return Err(format!(
                    "the runtime role is missing DML privileges on {} table(s) and {} \
                     sequence(s) in schema public; re-grant the Melodee runtime privileges",
                    capabilities.inaccessible_tables, capabilities.inaccessible_sequences
                ));
            }
        }
    }
    Ok(())
}

fn report(capabilities: &Capabilities) -> String {
    let mut report = String::new();
    let _ = writeln!(report, "melodee-api db preflight: read-only");
    let _ = writeln!(report, "  server_version: {}", capabilities.server_version);
    let _ = writeln!(report, "  server_major: {}", capabilities.major);
    let _ = writeln!(report, "  database: {}", capabilities.database);
    let _ = writeln!(report, "  user: {}", capabilities.user);
    let _ = writeln!(
        report,
        "  role_attributes: superuser={} createdb={} createrole={} replication={} \
         bypassrls={}",
        capabilities.superuser,
        capabilities.createdb,
        capabilities.createrole,
        capabilities.replication,
        capabilities.bypassrls
    );
    let _ = writeln!(
        report,
        "  privileges: connect={} database_create={} temp={} schema_usage={} \
         schema_create={}",
        capabilities.can_connect,
        capabilities.can_create,
        capabilities.can_temp,
        capabilities.schema_usage,
        capabilities.schema_create
    );
    let _ = writeln!(
        report,
        "  pg_trgm: installed={} available={}",
        capabilities.trigram_installed, capabilities.trigram_available
    );
    let _ = writeln!(
        report,
        "  migration_ledger: {}",
        if capabilities.ledger_present {
            "present"
        } else {
            "absent"
        }
    );
    let _ = writeln!(report, "  tls_in_use: {}", capabilities.ssl);
    if capabilities.ledger_present {
        let _ = writeln!(
            report,
            "  inaccessible_public_tables: {}",
            capabilities.inaccessible_tables
        );
        let _ = writeln!(
            report,
            "  inaccessible_public_sequences: {}",
            capabilities.inaccessible_sequences
        );
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_parse_exactly_and_reject_unknown_values() {
        assert_eq!(Role::parse("migration"), Ok(Role::Migration));
        assert_eq!(Role::parse("runtime"), Ok(Role::Runtime));
        assert!(Role::parse("superuser").is_err());
        assert!(Role::parse("").is_err());
    }

    #[test]
    fn usage_names_both_roles_without_a_connection_string() {
        assert!(USAGE.contains("migration|runtime"));
        assert!(USAGE.contains("MELODEE_DATABASE_URL"));
        assert!(!USAGE.contains("postgres://"));
    }

    #[test]
    fn version_floor_rejects_unsupported_servers() {
        assert_eq!(version_major(140_000), 14);
        assert_eq!(version_major(170_006), 17);
        assert_eq!(version_major(180_003), 18);
        assert!(!supported_major(14));
        assert!(supported_major(15));
        assert!(supported_major(17));
        assert!(supported_major(18));
    }

    fn capabilities() -> Capabilities {
        Capabilities {
            server_version: "18.3".to_owned(),
            major: 18,
            database: "melodee".to_owned(),
            user: "melodee".to_owned(),
            superuser: false,
            createdb: false,
            createrole: false,
            replication: false,
            bypassrls: false,
            can_connect: true,
            can_create: true,
            can_temp: true,
            schema_usage: true,
            schema_create: true,
            trigram_installed: false,
            trigram_available: true,
            ledger_present: false,
            ssl: true,
            tls_required: false,
            inaccessible_tables: 0,
            inaccessible_sequences: 0,
        }
    }

    #[test]
    fn missing_extension_and_permissions_fail_closed() {
        let missing_extension = Capabilities {
            trigram_available: false,
            ..capabilities()
        };
        assert!(validate(Role::Migration, &missing_extension).is_err());
        let no_schema_create = Capabilities {
            schema_create: false,
            ..capabilities()
        };
        assert!(validate(Role::Migration, &no_schema_create).is_err());
        let no_database_create = Capabilities {
            can_create: false,
            ..capabilities()
        };
        assert!(validate(Role::Migration, &no_database_create).is_err());
        let runtime_superuser = Capabilities {
            superuser: true,
            ..capabilities()
        };
        assert!(validate(Role::Runtime, &runtime_superuser).is_err());
        let missing_grants = Capabilities {
            ledger_present: true,
            inaccessible_tables: 2,
            ..capabilities()
        };
        assert!(validate(Role::Runtime, &missing_grants).is_err());
    }
}
