mod account;
mod admin;
mod api;
mod artwork;
mod client;
mod command;
mod config;
mod contract;
mod credentials;
mod device;
mod error;
mod formats;
mod generated;
mod history;
mod io;
mod legacy;
mod legacy_package;
mod legacy_schema;
mod listener;
mod local_metadata;
mod mql;
mod notification;
mod output;
mod playlist;
mod portability;
mod session;
mod share;
mod target;
mod tls;
mod token;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use credentials::StoredCredential;
use error::{CliError, Result};
use output::Output;
use serde_json::{Value, json};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser, Debug)]
#[command(
    name = "melodee",
    version,
    long_version = concat!(
        env!("CARGO_PKG_VERSION"),
        "\nCLI application version: ",
        env!("CARGO_PKG_VERSION"),
        "\nSupported API contract: >=1.0.0 <2.0.0 (URL major 1)",
        "
Pinned contract: 1.20.0"
    ),
    about = "Native command-line client for the Melodee Canonical Music Architecture",
    after_help = "Examples:\n  melodee profile add home --url https://music.example.test\n  melodee auth login --scope catalog.read\n  melodee auth login --method magic-link --email you@example.test\n  melodee search 'Björk' --limit 10\n  melodee playlist create --title Live --kind concert\n  melodee state inspect state.json\n  melodee admin reports catalog -o csv --out catalog.csv\n  melodee admin coverage -o json\n\nJSON is written to stdout; diagnostics and progress go to stderr. See docs/commands.md."
)]
struct Cli {
    /// Output format. Completion scripts are always raw shell text.
    #[arg(long, short = 'o', global = true, value_enum, default_value = "table")]
    output: Output,
    /// Diagnose one local sidecar without a server (same as `metadata parse-sidecar`).
    #[arg(long, value_name = "FILE")]
    parse_sidecar: Option<PathBuf>,
    /// Override XDG configuration path.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Select a stored server profile for server/auth commands.
    #[arg(long, global = true, conflicts_with = "server")]
    profile: Option<String>,
    /// Override the server URL without saving a profile.
    #[arg(long, global = true, conflicts_with = "profile")]
    server: Option<String>,
    /// Read a Personal Access Token (PAT), automation token or native session from a private file (mode 0600).
    #[arg(long, global = true)]
    token_file: Option<PathBuf>,
    /// Explicitly allow non-loopback HTTP for unauthenticated health only.
    /// Authenticated and login operations always require HTTPS off loopback.
    #[arg(long, global = true)]
    allow_http: bool,
    /// Trust an additional PEM certificate bundle (private development CA).
    /// Verification stays enabled; the bundle only adds roots.
    #[arg(long, global = true, value_name = "PEM")]
    ca_file: Option<PathBuf>,
    /// Total HTTP timeout in seconds.
    #[arg(long, global = true, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..=120))]
    timeout_secs: u64,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Manage non-secret server connection profiles.
    Profile {
        #[command(subcommand)]
        command: ProfileCommand,
    },
    /// Report server liveness (not readiness).
    Status,
    /// Check client configuration and server liveness.
    Doctor,
    /// Liveness, contract negotiation and server capabilities.
    Server {
        #[command(subcommand)]
        command: ServerCommand,
    },
    /// Report CLI version and the separately supported API contract.
    Version,
    /// Search native Artists, Releases and Tracks.
    Search {
        /// Plain-text query (at most 200 characters).
        query: String,
        /// Result type: all, artists, releases or tracks.
        #[arg(long = "type", value_name = "TYPE")]
        kind: Option<String>,
        /// Opaque continuation cursor returned by a previous search of the same type.
        #[arg(long)]
        cursor: Option<String>,
        /// Results per group (1–100, server-bound).
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Browse or inspect native Artists.
    Artist {
        #[command(subcommand)]
        command: ArtistCommand,
    },
    /// Browse or inspect native Releases.
    Release {
        #[command(subcommand)]
        command: ReleaseCommand,
    },
    /// Browse or inspect native Tracks.
    Track {
        #[command(subcommand)]
        command: TrackCommand,
    },
    /// List or inspect canonical Track favorites and mutate explicit state.
    Favorite {
        #[command(subcommand)]
        command: FavoriteCommand,
    },
    /// Manage native CLI authentication and stored credentials.
    Auth {
        #[command(subcommand)]
        command: AuthCommand,
    },
    /// Manage account contacts, profile settings, avatars and public profiles.
    Account {
        #[command(subcommand)]
        command: account::AccountCommand,
    },
    /// Browse editorial and listener charts.
    Chart {
        #[command(subcommand)]
        command: ChartCommand,
    },
    /// Retrieve an immutable public artwork variant or owner cover.
    Artwork {
        #[command(subcommand)]
        command: ArtworkCommand,
    },
    /// Administrative, reporting and operational commands.
    Admin {
        #[command(subcommand)]
        command: admin::Command,
    },
    /// Report locally implemented and deferred capabilities.
    Capabilities,
    /// Server-owned MQL registry, validation and execution.
    Mql {
        #[command(subcommand)]
        command: mql::Command,
    },
    /// Manage native static, dynamic and concert playlists.
    Playlist {
        #[command(subcommand)]
        command: playlist::Command,
    },
    /// Validate a local concert set-list draft without resolving tracks.
    Concert {
        #[command(subcommand)]
        command: ValidateCommand,
    },
    /// Inspect or mutate listener-state facts and preferences.
    Listener {
        #[command(subcommand)]
        command: listener::Command,
    },
    /// Automatic playback selection.
    Playback {
        #[command(subcommand)]
        command: PlaybackCommand,
    },
    /// Personal listening history and statistics.
    History {
        #[command(subcommand)]
        command: history::Command,
    },
    /// Export, inspect, preview and apply portable listener state.
    State {
        #[command(subcommand)]
        command: portability::Command,
    },
    /// Explicit, revocable public sharing.
    Share {
        #[command(subcommand)]
        command: share::Command,
    },
    /// Personal notifications and subscriptions (listener scopes or an interactive session).
    Notification {
        #[command(subcommand)]
        command: notification::Command,
    },
    /// Inspect historical state without loading credentials or mutating anything.
    Legacy {
        #[command(subcommand)]
        command: LegacyCommand,
    },
    /// Diagnose local sidecars using the automatic-ingestion metadata engine.
    Metadata {
        #[command(subcommand)]
        command: local_metadata::MetadataCommand,
    },
    /// Generate shell completions to stdout.
    Completion { shell: clap_complete::Shell },
}

#[derive(Subcommand, Debug)]
enum ArtworkCommand {
    /// Retrieve one published JPEG variant into a private file.
    Show {
        artwork_id: String,
        #[arg(long)]
        revision: u32,
        #[arg(long)]
        size: u32,
        #[arg(long)]
        out: PathBuf,
        /// Conditional validator from a previous response (`ETag`).
        #[arg(long)]
        if_none_match: Option<String>,
    },
    /// Retrieve the current primary cover (or built-in placeholder) for an owner into a private file.
    Owner {
        #[arg(value_parser = ["artist", "release", "track", "playlist", "curation"])]
        owner_kind: String,
        owner_id: String,
        #[arg(long)]
        out: PathBuf,
        /// Conditional validator from a previous response (`ETag`).
        #[arg(long)]
        if_none_match: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum ChartCommand {
    /// List available charts.
    List {
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Show one chart by slug.
    Show { slug: String },
}

#[derive(Subcommand, Debug)]
enum ProfileCommand {
    /// Add a named profile. The first profile becomes active.
    Add {
        name: String,
        #[arg(long)]
        url: String,
    },
    /// List saved profiles and the active selection.
    List,
    /// Set the default profile.
    Use { name: String },
    /// Show the selected profile.
    Show { name: Option<String> },
}

#[derive(Subcommand, Debug)]
enum ServerCommand {
    /// Unauthenticated liveness only.
    Health,
    /// Liveness plus pinned-contract negotiation and optional authenticated capabilities.
    Status,
    /// Authenticated server capability discovery.
    Capabilities,
    /// Aggregate catalog counts for the server.
    CatalogStats,
}

#[derive(Subcommand, Debug)]
enum ArtistCommand {
    /// List Artists with bounded keyset pagination.
    List {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one Artist, its aliases and bounded Release page.
    Show {
        id: String,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show normalized Artist relationships (related/similar Artists).
    Relationships { id: String },
}

#[derive(Subcommand, Debug)]
enum ReleaseCommand {
    /// List Releases with bounded keyset pagination.
    List {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one Release and its ordered memberships.
    Show { id: String },
}

#[derive(clap::Args, Debug)]
struct RandomTrackArgs {
    #[arg(long)]
    limit: Option<u32>,
    #[arg(long)]
    seed: Option<String>,
    #[arg(long)]
    cursor: Option<String>,
    #[arg(long)]
    genre: Option<String>,
    #[arg(long)]
    from_year: Option<i16>,
    #[arg(long)]
    to_year: Option<i16>,
    #[arg(long)]
    exclude_disliked: Option<bool>,
    #[arg(long)]
    favorite_only: Option<bool>,
    #[arg(long)]
    min_rating: Option<u8>,
    #[arg(long)]
    rating_source: Option<String>,
    #[arg(long)]
    min_community_rating_count: Option<i64>,
    #[arg(long)]
    exclude_disliked_releases: Option<bool>,
    #[arg(long)]
    exclude_disliked_artists: Option<bool>,
}

#[derive(Subcommand, Debug)]
enum TrackCommand {
    /// List Tracks with bounded keyset pagination.
    List {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one Track and its preferred asset.
    Show { id: String },
    /// Select bounded random Tracks matching listener/catalog filters.
    Random(Box<RandomTrackArgs>),
    /// Stream one playable Track asset to a private local file.
    Stream {
        id: String,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
enum FavoriteCommand {
    /// List the authenticated account's favorite Tracks, Artists or Releases.
    List {
        #[arg(long, value_enum, default_value = "track")]
        kind: listener::ListenerEntityKind,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show favorite state for one Track, Artist or Release.
    Show {
        #[arg(long, value_enum, default_value = "track")]
        kind: listener::ListenerEntityKind,
        id: String,
    },
    /// Explicitly add a favorite Track, Artist or Release.
    Add {
        #[arg(long, value_enum, default_value = "track")]
        kind: listener::ListenerEntityKind,
        id: String,
    },
    /// Explicitly remove a favorite Track, Artist or Release.
    Remove {
        #[arg(long, value_enum, default_value = "track")]
        kind: listener::ListenerEntityKind,
        id: String,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum LoginMethod {
    /// Scoped, non-refreshable 30-day automation credential (device grant).
    Device,
    /// Rotating interactive native session obtained from a magic link.
    MagicLink,
}

#[derive(Subcommand, Debug)]
enum AuthCommand {
    /// Authenticate: device grant (automation) or magic link (interactive session).
    Login {
        /// Authentication method. The device grant never yields a refreshable session.
        #[arg(long, value_enum, default_value = "device")]
        method: LoginMethod,
        /// Requested upstream scope for the device grant; repeat or comma-separate.
        /// Defaults to the least-privilege `catalog.read`.
        #[arg(long = "scope", value_delimiter = ',')]
        scopes: Vec<String>,
        /// Registered public device client id (device method only).
        #[arg(long, default_value = device::DEFAULT_CLIENT_ID)]
        client_id: String,
        /// Email address that receives the magic link (magic-link method only).
        #[arg(long)]
        email: Option<String>,
        /// Optional client binding to present at confirmation.
        #[arg(long)]
        binding: Option<String>,
        /// Private file containing the one-time 64-hex magic-link token.
        /// When omitted, the token is read from stdin.
        #[arg(long)]
        link_token_file: Option<PathBuf>,
    },
    /// Revoke the stored credential through the API and remove it locally.
    Logout {
        /// Remove only the local credential; the server credential remains active.
        #[arg(long)]
        local_only: bool,
    },
    /// Report local authentication and optionally verify it with the server.
    Status {
        /// Contact the server (`GET /api/v1/auth/principal` and `capabilities`) to verify the credential.
        #[arg(long)]
        verify: bool,
    },
    /// Inspect effective principal, capabilities and PAT scopes from the server (`GET /api/v1/auth/principal`).
    Whoami,
    /// Revoke the active Personal Access Token (PAT) / automation credential through `DELETE /api/v1/auth/automation-tokens/self`.
    RevokeSelf {
        /// Confirm immediate revocation of the current credential.
        #[arg(long)]
        yes: bool,
    },
    /// Rotate the stored interactive session once (automation credentials are not refreshable).
    Refresh,
    /// Discover enabled authentication methods and operator prerequisites.
    Methods,
    /// Complete one-time installation bootstrap and store the native session.
    Bootstrap {
        /// Private file containing the 64-hex bootstrap code.
        #[arg(long)]
        code_file: PathBuf,
    },
    /// Accept an account invitation and store the issued native session.
    AcceptInvitation {
        /// Private file containing the one-time invitation token.
        #[arg(long)]
        invitation_token_file: PathBuf,
    },
    /// Manage interactive sessions/devices.
    Sessions {
        #[command(subcommand)]
        command: account::SessionsCommand,
    },
    /// Manage enrolled email contacts and verification.
    Contacts {
        #[command(subcommand)]
        command: account::ContactsCommand,
    },
    /// Manage linked external identities.
    Identities {
        #[command(subcommand)]
        command: account::IdentitiesCommand,
    },
    /// Manage passkey metadata and revocation (ceremonies remain browser-owned).
    Passkeys {
        #[command(subcommand)]
        command: account::PasskeysCommand,
    },
    /// Manage scoped automation credentials / Personal Access Tokens (PATs; interactive session required).
    Automation {
        #[command(subcommand)]
        command: account::AutomationCommand,
    },
    /// Manage OpenSubsonic/Jellyfin compatibility credentials.
    Compatibility {
        #[command(subcommand)]
        command: account::CompatibilityCommand,
    },
}

#[derive(Subcommand, Debug)]
enum PlaybackCommand {
    /// Select deterministic automatic-playback candidates.
    Autoplay {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        seed: Option<String>,
    },
    /// Report one explicit play event for central qualification.
    Report {
        #[arg(long)]
        track: String,
        /// Client-generated event id, stable across retries.
        #[arg(long)]
        event_id: String,
        #[arg(long)]
        played_ms: u64,
        #[arg(long, value_parser = ["completed", "skipped", "interrupted", "unknown"])]
        completion: String,
        /// Client occurrence instant in epoch milliseconds.
        #[arg(long)]
        occurred_at_millis: Option<u64>,
    },
    /// Update live playback presence state for an active listening occurrence.
    PresenceSet {
        #[arg(long)]
        track_id: String,
        #[arg(long)]
        playback_id: String,
        #[arg(long)]
        position_ms: u64,
        #[arg(long)]
        played_ms: u64,
        #[arg(long, value_parser = ["playing", "paused"])]
        state: String,
    },
    /// Clear live playback presence state.
    PresenceClear {
        #[arg(long)]
        track_id: Option<String>,
        #[arg(long)]
        playback_id: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum ValidateCommand {
    Validate { file: PathBuf },
}

#[derive(Subcommand, Debug)]
enum LegacyCommand {
    /// Count rows and validate archive structure only; no manifest verification.
    Inspect { file: PathBuf },
    /// Verify schema-1 manifest checksums/counts, row schema and evidence links.
    Verify { file: PathBuf },
}

fn resolve_target(cli: &Cli) -> Result<target::Target> {
    target::resolve(
        cli.config.as_deref(),
        cli.profile.as_deref(),
        cli.server.as_deref(),
        cli.allow_http,
    )
}

fn explicit_token(cli: &Cli) -> Result<Option<token::Token>> {
    token::resolve(cli.token_file.as_deref())
}

fn stored_credential(cli: &Cli, target: &target::Target) -> Result<Option<StoredCredential>> {
    let store = credentials::Store::system()?;
    let Some(credential) = store.load(target.profile_name(), target.server_url())? else {
        return Ok(None);
    };
    if credential.is_expired() {
        return Err(CliError::new(
            "AUTH_EXPIRED",
            6,
            if credential.is_session() {
                "stored interactive session expired; run `melodee auth login --method magic-link`"
            } else {
                "stored automation credential expired; run `melodee auth login`"
            },
        ));
    }
    if credential.is_session() {
        Ok(Some(session::refresh_if_needed(
            target,
            &store,
            credential,
            cli.timeout_secs,
        )?))
    } else {
        Ok(Some(credential))
    }
}

fn resolved_token(cli: &Cli, target: &target::Target) -> Result<Option<token::Token>> {
    if let Some(token) = explicit_token(cli)? {
        return Ok(Some(token));
    }
    stored_credential(cli, target)?
        .map(|credential| credential.token())
        .transpose()
}

fn connection(cli: &Cli) -> Result<client::ApiClient> {
    let target = resolve_target(cli)?;
    let token = resolved_token(cli, &target)?;
    client::ApiClient::new(target.base, token, cli.timeout_secs)
}

fn public_connection(cli: &Cli) -> Result<client::ApiClient> {
    let target = resolve_target(cli)?;
    client::ApiClient::new(target.base, None, cli.timeout_secs)
}

fn auth_login(
    cli: &Cli,
    method: LoginMethod,
    scopes: &[String],
    client_id: &str,
    email: Option<&str>,
    binding: Option<&str>,
    link_token_file: Option<&std::path::Path>,
) -> Result<Value> {
    if token::source(cli.token_file.as_deref()).is_some() {
        return Err(CliError::config(
            "an explicit token source is active; unset MELODEE_AUTOMATION_TOKEN/--token-file before auth login",
        ));
    }
    let target = resolve_target(cli)?;
    let api = client::ApiClient::new(target.base.clone(), None, cli.timeout_secs)?;
    let store = credentials::Store::system()?;
    match method {
        LoginMethod::Device => {
            if email.is_some() || binding.is_some() || link_token_file.is_some() {
                return Err(CliError::input(
                    "--email, --binding and --link-token-file apply only to --method magic-link",
                ));
            }
            device::login(
                &target,
                &api,
                &store,
                &device::LoginOptions {
                    scopes: scopes.to_vec(),
                    client_id: client_id.to_owned(),
                    timeout_secs: cli.timeout_secs,
                },
            )
        }
        LoginMethod::MagicLink => {
            if !scopes.is_empty() {
                return Err(CliError::input(
                    "--scope applies only to the device automation grant; an interactive session carries account rights",
                ));
            }
            let email =
                email.ok_or_else(|| CliError::input("--method magic-link requires --email"))?;
            session::login_magic_link(
                &target,
                &store,
                &api,
                &session::MagicLinkOptions {
                    email: email.to_owned(),
                    binding: binding.map(str::to_owned),
                    link_token_file: link_token_file.map(std::path::Path::to_path_buf),
                },
            )
        }
    }
}

fn auth_accept_invitation(cli: &Cli, token_file: &std::path::Path) -> Result<Value> {
    if token::source(cli.token_file.as_deref()).is_some() {
        return Err(CliError::config(
            "an explicit token source is active; unset MELODEE_AUTOMATION_TOKEN/--token-file before accepting an invitation",
        ));
    }
    let target = resolve_target(cli)?;
    if target.base.scheme() == "http" && !api::is_loopback(&target.base) {
        return Err(CliError::config(
            "invitation acceptance requires HTTPS on a non-loopback server",
        ));
    }
    let store = credentials::Store::system()?;
    store.preflight()?;
    let token = command::read_private_text(token_file, 8 * 1024)?;
    let token = token.trim();
    if token.is_empty() || token.len() > 4_096 || token.chars().any(char::is_control) {
        return Err(CliError::input(
            "invitation token file must contain one bounded token",
        ));
    }
    let client = client::ApiClient::new(target.base.clone(), None, cli.timeout_secs)?;
    let session = client.accept_invitation(token)?;
    let bearer = session.validate()?;
    let credential = StoredCredential::new_session(
        target.server_url().to_owned(),
        target.profile.clone(),
        bearer,
        session.account_id.clone(),
        session.rotate_at_millis,
        session.session_expires_at_millis,
        "invitation".to_owned(),
    );
    store.save(target.profile_name(), target.server_url(), &credential)?;
    Ok(session::report(&target, &credential, store.label()))
}

fn auth_logout(cli: &Cli, local_only: bool) -> Result<Value> {
    if token::source(cli.token_file.as_deref()).is_some() {
        return Err(CliError::config(
            "explicit tokens are not managed by auth logout; unset the token source",
        ));
    }
    let target = resolve_target(cli)?;
    let store = credentials::Store::system()?;
    let Some(credential) = store.load(target.profile_name(), target.server_url())? else {
        return Err(CliError::input(
            "no stored credential exists for this server/profile",
        ));
    };
    if credential.is_session() {
        if local_only {
            let removed = store.delete(target.profile_name(), target.server_url())?;
            return Ok(json!({
                "remote_revoked": false,
                "local_removed": removed,
                "credential_type": "session",
                "server_url": target.server_url(),
                "profile": target.profile_name(),
                "storage": store.label(),
                "warning": "local-only logout did not revoke the session on the server"
            }));
        }
        return session::logout_session(&target, &store, &credential, cli.timeout_secs);
    }
    device::logout(&target, &store, local_only, |token| {
        client::ApiClient::new(target.base.clone(), Some(token.clone()), cli.timeout_secs)?
            .revoke_self()
    })
}

pub(crate) fn verify_credential_report(
    value: &mut Value,
    client: &client::ApiClient,
) -> Result<()> {
    match client.principal() {
        Ok(principal) => {
            value["verified"] = json!(true);
            value["account_id"] = principal["accountId"].clone();
            value["display_name"] = principal["displayName"].clone();
            value["capabilities"] = principal["capabilities"].clone();
            value["automation_scopes"] = principal["automationScopes"].clone();
            value["principal"] = principal;
            if let Ok(capabilities) = client.capabilities() {
                value["server_capabilities"] = serialized(capabilities)?;
            }
        }
        Err(error) => {
            value["verified"] = json!(false);
            value["verification_error"] = json!({
                "code": error.code,
                "server_code": error.server_code,
                "http_status": error.http_status
            });
        }
    }
    Ok(())
}

fn auth_whoami(cli: &Cli) -> Result<Value> {
    connection(cli)?
        .principal()
        .map_err(command::forbidden_context)
}

fn auth_revoke_self(cli: &Cli, yes: bool) -> Result<Value> {
    command::confirm(
        "revoke current automation token (PAT)",
        "current credential",
        yes,
    )?;
    if let Some(source) = token::source(cli.token_file.as_deref()) {
        connection(cli)?
            .revoke_self()
            .map_err(command::forbidden_context)?;
        return Ok(json!({
            "revoked": true,
            "self": true,
            "source": source
        }));
    }
    let target = resolve_target(cli)?;
    let store = credentials::Store::system()?;
    let Some(credential) = store.load(target.profile_name(), target.server_url())? else {
        return Err(CliError::input(
            "no active token or stored credential exists for this server/profile",
        ));
    };
    if credential.is_session() {
        return Err(CliError::config(
            "auth revoke-self applies to scoped automation tokens (PATs); use `melodee auth logout` for interactive sessions",
        ));
    }
    device::logout(&target, &store, false, |token| {
        client::ApiClient::new(target.base.clone(), Some(token.clone()), cli.timeout_secs)?
            .revoke_self()
    })
}

fn auth_status(cli: &Cli, verify: bool) -> Result<Value> {
    let target = resolve_target(cli)?;
    if let Some(source) = token::source(cli.token_file.as_deref()) {
        let token = explicit_token(cli)?.expect("source implies a token");
        let mut value = json!({
            "authenticated": true,
            "source": source,
            "credential_type": "explicit",
            "server_url": target.server_url(),
            "profile": target.profile_name(),
            "storage": "explicit",
            "account_id": Value::Null,
            "account_id_source": "run with --verify or `melodee auth whoami` to query /api/v1/auth/principal"
        });
        if verify {
            let client =
                client::ApiClient::new(target.base.clone(), Some(token), cli.timeout_secs)?;
            verify_credential_report(&mut value, &client)?;
        }
        return Ok(value);
    }
    let store = credentials::Store::system()?;
    let Some(credential) = store.load(target.profile_name(), target.server_url())? else {
        return Ok(json!({
            "authenticated": false,
            "source": "none",
            "server_url": target.server_url(),
            "profile": target.profile_name(),
            "storage": store.label()
        }));
    };
    if credential.is_session() {
        let mut value = session::report(&target, &credential, store.label());
        if credential.is_expired() {
            value["authenticated"] = json!(false);
            value["expired"] = json!(true);
        }
        if verify {
            let client = client::ApiClient::new(
                target.base.clone(),
                Some(credential.token()?),
                cli.timeout_secs,
            )?;
            verify_credential_report(&mut value, &client)?;
        }
        return Ok(value);
    }
    device::status(&target, &store, cli.timeout_secs, verify)
}

fn auth_refresh(cli: &Cli) -> Result<Value> {
    if token::source(cli.token_file.as_deref()).is_some() {
        return Err(CliError::config(
            "an explicit token is not a stored interactive session and cannot be refreshed",
        ));
    }
    let target = resolve_target(cli)?;
    let store = credentials::Store::system()?;
    let Some(credential) = store.load(target.profile_name(), target.server_url())? else {
        return Err(CliError::input(
            "no stored credential exists for this server/profile",
        ));
    };
    let updated = session::refresh(&target, &store, &credential, cli.timeout_secs)?;
    Ok(session::report(&target, &updated, store.label()))
}

fn serialized(value: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|_| CliError::contract("cannot serialize the API response"))
}

fn contract_report(probe: &client::OpenApiProbe) -> Value {
    json!({
        "pinned_version": contract::CONTRACT_VERSION,
        "pinned_sha256": contract::CONTRACT_SHA256,
        "pinned_api_major": contract::API_MAJOR,
        "supported_api_contract": contract::SUPPORTED_API_CONTRACT,
        "server_version": probe.document.info.version,
        "api_major": probe.document.api_major,
        "header_version": probe.header_version,
        "etag": probe.etag,
        "compatible": true
    })
}

fn server_status(cli: &Cli) -> Result<Value> {
    let target = resolve_target(cli)?;
    let token = resolved_token(cli, &target)?;
    let authenticated = token.is_some();
    let client = client::ApiClient::new(target.base.clone(), token, cli.timeout_secs)?;
    let liveness = client.liveness()?;
    let probe = client.openapi()?;
    let mut value = json!({
        "server_url": target.server_url(),
        "liveness": liveness,
        "contract": contract_report(&probe),
        "authenticated": false,
        "capabilities": Value::Null,
        "scope": "liveness_and_contract",
        "readiness_verified": false
    });
    if authenticated {
        let capabilities = client.connect()?;
        value["authenticated"] = json!(true);
        value["capabilities"] = serialized(capabilities)?;
    }
    Ok(value)
}

fn server_capabilities(cli: &Cli) -> Result<Value> {
    let target = resolve_target(cli)?;
    let token = resolved_token(cli, &target)?;
    let client = client::ApiClient::new(target.base.clone(), token, cli.timeout_secs)?;
    let probe = client.openapi()?;
    let capabilities = client.connect()?;
    Ok(json!({
        "server_url": target.server_url(),
        "contract": contract_report(&probe),
        "capabilities": serialized(capabilities)?,
        "authenticated": true
    }))
}

fn liveness(cli: &Cli, doctor: bool) -> Result<Value> {
    let target = resolve_target(cli)?;
    let health = api::health(&target.base, cli.timeout_secs)?;
    let mut value = json!({"status":health.status,"service":health.service,"version":health.version,
        "server_url":target.server_url(),"scope":"liveness_only","readiness_verified":false});
    if doctor {
        value["connection_config_valid"] = json!(true);
        let (backend, available, detail) = match credentials::Store::system() {
            Ok(store) => match store.preflight() {
                Ok(()) => (store.label(), true, Value::Null),
                Err(error) => (store.label(), false, json!(error.message)),
            },
            Err(error) => ("unavailable", false, json!(error.message)),
        };
        value["credential_store"] = json!({
            "backend": backend,
            "available": available,
            "detail": detail,
            "plaintext_fallback": false
        });
        value["authentication_verified"] = json!(false);
        value["openapi_negotiated"] = json!(false);
        value["cli_version"] = json!(env!("CARGO_PKG_VERSION"));
        if let Some(token) = resolved_token(cli, &target)? {
            let client =
                client::ApiClient::new(target.base.clone(), Some(token), cli.timeout_secs)?;
            let probe = client.openapi()?;
            let capabilities = client.connect()?;
            value["contract"] = contract_report(&probe);
            value["capabilities"] = serialized(capabilities)?;
            value["authentication_verified"] = json!(true);
            value["openapi_negotiated"] = json!(true);
        }
    }
    Ok(value)
}

fn version_report() -> Value {
    json!({
        "cli_version": env!("CARGO_PKG_VERSION"),
        "release_channel": "release-candidate",
        "api_contract": contract::CONTRACT_VERSION,
        "supported_api_contract": contract::SUPPORTED_API_CONTRACT,
        "api_major": contract::API_MAJOR,
        "pinned_contract_sha256": contract::CONTRACT_SHA256
    })
}

enum Outcome {
    Done,
    Exit(u8),
    Report { value: Value, exit: u8 },
}

/// Convert a command-group outcome into a plain value, early-returning for
/// streamed/written or explicitly exiting reports.
macro_rules! value_or_return {
    ($outcome:expr) => {
        match $outcome {
            command::Outcome::Report(value) => value,
            command::Outcome::ReportExit(value, exit) => {
                return Ok(Outcome::Report { value, exit });
            }
            command::Outcome::Done | command::Outcome::Written => return Ok(Outcome::Done),
        }
    };
}

fn track_random(client: &client::ApiClient, args: &RandomTrackArgs) -> Result<Value> {
    let mut query = Vec::new();
    if let Some(limit) = args.limit {
        query.push(("limit".to_owned(), limit.to_string()));
    }
    if let Some(seed) = &args.seed {
        query.push(("seed".to_owned(), seed.clone()));
    }
    if let Some(cursor) = &args.cursor {
        query.push(("cursor".to_owned(), cursor.clone()));
    }
    if let Some(genre) = &args.genre {
        query.push(("genre".to_owned(), genre.clone()));
    }
    if let Some(from_year) = args.from_year {
        query.push(("fromYear".to_owned(), from_year.to_string()));
    }
    if let Some(to_year) = args.to_year {
        query.push(("toYear".to_owned(), to_year.to_string()));
    }
    if let Some(exclude_disliked) = args.exclude_disliked {
        query.push(("excludeDisliked".to_owned(), exclude_disliked.to_string()));
    }
    if let Some(favorite_only) = args.favorite_only {
        query.push(("favoriteOnly".to_owned(), favorite_only.to_string()));
    }
    if let Some(min_rating) = args.min_rating {
        if !(1..=5).contains(&min_rating) {
            return Err(CliError::input("min-rating must be between 1 and 5"));
        }
        query.push(("minRating".to_owned(), min_rating.to_string()));
    }
    if let Some(rating_source) = &args.rating_source {
        query.push(("ratingSource".to_owned(), rating_source.clone()));
    }
    if let Some(min_count) = args.min_community_rating_count {
        query.push(("minCommunityRatingCount".to_owned(), min_count.to_string()));
    }
    if let Some(v) = args.exclude_disliked_releases {
        query.push(("excludeDislikedReleases".to_owned(), v.to_string()));
    }
    if let Some(v) = args.exclude_disliked_artists {
        query.push(("excludeDislikedArtists".to_owned(), v.to_string()));
    }
    command::call(client, "GET", "api/v1/tracks/random", &query, None)
}

fn track_stream(client: &client::ApiClient, id: &str, out: &std::path::Path) -> Result<Value> {
    let response = client.admin_stream(
        &format!("api/v1/tracks/{}/stream", command::public_id(id)?),
        &[],
        "*/*",
    )?;
    command::write_stream(response, Some(out))?;
    Ok(json!({
        "track_id": id,
        "path": output::safe_text(&out.display().to_string()),
        "written": true
    }))
}

fn playback_presence_set(
    client: &client::ApiClient,
    track_id: &str,
    playback_id: &str,
    position_ms: u64,
    played_ms: u64,
    state: &str,
) -> Result<Value> {
    if position_ms > 86_400_000 || played_ms > 86_400_000 {
        return Err(CliError::input(
            "position-ms and played-ms must be at most 86400000",
        ));
    }
    let body = json!({
        "trackId": command::public_id(track_id)?,
        "playbackId": command::public_id(playback_id)?,
        "positionMs": position_ms,
        "playedMs": played_ms,
        "state": state
    });
    let value = command::call(client, "PUT", "api/v1/playback/presence", &[], Some(&body))?;
    Ok(if value.is_null() { body } else { value })
}

fn playback_presence_clear(
    client: &client::ApiClient,
    track_id: Option<&str>,
    playback_id: Option<&str>,
) -> Result<Value> {
    let mut query = Vec::new();
    if let Some(id) = track_id {
        query.push(("trackId".to_owned(), command::public_id(id)?.to_owned()));
    }
    if let Some(id) = playback_id {
        query.push(("playbackId".to_owned(), command::public_id(id)?.to_owned()));
    }
    let value = command::call(client, "DELETE", "api/v1/playback/presence", &query, None)?;
    Ok(if value.is_null() {
        json!({"cleared": true})
    } else {
        value
    })
}

fn favorite_list_page(
    client: &client::ApiClient,
    kind: listener::ListenerEntityKind,
    limit: Option<u32>,
    cursor: Option<&str>,
    max_page_size: u32,
) -> Result<Value> {
    let effective = limit.unwrap_or(25);
    if effective == 0 || effective > max_page_size {
        return Err(CliError::input(format!(
            "limit must be between 1 and {max_page_size}"
        )));
    }
    if kind == listener::ListenerEntityKind::Track {
        let page = client.list_favorites(limit, cursor, max_page_size)?;
        return Ok(json!({
            "kind": "favorite",
            "limit": effective,
            "items": page.items,
            "next_cursor": page.next_cursor
        }));
    }
    let mut query = vec![("limit".to_owned(), effective.to_string())];
    if let Some(cursor) = cursor {
        query.push(("cursor".to_owned(), cursor.to_owned()));
    }
    let page = command::call(
        client,
        "GET",
        &format!("api/v1/favorites/{}", kind.path_segment()),
        &query,
        None,
    )?;
    Ok(json!({
        "kind": kind.label(),
        "limit": effective,
        "items": page["items"],
        "next_cursor": page["nextCursor"]
    }))
}

fn execute(cli: &Cli) -> Result<Outcome> {
    if cli.parse_sidecar.is_some() || matches!(cli.command, Some(Command::Metadata { .. })) {
        return local_metadata::execute(cli);
    }
    let Some(command) = &cli.command else {
        return Err(CliError::usage(
            "a command is required; use `melodee --help` or `melodee metadata --help`",
        ));
    };
    let value = match command {
        Command::Profile { command } => {
            if cli.profile.is_some() || cli.server.is_some() || cli.token_file.is_some() {
                return Err(CliError::config(
                    "--profile, --server and --token-file apply only to server commands",
                ));
            }
            let path = config::path(cli.config.as_deref())?;
            match command {
                ProfileCommand::Add { name, url } => {
                    let config = config::update(&path, |c| {
                        c.add(name.clone(), url.clone(), cli.allow_http)
                    })?;
                    json!({"added":name,"active":config.active})
                }
                ProfileCommand::List => {
                    let config = config::Config::load(&path)?;
                    json!({"active":config.active,"profiles":config.profiles})
                }
                ProfileCommand::Use { name } => {
                    let config = config::update(&path, |c| c.select(name.clone()))?;
                    json!({"active":config.active})
                }
                ProfileCommand::Show { name } => {
                    let config = config::Config::load(&path)?;
                    let profile = config.resolve(name.as_deref())?;
                    json!({"name":name.as_deref().or(config.active.as_deref()),"profile":profile})
                }
            }
        }
        Command::Status => liveness(cli, false)?,
        Command::Server { command } => match command {
            ServerCommand::Health => liveness(cli, false)?,
            ServerCommand::Status => server_status(cli)?,
            ServerCommand::Capabilities => server_capabilities(cli)?,
            ServerCommand::CatalogStats => {
                command::call(&connection(cli)?, "GET", "api/v1/stats/catalog", &[], None)?
            }
        },
        Command::Doctor => liveness(cli, true)?,
        Command::Version => version_report(),
        Command::Auth { command } => match command {
            AuthCommand::Login {
                method,
                scopes,
                client_id,
                email,
                binding,
                link_token_file,
            } => auth_login(
                cli,
                *method,
                scopes,
                client_id,
                email.as_deref(),
                binding.as_deref(),
                link_token_file.as_deref(),
            )?,
            AuthCommand::Logout { local_only } => auth_logout(cli, *local_only)?,
            AuthCommand::Status { verify } => auth_status(cli, *verify)?,
            AuthCommand::Whoami => auth_whoami(cli)?,
            AuthCommand::RevokeSelf { yes } => auth_revoke_self(cli, *yes)?,
            AuthCommand::Refresh => auth_refresh(cli)?,
            AuthCommand::Methods => account::methods(&public_connection(cli)?)?,
            AuthCommand::Bootstrap { code_file } => {
                let target = resolve_target(cli)?;
                let store = credentials::Store::system()?;
                account::bootstrap(&target, &store, code_file, cli.timeout_secs)?
            }
            AuthCommand::AcceptInvitation {
                invitation_token_file,
            } => auth_accept_invitation(cli, invitation_token_file)?,
            AuthCommand::Sessions { command } => {
                value_or_return!(account::sessions(command, &connection(cli)?)?)
            }
            AuthCommand::Contacts { command } => {
                value_or_return!(account::contacts(command, &connection(cli)?)?)
            }
            AuthCommand::Identities { command } => {
                value_or_return!(account::identities(command, &connection(cli)?)?)
            }
            AuthCommand::Passkeys { command } => {
                value_or_return!(account::passkeys(command, &connection(cli)?)?)
            }
            AuthCommand::Automation { command } => {
                value_or_return!(account::automation(command, &connection(cli)?)?)
            }
            AuthCommand::Compatibility { command } => {
                value_or_return!(account::compatibility(command, &connection(cli)?)?)
            }
        },
        Command::Account { command } => value_or_return!(account::account_command(
            command,
            || connection(cli),
            || public_connection(cli)
        )?),
        Command::Chart { command } => {
            let client = connection(cli)?;
            match command {
                ChartCommand::List { limit } => {
                    let mut query = Vec::new();
                    if let Some(limit) = limit {
                        query.push(("limit".to_owned(), limit.to_string()));
                    }
                    command::call(&client, "GET", "api/v1/charts", &query, None)?
                }
                ChartCommand::Show { slug } => command::call(
                    &client,
                    "GET",
                    &format!("api/v1/charts/{}", command::segment(slug)?),
                    &[],
                    None,
                )?,
            }
        }
        Command::Artwork { command } => match command {
            ArtworkCommand::Show {
                artwork_id,
                revision,
                size,
                out,
                if_none_match,
            } => {
                let client = public_connection(cli)?;
                artwork::show(
                    &client,
                    artwork_id,
                    *revision,
                    *size,
                    out,
                    if_none_match.as_deref(),
                )?
            }
            ArtworkCommand::Owner {
                owner_kind,
                owner_id,
                out,
                if_none_match,
            } => {
                let client = public_connection(cli)?;
                artwork::owner(&client, owner_kind, owner_id, out, if_none_match.as_deref())?
            }
        },
        Command::Admin { command } => {
            if matches!(command, admin::Command::Coverage) {
                admin::coverage()
            } else {
                let client = connection(cli)?;
                match admin::run(command, &client, cli.output)? {
                    admin::Outcome::Report(value) => value,
                    admin::Outcome::Done | admin::Outcome::Written => return Ok(Outcome::Done),
                }
            }
        }
        Command::Capabilities => {
            json!({
                "cli_version": env!("CARGO_PKG_VERSION"),
                "api_contract": contract::CONTRACT_VERSION,
                "supported_api_contract": contract::SUPPORTED_API_CONTRACT,
                "scope": "c0_c7_native_client",
                "implemented": [
                    "profiles","liveness","doctor","server_status","server_capabilities","openapi_contract_negotiation",
                    "catalog_search","artist_browsing","release_browsing_and_inspection","track_browsing_and_inspection",
                    "favorite_listing_inspection_add_remove","device_authorization_login","magic_link_session_login",
                    "session_refresh","secure_credential_store","logout_and_self_revoke","profile_credential_isolation",
                    "reports_json_csv","report_snapshots","job_controls","job_schedules","job_inventory","job_events_sse",
                    "storage_volumes","storage_asset_inventory","inbound_inventory","inbound_review_diagnostics","storage_moves_quarantine",
                    "catalog_admin_locks_reviews_merge_split","corrections_legacy_quality","provider_circuits","artwork_admin",
                    "public_artwork_variant","owner_artwork_delivery","admin_account_lifecycle","admin_account_capabilities","admin_metrics",
                    "mql_fields_validate_execute","static_dynamic_concert_playlists","playlist_import_export","playlist_occurrences",
                    "listener_ratings_dislikes","artist_release_listener_state_and_pins","listener_preferences","genre_registry_and_exclusions","autoplay_selection","playback_presence",
                    "track_random_and_stream","artist_relationships","charts","catalog_stats",
                    "user_state_export_inspect_preview_apply","unresolved_reference_review","listening_history","listening_statistics",
                    "public_sharing","personal_notifications","notification_subscriptions","automation_credentials","pat_whoami_verify_and_revoke_self",
                    "account_contacts","account_profile_settings_and_avatar","public_profiles",
                    "compatibility_credentials","session_passkey_identity_management","local_playlist_draft_validation",
                    "local_concert_draft_validation","legacy_structural_inspection","legacy_schema1_verification","shell_completion"
                ],
                "listener_automation_scopes": ["listener.read", "listener.write"],
                "provider_automation_scopes": ["providers.read", "providers.write"],
                "interactive_session_required": [
                    "automation_credentials","compatibility_credentials",
                    "session_passkey_identity_management"
                ],
                "browser_owned": [
                    "magic_link_request_confirmation_ui","passkey_registration_and_assertion_ceremonies",
                    "google_browser_callback","device_approval_ui","bootstrap_ui","contact_enrollment_ui","password_recovery_ui"
                ],
                "deferred": [
                    "google_native_sign_in_requires_external_google_sdk","webauthn_ceremony_in_cli",
                    "canonical_resolution_by_client","cross_account_statistics"
                ],
                "server_capabilities_discovered": false
            })
        }
        Command::Search {
            query,
            kind,
            cursor,
            limit,
        } => {
            if query.trim().is_empty() || query.chars().count() > 200 {
                return Err(CliError::input(
                    "search query must contain 1–200 characters",
                ));
            }
            if let Some(kind) = kind
                && !matches!(kind.as_str(), "all" | "artists" | "releases" | "tracks")
            {
                return Err(CliError::input(
                    "--type must be all, artists, releases or tracks",
                ));
            }
            if cursor.is_some() && kind.as_deref().is_none_or(|kind| kind == "all") {
                return Err(CliError::input(
                    "--cursor requires --type artists, releases or tracks",
                ));
            }
            let client = connection(cli)?;
            let capabilities = client.connect()?;
            let effective = limit.unwrap_or(25);
            let results = client.search(
                query,
                kind.as_deref(),
                cursor.as_deref(),
                *limit,
                capabilities.max_page_size,
            )?;
            json!({
                "query": query,
                "type": kind.as_deref().unwrap_or("all"),
                "limit": effective,
                "artists": results.artists,
                "releases": results.releases,
                "tracks": results.tracks,
                "nextCursors": results.next_cursors
            })
        }
        Command::Artist { command } => match command {
            ArtistCommand::List { limit, cursor } => {
                let client = connection(cli)?;
                let capabilities = client.connect()?;
                let page = client.artists(*limit, cursor.as_deref(), capabilities.max_page_size)?;
                json!({
                    "kind": "artist",
                    "limit": limit.unwrap_or(25),
                    "items": page.items,
                    "next_cursor": page.next_cursor
                })
            }
            ArtistCommand::Show { id, limit, cursor } => {
                let client = connection(cli)?;
                let capabilities = client.connect()?;
                let value = client.artist_detail(
                    id,
                    *limit,
                    cursor.as_deref(),
                    capabilities.max_page_size,
                )?;
                json!({"kind": "artist_detail", "artist": value})
            }
            ArtistCommand::Relationships { id } => command::call(
                &connection(cli)?,
                "GET",
                &format!("api/v1/artists/{}/relationships", command::public_id(id)?),
                &[],
                None,
            )?,
        },
        Command::Release { command } => match command {
            ReleaseCommand::List { limit, cursor } => {
                let client = connection(cli)?;
                let capabilities = client.connect()?;
                let page =
                    client.releases(*limit, cursor.as_deref(), capabilities.max_page_size)?;
                json!({
                    "kind": "release",
                    "limit": limit.unwrap_or(25),
                    "items": page.items,
                    "next_cursor": page.next_cursor
                })
            }
            ReleaseCommand::Show { id } => {
                let client = connection(cli)?;
                let _ = client.connect()?;
                let detail = client.release(id)?;
                json!({"release": detail.release, "tracks": detail.tracks})
            }
        },
        Command::Track { command } => match command {
            TrackCommand::List { limit, cursor } => {
                let client = connection(cli)?;
                let capabilities = client.connect()?;
                let page = client.tracks(*limit, cursor.as_deref(), capabilities.max_page_size)?;
                json!({
                    "kind": "track",
                    "limit": limit.unwrap_or(25),
                    "items": page.items,
                    "next_cursor": page.next_cursor
                })
            }
            TrackCommand::Show { id } => {
                let client = connection(cli)?;
                let _ = client.connect()?;
                let detail = client.track(id)?;
                json!({
                    "track": detail.track,
                    "preferred_asset": detail.preferred_asset
                })
            }
            TrackCommand::Random(args) => track_random(&connection(cli)?, args.as_ref())?,
            TrackCommand::Stream { id, out } => track_stream(&connection(cli)?, id, out)?,
        },
        Command::Favorite { command } => match command {
            FavoriteCommand::List {
                kind,
                limit,
                cursor,
            } => {
                let client = connection(cli)?;
                let capabilities = client.connect()?;
                favorite_list_page(
                    &client,
                    *kind,
                    *limit,
                    cursor.as_deref(),
                    capabilities.max_page_size,
                )?
            }
            FavoriteCommand::Show { kind, id } => {
                let client = connection(cli)?;
                let _ = client.connect()?;
                let state = if *kind == listener::ListenerEntityKind::Track {
                    json!(client.favorite(id)?)
                } else {
                    command::call(
                        &client,
                        "GET",
                        &format!(
                            "api/v1/{}/{}/favorite",
                            kind.path_segment(),
                            command::public_id(id)?
                        ),
                        &[],
                        None,
                    )?
                };
                json!({"kind": kind.label(), "favorite": state})
            }
            FavoriteCommand::Add { kind, id } => {
                let client = connection(cli)?;
                let _ = client.connect()?;
                let state = if *kind == listener::ListenerEntityKind::Track {
                    json!(client.set_favorite(id, true)?)
                } else {
                    command::call(
                        &client,
                        "PUT",
                        &format!(
                            "api/v1/{}/{}/favorite",
                            kind.path_segment(),
                            command::public_id(id)?
                        ),
                        &[],
                        None,
                    )?
                };
                json!({"mutation": "added", "kind": kind.label(), "favorite": state})
            }
            FavoriteCommand::Remove { kind, id } => {
                let client = connection(cli)?;
                let _ = client.connect()?;
                let state = if *kind == listener::ListenerEntityKind::Track {
                    json!(client.set_favorite(id, false)?)
                } else {
                    command::call(
                        &client,
                        "DELETE",
                        &format!(
                            "api/v1/{}/{}/favorite",
                            kind.path_segment(),
                            command::public_id(id)?
                        ),
                        &[],
                        None,
                    )?
                };
                json!({"mutation": "removed", "kind": kind.label(), "favorite": state})
            }
        },
        Command::Mql { command } => {
            if let mql::Command::Inspect { file } = command {
                formats::mql(file)?
            } else {
                value_or_return!(mql::run(command, &connection(cli)?, cli.output)?)
            }
        }
        Command::Playlist { command } => {
            if let playlist::Command::Validate { file } = command {
                formats::playlist(file)?
            } else {
                value_or_return!(playlist::run(command, &connection(cli)?, cli.output)?)
            }
        }
        Command::Concert {
            command: ValidateCommand::Validate { file },
        } => formats::concert(file)?,
        Command::Listener { command } => {
            value_or_return!(listener::run(command, &connection(cli)?, cli.output)?)
        }
        Command::Playback { command } => match command {
            PlaybackCommand::Autoplay { limit, seed } => value_or_return!(listener::autoplay(
                &connection(cli)?,
                *limit,
                seed.as_deref(),
            )?),
            PlaybackCommand::Report {
                track,
                event_id,
                played_ms,
                completion,
                occurred_at_millis,
            } => value_or_return!(listener::report_play(
                &connection(cli)?,
                track,
                event_id,
                *played_ms,
                completion,
                *occurred_at_millis,
            )?),
            PlaybackCommand::PresenceSet {
                track_id,
                playback_id,
                position_ms,
                played_ms,
                state,
            } => playback_presence_set(
                &connection(cli)?,
                track_id,
                playback_id,
                *position_ms,
                *played_ms,
                state,
            )?,
            PlaybackCommand::PresenceClear {
                track_id,
                playback_id,
            } => playback_presence_clear(
                &connection(cli)?,
                track_id.as_deref(),
                playback_id.as_deref(),
            )?,
        },
        Command::History { command } => {
            value_or_return!(history::run(command, &connection(cli)?, cli.output)?)
        }
        Command::State { command } => {
            if let portability::Command::Inspect { file } = command {
                value_or_return!(portability::inspect_local(file)?)
            } else {
                value_or_return!(portability::run(command, &connection(cli)?, cli.output)?)
            }
        }
        Command::Share { command } => {
            let (client, public) = match command {
                share::Command::View { .. } | share::Command::Stream { .. } => {
                    let public = public_connection(cli)?;
                    (public_connection(cli)?, public)
                }
                _ => (connection(cli)?, public_connection(cli)?),
            };
            value_or_return!(share::run(command, &client, &public)?)
        }
        Command::Notification { command } => {
            value_or_return!(notification::run(command, &connection(cli)?, cli.output)?)
        }
        Command::Legacy {
            command: LegacyCommand::Inspect { file },
        } => legacy::inspect(file)?,
        Command::Legacy {
            command: LegacyCommand::Verify { file },
        } => {
            let report = legacy_schema::verify(file)?;
            let verified = report["verified"].as_bool().unwrap_or(false);
            return Ok(Outcome::Report {
                value: report,
                exit: if verified { 0 } else { 4 },
            });
        }
        Command::Metadata { .. } => return local_metadata::execute(cli),
        Command::Completion { shell } => {
            let mut script = Vec::new();
            clap_complete::generate(*shell, &mut Cli::command(), "melodee", &mut script);
            let mut stdout = std::io::stdout().lock();
            if let Err(error) = std::io::Write::write_all(&mut stdout, &script) {
                if error.kind() == std::io::ErrorKind::BrokenPipe {
                    return Ok(Outcome::Done);
                }
                return Err(CliError::io("cannot write shell completion"));
            }
            return Ok(Outcome::Done);
        }
    };
    Ok(Outcome::Report { value, exit: 0 })
}

/// Rotate a stored interactive session after a `401`. Automation credentials are
/// deliberately not refreshable, so this returns `false` for them.
fn refresh_session_after_401(cli: &Cli) -> bool {
    if token::source(cli.token_file.as_deref()).is_some() {
        return false;
    }
    let Ok(target) = resolve_target(cli) else {
        return false;
    };
    let Ok(store) = credentials::Store::system() else {
        return false;
    };
    let Ok(Some(credential)) = store.load(target.profile_name(), target.server_url()) else {
        return false;
    };
    if !credential.is_session() {
        return false;
    }
    session::refresh(&target, &store, &credential, cli.timeout_secs).is_ok()
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    tls::configure(cli.ca_file.clone());
    let mut outcome = execute(&cli);
    // The published native contract permits exactly one refresh and one bounded
    // retry after a 401 caused by access-credential expiry. A refresh/replay
    // failure is surfaced, never looped.
    if let Err(error) = &outcome
        && error.http_status == Some(401)
        && !matches!(cli.command, Some(Command::Auth { .. }))
        && refresh_session_after_401(&cli)
    {
        outcome = execute(&cli);
    }
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            if error.code == "BROKEN_PIPE" {
                return ExitCode::SUCCESS;
            }
            output::emit_error(&error, cli.output);
            return ExitCode::from(error.exit);
        }
    };
    match outcome {
        Outcome::Done => ExitCode::SUCCESS,
        Outcome::Exit(exit) => ExitCode::from(exit),
        Outcome::Report { value, exit } => {
            if let Err(error) = output::emit(&value, cli.output) {
                if error.code == "BROKEN_PIPE" {
                    return ExitCode::SUCCESS;
                }
                output::emit_error(&error, cli.output);
                return ExitCode::from(error.exit);
            }
            if exit != 0 {
                let message = value["problem_count"].as_u64().map_or_else(
                    || "validation reported a non-success result; see report".to_owned(),
                    |problems| {
                        format!("verification failed with {problems} problem(s); see report")
                    },
                );
                output::emit_error(&CliError::input(message), cli.output);
            }
            ExitCode::from(exit)
        }
    }
}
