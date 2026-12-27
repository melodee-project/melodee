//! C6 administrative and reporting commands over published operations.

use crate::{
    client::{self, ApiClient},
    error::{CliError, Result},
    generated::operations,
    output::{self, Output},
};
use clap::{Args, Subcommand, ValueEnum};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Read catalog, ingestion, storage, job, provider or quality reports.
    Reports {
        #[command(subcommand)]
        command: ReportsCommand,
    },
    /// Import, review, activate and inspect Curation lists.
    Curation {
        #[command(subcommand)]
        command: CurationCommand,
    },
    /// Inspect and control durable jobs and schedules.
    Jobs {
        #[command(subcommand)]
        command: JobsCommand,
    },
    /// Inspect and administer storage volumes, moves and quarantine.
    Storage {
        #[command(subcommand)]
        command: StorageCommand,
    },
    /// Catalog administration, reviews, corrections and legacy reconciliation.
    Catalog {
        #[command(subcommand)]
        command: CatalogCommand,
    },
    /// Artwork administration.
    Artwork {
        #[command(subcommand)]
        command: ArtworkCommand,
    },
    /// Provider circuit administration.
    Providers {
        #[command(subcommand)]
        command: ProvidersCommand,
    },
    /// Account lifecycle, capability and session administration.
    Accounts {
        #[command(subcommand)]
        command: AccountsCommand,
    },
    /// Delivery-notification inspection and controlled testing.
    Notifications {
        #[command(subcommand)]
        command: NotificationsCommand,
    },
    /// Inspect inbound drop health and trigger the ADR-0067 drop janitor.
    ///
    /// The janitor is report-only unless the server owner enabled enforce mode;
    /// this command never turns enforce on. The first enforce run is an owner
    /// decision after reviewing the dry-run report.
    DropJanitor {
        /// Storage Volume public id; required when more than one volume is active.
        #[arg(long)]
        volume: Option<String>,
        /// Inbound drop directory below the inbound root. Omit it to scan the
        /// directory the volume's auto-ingest watcher uses.
        #[arg(long)]
        drop_directory: Option<String>,
        /// Request enforce mode; the server's owner switch must also be enabled.
        #[arg(long)]
        enforce: bool,
        /// Confirm an enforce-mode request.
        #[arg(long, requires = "enforce")]
        yes: bool,
        /// Print the latest dry-run report without triggering a run.
        #[arg(long, conflicts_with = "enforce")]
        latest: bool,
        /// Seconds to wait for a triggered run (default 300).
        #[arg(long, default_value_t = 300)]
        timeout_seconds: u64,
    },
    /// Read-only ingestion diagnostics over the server's bounded parsers.
    Ingest {
        #[command(subcommand)]
        command: IngestCommand,
    },
    /// Runtime metrics (Prometheus text exposition).
    Metrics,
    /// List likely-playing Tracks across accounts and devices.
    NowPlaying {
        /// Maximum rows (1-500; server default 200).
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Authentication mail delivery diagnostics (redacted).
    MailDiagnostics,
    /// Call any published operation by its OpenAPI operation id.
    Api {
        operation: String,
        /// Required/optional path parameter as NAME=VALUE.
        #[arg(long = "param", value_parser = parse_pair)]
        params: Vec<(String, String)>,
        /// Query parameter as NAME=VALUE.
        #[arg(long = "query", value_parser = parse_pair)]
        query: Vec<(String, String)>,
        /// JSON request body.
        #[arg(long, conflicts_with = "data_file")]
        data: Option<String>,
        /// Read a JSON request body from a file.
        #[arg(long, conflicts_with = "data")]
        data_file: Option<PathBuf>,
        /// Confirm a mutating operation.
        #[arg(long)]
        yes: bool,
    },
    /// Read-only effective configuration (secrets redacted).
    Configuration,
    /// Update inbound immediate-purge file extensions live without restart.
    SetPurgeExtensions {
        /// File extensions to purge immediately (repeatable; omit to clear).
        #[arg(long = "ext")]
        extensions: Vec<String>,
        /// Confirm the configuration mutation.
        #[arg(long)]
        yes: bool,
    },
    /// Run bounded System Doctor checks and print the report.
    Doctor,
    /// Print the generated operation/CLI coverage matrix.
    Coverage,
}

#[derive(Subcommand, Debug)]
pub enum IngestCommand {
    /// Describe supported sidecar formats and server bounds.
    SidecarInspector,
    /// Parse one sidecar file through the server's bounded ingest parsers.
    SidecarInspect {
        /// Sidecar file; its basename selects the parser.
        file: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
pub enum ReportsCommand {
    Catalog(ReportArgs),
    Ingestion(ReportArgs),
    Storage(ReportArgs),
    Jobs(ReportArgs),
    Providers(ReportArgs),
    Quality(ReportArgs),
    /// Release completeness gaps between observed source counts and committed
    /// catalog memberships (ADR-0053).
    Completeness(CompletenessArgs),
    /// Distinct missing Release references across Curations.
    CurationMissing(CurationMissingArgs),
    /// Releases with no current primary artwork.
    MissingReleaseArtwork(ReportArgs),
    /// Artists with no current artist image.
    MissingArtistArtwork(ReportArgs),
    /// Catalog records and qualified-play highlights.
    Highlights,
    /// List retained report snapshots.
    Snapshots,
    /// Show one retained report snapshot.
    Snapshot {
        id: String,
    },
    /// Capture an immutable report snapshot.
    Capture {
        #[arg(long, value_enum)]
        kind: SnapshotKind,
    },
    /// Ranked Acclaim, globally or using a selected Curation cohort.
    Acclaim(AcclaimArgs),
    /// Curation overview counts.
    CurationOverview(CurationReportArgs),
    /// Curation completion by Curation.
    CurationCompletion(CurationReportArgs),
    /// Most frequently curated Releases.
    CurationAppearances(CurationLimitReportArgs),
    /// Missing Artist identities.
    CurationMissingArtists(CurationReportArgs),
    /// Acclaim grouped by Artist.
    CurationByArtist(CurationReportArgs),
    /// Decade and genre distribution.
    CurationDecadeGenre(CurationReportArgs),
    /// Curation overlap/Jaccard report.
    CurationOverlap(CurationReportArgs),
    /// Curation source analysis.
    CurationSources(CurationReportArgs),
    /// Daily progress and recent fulfillment.
    CurationProgress(CurationLimitReportArgs),
    /// Deterministic acquisition budget simulation.
    CurationPlan(CurationPlanArgs),
}

#[derive(clap::Args, Debug)]
pub struct ReportArgs {
    /// Inclusive epoch-millisecond start; defaults to 30 days before the end.
    #[arg(long)]
    pub from_millis: Option<u64>,
    /// Inclusive epoch-millisecond end; defaults to the server instant.
    #[arg(long)]
    pub to_millis: Option<u64>,
    /// IANA reporting timezone, e.g. America/New_York (default UTC).
    #[arg(long)]
    pub timezone: Option<String>,
    /// Write the selected output format to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(clap::Args, Debug)]
pub struct CompletenessArgs {
    /// Opaque cursor (release public id) to start after.
    #[arg(long)]
    pub after: Option<String>,
    /// Maximum rows per page.
    #[arg(long)]
    pub limit: Option<u32>,
    /// Write the report to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(clap::Args, Debug)]
pub struct CurationMissingArgs {
    /// Minimum distinct Curation count.
    #[arg(long)]
    pub min_curations: Option<u32>,
    /// Include explicitly Ignored references.
    #[arg(long)]
    pub include_ignored: bool,
    /// Write output to a file.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(clap::Args, Debug)]
pub struct CurationReportArgs {
    /// Write the report to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(clap::Args, Debug)]
pub struct CurationLimitReportArgs {
    /// Row limit.
    #[arg(long)]
    pub limit: Option<i64>,
    /// Write the report to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(clap::Args, Debug)]
pub struct AcclaimArgs {
    /// `global` or `selected`.
    #[arg(long)]
    pub score_scope: Option<String>,
    /// Selected Curation public id; repeat for a cohort.
    #[arg(long = "curation-id", action = clap::ArgAction::Append)]
    pub curation_ids: Vec<String>,
    /// Minimum distinct Curation count.
    #[arg(long)]
    pub min_support: Option<i64>,
    /// Only missing references.
    #[arg(long)]
    pub missing: bool,
    /// Genre filter.
    #[arg(long)]
    pub genre: Option<String>,
    /// Include all tied rows at the page boundary.
    #[arg(long)]
    pub include_boundary_ties: bool,
    /// Row limit.
    #[arg(long)]
    pub limit: Option<i64>,
    /// Write the report to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(clap::Args, Debug)]
pub struct CurationPlanArgs {
    /// Distinct reference budget.
    #[arg(long)]
    pub budget: Option<i64>,
    /// Planning strategy.
    #[arg(long)]
    pub strategy: Option<String>,
    /// Include explicitly Ignored references.
    #[arg(long)]
    pub include_ignored: bool,
    /// Write the plan to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum SnapshotKind {
    Catalog,
    Storage,
    Quality,
    Jobs,
    Providers,
}

impl SnapshotKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Catalog => "catalog",
            Self::Storage => "storage",
            Self::Quality => "quality",
            Self::Jobs => "jobs",
            Self::Providers => "providers",
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum CurationCommand {
    /// Create a reviewed import from a URL, file or pasted text.
    Import(Box<CurationImportArgs>),
    /// Show a staged import and its extraction diagnostics.
    Preview {
        /// Import public id.
        id: String,
    },
    /// Show one Curation summary.
    Get {
        /// Curation public id.
        id: String,
    },
    /// Publish one reviewed import revision, optionally attaching a Curation cover.
    Apply {
        /// Import public id.
        id: String,
        /// Reviewed draft revision.
        #[arg(long)]
        revision: i64,
        /// Local JPEG, PNG or WebP cover image to upload for the published Curation.
        #[arg(long)]
        cover_file: Option<PathBuf>,
        /// Explicit MIME type for --cover-file (defaults from file extension).
        #[arg(long)]
        cover_content_type: Option<String>,
        /// Public HTTPS image URL to fetch as the Curation cover.
        #[arg(long)]
        cover_url: Option<String>,
        /// Confirm publication.
        #[arg(long)]
        yes: bool,
    },
    /// Upload a custom JPEG, PNG or WebP cover image for a Curation.
    CoverUpload {
        /// Curation public id.
        id: String,
        /// Local JPEG, PNG or WebP image file.
        #[arg(long)]
        file: PathBuf,
        /// Explicit image MIME type (defaults from file extension).
        #[arg(long)]
        content_type: Option<String>,
        /// Confirm cover upload.
        #[arg(long)]
        yes: bool,
    },
    /// Fetch a custom JPEG, PNG or WebP cover image for a Curation from a public HTTPS URL.
    CoverFetch {
        /// Curation public id.
        id: String,
        /// Public HTTPS image URL.
        #[arg(long)]
        url: String,
        /// Confirm cover fetch.
        #[arg(long)]
        yes: bool,
    },
    /// List Curations.
    List(CurationListArgs),
    /// Inspect Curation entries.
    Show(CurationShowArgs),
    /// Archive a Curation while retaining its history.
    Archive {
        /// Curation public id.
        id: String,
        /// Current Curation revision.
        #[arg(long)]
        revision: i64,
        /// Confirm archive.
        #[arg(long)]
        yes: bool,
    },
    /// Restore an archived Curation.
    Restore {
        /// Curation public id.
        id: String,
        /// Current Curation revision.
        #[arg(long)]
        revision: i64,
        /// Confirm restore.
        #[arg(long)]
        yes: bool,
    },
    /// Export the active edition as portable JSON.
    Export {
        /// Curation public id.
        id: String,
        /// Write the portable document to a file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Update Curation metadata from a JSON body.
    Update {
        /// Curation public id.
        id: String,
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the mutation.
        #[arg(long)]
        yes: bool,
    },
    /// List immutable editions.
    EditionList {
        /// Curation public id.
        id: String,
    },
    /// Activate one reviewed edition.
    EditionActivate {
        /// Curation public id.
        id: String,
        /// Edition public id.
        edition: String,
        /// Current Curation revision.
        #[arg(long)]
        revision: i64,
        /// Confirm activation.
        #[arg(long)]
        yes: bool,
    },
    /// List Curation sources.
    SourceList,
    /// Show one Curation source.
    SourceShow {
        /// Source public id.
        id: String,
    },
    /// Create a Curation source from a JSON body.
    SourceCreate {
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm creation.
        #[arg(long)]
        yes: bool,
    },
    /// Update a Curation source from a JSON body.
    SourceUpdate {
        /// Source public id.
        id: String,
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the mutation.
        #[arg(long)]
        yes: bool,
    },
    /// List imports.
    ImportList,
    /// Cancel a staged import.
    ImportCancel {
        /// Import public id.
        id: String,
        /// Confirm cancellation.
        #[arg(long)]
        yes: bool,
    },
    /// Show one reference identity and its memberships.
    Reference {
        /// Reference public id.
        id: String,
    },
    /// Set shared Wanted/Ignored preference from a JSON body.
    Preference {
        /// Reference public id.
        id: String,
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the mutation.
        #[arg(long)]
        yes: bool,
    },
    /// Merge this reference into another from a JSON body.
    MergeReference {
        /// Source reference public id.
        id: String,
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the merge.
        #[arg(long)]
        yes: bool,
    },
    /// Reverse a reference merge from a JSON body.
    SplitReference {
        /// Reference public id.
        id: String,
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the split.
        #[arg(long)]
        yes: bool,
    },
    /// Split one combined entry from a JSON body.
    SplitEntry {
        /// Curation public id.
        curation: String,
        /// Entry public id.
        entry: String,
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the split.
        #[arg(long)]
        yes: bool,
    },
    /// Read one qualification policy.
    PolicyGet {
        /// Scope kind (default instance).
        #[arg(long)]
        scope_kind: Option<String>,
        /// Source or Curation public id.
        #[arg(long)]
        scope_id: Option<String>,
    },
    /// Save a qualification policy from a JSON body.
    PolicySet {
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the mutation.
        #[arg(long)]
        yes: bool,
    },
    /// Preview a qualification policy from a JSON body.
    PolicyPreview {
        /// JSON body file.
        #[arg(long)]
        data_file: PathBuf,
    },
    /// Explain one reference's Acclaim from the active generation.
    Explain {
        /// Reference public id.
        reference: String,
    },
    /// Confirm one candidate catalog Release for a Curation reference.
    ConfirmCandidate {
        /// Reference public id.
        id: String,
        /// Candidate Release public id.
        #[arg(long)]
        release_id: Option<String>,
        /// Optional JSON body file containing candidateId.
        #[arg(long)]
        data_file: Option<PathBuf>,
        /// Confirm the link and automatic alias updates.
        #[arg(long)]
        yes: bool,
    },
    /// Reject one candidate catalog Release for a Curation reference.
    RejectCandidate {
        /// Reference public id.
        id: String,
        /// Candidate Release public id.
        #[arg(long)]
        release_id: Option<String>,
        /// Optional rejection reason.
        #[arg(long)]
        reason: Option<String>,
        /// Optional JSON body file containing candidateId and optional reason.
        #[arg(long)]
        data_file: Option<PathBuf>,
        /// Confirm rejecting the candidate.
        #[arg(long)]
        yes: bool,
    },
    /// List Curation membership cards for a Release.
    ReleaseCards(CurationCardArgs),
    /// List Curation membership cards for an Artist.
    ArtistCards(CurationCardArgs),
    /// List Curation membership cards for a reference.
    ReferenceCards(CurationCardArgs),
    /// Request or preview Curation reconciliation.
    Reconcile {
        /// Preview without enqueueing.
        #[arg(long)]
        preview: bool,
        /// Confirm job request.
        #[arg(long)]
        yes: bool,
    },
    /// Request or preview Curation recalculation.
    Recalculate {
        /// Preview without enqueueing.
        #[arg(long)]
        preview: bool,
        /// Confirm job request.
        #[arg(long)]
        yes: bool,
    },
    /// List saved Curation report views.
    ViewList,
    /// Save a Curation report view from a JSON body.
    ViewCreate {
        /// JSON body file with name, surface and definition.
        #[arg(long)]
        data_file: PathBuf,
        /// Confirm the save.
        #[arg(long)]
        yes: bool,
    },
    /// Delete a saved Curation report view.
    ViewDelete {
        /// Saved view public id.
        id: String,
        /// Confirm deletion.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(clap::Args, Debug)]
pub struct CurationCardArgs {
    /// Release, Artist or reference public id.
    pub id: String,
    /// Include historical editions.
    #[arg(long)]
    pub include_historical: bool,
    /// Card limit.
    #[arg(long)]
    pub limit: Option<i64>,
    /// Write the page to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum CurationImportKind {
    Url,
    Paste,
    Json,
    Csv,
    Tsv,
    Html,
    Markdown,
    Xlsx,
}

impl CurationImportKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Paste => "paste",
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Html => "html",
            Self::Markdown => "markdown",
            Self::Xlsx => "xlsx",
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct CurationImportArgs {
    /// Public document URL.
    #[arg(long)]
    pub url: Option<String>,
    /// Local UTF-8 text input (or `-` to read UTF-8 text from stdin), or XLSX workbook file.
    #[arg(long)]
    pub file: Option<PathBuf>,
    /// Pasted text.
    #[arg(long)]
    pub text: Option<String>,
    /// Explicit input format.
    #[arg(long, value_enum)]
    pub kind: Option<CurationImportKind>,
    /// Worksheet name for XLSX input.
    #[arg(long)]
    pub worksheet: Option<String>,
    /// Metadata JSON file for formats that do not carry metadata.
    #[arg(long)]
    pub metadata_file: Option<PathBuf>,
    /// Curation title override.
    #[arg(long)]
    pub title: Option<String>,
    /// Source key override.
    #[arg(long)]
    pub source_key: Option<String>,
    /// Curation key override.
    #[arg(long)]
    pub curation_key: Option<String>,
    /// Edition key override (defaults to `initial`).
    #[arg(long)]
    pub edition_key: Option<String>,
    /// Source display-name override.
    #[arg(long)]
    pub source_name: Option<String>,
    /// Provenance classification override.
    #[arg(long, value_parser = ["editorial", "commercial", "community", "award", "aggregate", "personal"])]
    pub classification: Option<String>,
    /// Ordering override.
    #[arg(long, value_parser = ["ranked", "chronological", "alphabetical", "unranked", "custom"])]
    pub ordering: Option<String>,
    /// Suggest scoring for this import.
    #[arg(long)]
    pub scoring: bool,
    /// Editorial or methodology description.
    #[arg(long)]
    pub description: Option<String>,
    /// Declared source URL in metadata.
    #[arg(long)]
    pub source_url: Option<String>,
    /// Curator name.
    #[arg(long)]
    pub curator: Option<String>,
    /// Coverage period label (for example `1990s` or `2025`).
    #[arg(long)]
    pub period: Option<String>,
    /// Primary genre label.
    #[arg(long)]
    pub genre: Option<String>,
    /// Tag to attach to the Curation (repeat to add multiple).
    #[arg(long = "tag", action = clap::ArgAction::Append)]
    pub tags: Vec<String>,
    /// Suggested Acclaim weight decimal string (0.0000..=10.0000).
    #[arg(long)]
    pub weight: Option<String>,
    /// Show the staged import after creation.
    #[arg(long)]
    pub preview: bool,
    /// Immediately publish the staged import if there are no diagnostics (requires --yes).
    #[arg(long)]
    pub apply: bool,
    /// Local JPEG, PNG or WebP cover image to upload after --apply succeeds.
    #[arg(long)]
    pub cover_file: Option<PathBuf>,
    /// Explicit MIME type for --cover-file (defaults from file extension).
    #[arg(long)]
    pub cover_content_type: Option<String>,
    /// Public HTTPS image URL to fetch as the cover after --apply succeeds.
    #[arg(long)]
    pub cover_url: Option<String>,
    /// Confirm publication (and optional cover upload/fetch) when using --apply.
    #[arg(long)]
    pub yes: bool,
}

#[derive(clap::Args, Debug)]
pub struct CurationListArgs {
    /// Source public id.
    #[arg(long)]
    pub source_id: Option<String>,
    /// State filter.
    #[arg(long)]
    pub state: Option<String>,
    /// Search text.
    #[arg(long)]
    pub q: Option<String>,
}

#[derive(clap::Args, Debug)]
pub struct CurationShowArgs {
    /// Curation public id.
    pub id: String,
    /// Top-N published-rank cutoff.
    #[arg(long)]
    pub top: Option<i32>,
    /// Collection status filter.
    #[arg(long)]
    pub status: Option<String>,
    /// Shared preference filter.
    #[arg(long)]
    pub preference: Option<String>,
    /// Tab selection.
    #[arg(long)]
    pub tab: Option<String>,
    /// Search text.
    #[arg(long)]
    pub q: Option<String>,
    /// Sort key.
    #[arg(long)]
    pub sort: Option<String>,
    /// Page length.
    #[arg(long)]
    pub limit: Option<i64>,
    /// Page offset.
    #[arg(long)]
    pub offset: Option<i64>,
}

#[derive(Subcommand, Debug)]
pub enum JobsCommand {
    /// List durable jobs with bounded filters.
    List {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long)]
        state: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        from_millis: Option<i64>,
        #[arg(long)]
        to_millis: Option<i64>,
        #[arg(long)]
        schedule: Option<String>,
        #[arg(long)]
        volume: Option<String>,
        #[arg(long)]
        active: bool,
    },
    /// List per-kind job controls.
    Controls,
    /// Update one job-type control.
    Control {
        kind: String,
        #[arg(long, conflicts_with = "disable")]
        enable: bool,
        #[arg(long, conflicts_with = "enable")]
        disable: bool,
        #[arg(long, conflicts_with = "resume")]
        pause: bool,
        #[arg(long, conflicts_with = "pause")]
        resume: bool,
        #[arg(long)]
        max_running: i32,
        #[arg(long)]
        timeout_ms: i64,
        #[arg(long)]
        max_attempts: i32,
        #[arg(long)]
        expected_revision: i64,
        #[arg(long)]
        priority_delta: Option<i16>,
        #[arg(long)]
        retry_delay_ms: Option<i64>,
        #[arg(long)]
        batch_size: Option<i32>,
    },
    /// List job schedules.
    Schedules,
    /// Create a job schedule.
    ScheduleCreate {
        kind: String,
        #[arg(long)]
        interval_ms: i64,
        #[arg(long)]
        next_run_at_millis: i64,
        #[arg(long)]
        overlap_policy: Option<String>,
        /// JSON payload string understood by the job handler.
        #[arg(long)]
        payload: Option<String>,
    },
    /// Enable or disable a schedule.
    ScheduleUpdate {
        id: String,
        #[arg(long, action = clap::ArgAction::Set)]
        enabled: bool,
        #[arg(long)]
        expected_revision: i64,
    },
    /// Retire a schedule; occurrence and job history are retained.
    ScheduleDelete {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Materialize due schedules.
    RunDue,
    /// Show one job.
    Show { id: String },
    /// Request cancellation.
    Cancel {
        id: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        yes: bool,
    },
    /// Retry a failed job.
    Retry {
        id: String,
        #[arg(long)]
        reason: String,
    },
    /// Queue an inbound Release ingestion job.
    EnqueueIngest {
        /// Storage Volume public id.
        volume: String,
        /// Safety-checked Release directory relative to the volume's inbound tree.
        #[arg(long)]
        source_path: String,
        /// Source generation (1-based).
        #[arg(long, default_value_t = 1)]
        generation: u32,
        /// Current year used to validate the original Release year.
        #[arg(long)]
        current_year: u16,
        /// Main Artist kind (for example person or group).
        #[arg(long)]
        main_artist_kind: String,
        /// Credit Artist kind (for example person or group).
        #[arg(long)]
        credit_kind: String,
    },
    /// Queue staged audio normalization.
    EnqueueNormalize {
        /// Storage Volume public id.
        volume: String,
        /// Safety-checked source audio relative to the volume's inbound tree.
        #[arg(long)]
        source_path: String,
        /// Safety-checked distinct .mp3 output relative to the inbound tree.
        #[arg(long)]
        output_path: String,
    },
    /// Update transient progress.
    Progress {
        id: String,
        #[arg(long)]
        stage: String,
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
        percent: Option<u8>,
        #[arg(long)]
        bytes_processed: Option<i64>,
    },
    /// Read one progress event.
    Events { id: String },
    /// Follow progress events until the stream ends or the process is stopped.
    Watch { id: String },
}

#[derive(clap::Args, Debug)]
pub struct AssetListArgs {
    #[arg(long)]
    pub limit: Option<u32>,
    #[arg(long)]
    pub cursor: Option<String>,
    #[arg(long)]
    pub volume: Option<String>,
    #[arg(long)]
    pub format: Option<String>,
    #[arg(long)]
    pub availability: Option<String>,
    #[arg(long)]
    pub integrity: Option<String>,
    #[arg(long)]
    pub preferred: bool,
    #[arg(long)]
    pub quarantined: bool,
    #[arg(long)]
    pub locked: bool,
    #[arg(long)]
    pub track: Option<String>,
    #[arg(long)]
    pub from_millis: Option<i64>,
    #[arg(long)]
    pub to_millis: Option<i64>,
}

#[derive(Subcommand, Debug)]
pub enum StorageCommand {
    /// List configured storage volumes.
    Volumes,
    /// Show one storage volume with capacity, mount and asset detail.
    Show { id: String },
    /// List storage assets with bounded inventory filters.
    Assets(AssetListArgs),
    /// Browse a mounted volume's inbound tree.
    Inbound {
        /// Storage Volume public id.
        #[arg(long)]
        volume: String,
        /// Relative directory below the inbound tree.
        #[arg(long)]
        path: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Show read-only inbound review and ingest diagnostics.
    InboundReviews {
        /// Storage Volume public id.
        #[arg(long)]
        volume: String,
        /// Relative file or directory below the inbound tree.
        #[arg(long)]
        path: Option<String>,
        /// Maximum immediate entries (1..=200).
        #[arg(long)]
        limit: Option<u32>,
        /// Maximum matching review rows (1..=200).
        #[arg(long)]
        review_limit: Option<u32>,
    },
    /// Retry, ignore, unignore or apply metadata to a stuck inbound path.
    InboundAction {
        /// Storage Volume public id.
        #[arg(long)]
        volume: String,
        /// Inbound-relative directory path.
        #[arg(long)]
        path: String,
        /// Action: retry, ignore, unignore or metadata.
        #[arg(long)]
        action: String,
        /// Optional operator reason (used by ignore).
        #[arg(long)]
        reason: Option<String>,
        /// JSON metadata override file (required for metadata).
        #[arg(long)]
        metadata_file: Option<PathBuf>,
        /// Confirm a mutating ignore/metadata action.
        #[arg(long)]
        yes: bool,
    },
    /// Update a volume status, priority and reserve.
    VolumeUpdate {
        id: String,
        #[arg(long)]
        status: String,
        #[arg(long)]
        priority: i32,
        #[arg(long)]
        expected_owner_epoch: i64,
        #[arg(long)]
        min_free_bytes: Option<i64>,
        #[arg(long)]
        yes: bool,
    },
    /// Move an asset immediately between mounted volumes.
    Move {
        asset_id: String,
        #[arg(long)]
        target_volume_id: String,
        #[arg(long)]
        target_owner_epoch: i64,
        #[arg(long)]
        yes: bool,
    },
    /// Queue a verified cross-volume move.
    EnqueueMove {
        asset_id: String,
        #[arg(long)]
        target_volume_id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Show one storage asset by public id.
    Asset { id: String },
    /// Quarantine an asset.
    Quarantine {
        asset_id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Release an asset from quarantine.
    Release { asset_id: String },
}

#[derive(Subcommand, Debug)]
pub enum CatalogCommand {
    /// Artist administration.
    Artist {
        #[command(subcommand)]
        command: ArtistCommand,
    },
    /// Release administration.
    Release {
        #[command(subcommand)]
        command: ReleaseCommand,
    },
    /// Track administration.
    Track {
        #[command(subcommand)]
        command: TrackCommand,
    },
    /// List open reviews.
    Reviews,
    /// Remove review cases and any linked canonical Track.
    ReviewsDelete {
        /// Review public ids (1-100).
        ids: Vec<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Show one review with evidence and candidate actions.
    ReviewShow { id: String },
    /// Resolve or reject a review.
    ReviewResolve {
        id: String,
        #[arg(long, value_parser = ["resolved", "rejected"])]
        state: String,
        #[arg(long)]
        note: String,
        #[arg(long)]
        yes: bool,
    },
    /// Export or import a versioned correction document.
    Corrections {
        #[command(subcommand)]
        command: CorrectionsCommand,
    },
    /// Legacy track-field inventory, preview and reconciliation.
    Legacy {
        #[command(subcommand)]
        command: LegacyCommand,
    },
    /// Quality calibration and reassessment.
    Quality {
        #[command(subcommand)]
        command: QualityCommand,
    },
    /// Record an accepted/rejected identity decision.
    MatchDecision {
        #[arg(long)]
        scope_namespace: String,
        #[arg(long)]
        scope_value: String,
        #[arg(long, value_parser = ["artist", "release", "track"])]
        subject_kind: String,
        #[arg(long)]
        subject_id: String,
        #[arg(long, value_parser = ["accept", "reject"])]
        decision: String,
        #[arg(long)]
        evidence_ref: Option<String>,
        #[arg(long)]
        reason: String,
    },
    /// Split a previous merge.
    Split {
        merge_id: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        yes: bool,
    },
    /// Show the server-owned Artist/Release/credit edit vocabulary.
    Vocabulary,
    /// List the Track merge journal.
    Merges {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one Track merge journal entry.
    MergeShow { id: String },
    /// Preview or apply a batch of Artist and Release aliases from a JSON file (or `-` for stdin).
    AliasApply {
        /// JSON plan file (or `-` for stdin).
        #[arg(long)]
        file: PathBuf,
        /// Preview planned creations and skips without writing to the server.
        #[arg(long)]
        dry_run: bool,
        /// Confirm applying non-dry-run alias additions.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ArtistCommand {
    /// Inspect an Artist (by UUID or unambiguous name search), its aliases, Releases with aliases, and optional Curation cards.
    Inspect {
        /// Artist public UUID or search name.
        artist: String,
        /// Also include Curation membership cards for this Artist.
        #[arg(long)]
        include_curation_cards: bool,
        /// Maximum number of Releases to include (1..=1000).
        #[arg(long, default_value_t = 200)]
        max_releases: usize,
    },
    /// List scoped Artist aliases.
    AliasList {
        id: String,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Add a curated alias.
    Alias {
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        scope: String,
        /// Return already_exists instead of failing with HTTP 409 when the alias already exists.
        #[arg(long)]
        if_missing: bool,
    },
    /// Update a scoped Artist alias.
    AliasUpdate {
        id: String,
        alias: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        scope: String,
        #[arg(long)]
        yes: bool,
    },
    /// Delete a scoped Artist alias.
    AliasDelete {
        id: String,
        alias: String,
        #[arg(long)]
        yes: bool,
    },
    /// List field locks.
    Locks { id: String },
    /// Set a metadata field lock.
    Lock {
        id: String,
        field: String,
        #[arg(long)]
        value: String,
        #[arg(long)]
        reason: String,
    },
    /// Release a metadata field lock.
    Unlock { id: String, field: String },
    /// Edit Artist metadata with an expected revision.
    Update {
        id: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        display_name: Option<String>,
        #[arg(long)]
        sort_name: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Permanently delete an Artist; optionally delete its Releases first.
    Delete {
        id: String,
        #[arg(long)]
        delete_releases: bool,
        #[arg(long)]
        yes: bool,
    },
    /// List the Artist merge journal.
    Merges {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one Artist merge journal entry.
    MergeShow { id: String },
    /// Preview an Artist merge against a target Artist; no write occurs.
    MergePreview {
        id: String,
        #[arg(long)]
        target_artist_id: String,
    },
    /// Merge a source Artist into a target Artist with reviewed Release mappings.
    Merge {
        id: String,
        #[arg(long)]
        target_artist_id: String,
        #[arg(long)]
        reason: String,
        /// JSON array of {"sourceReleaseId": UUID, "targetReleaseId": UUID|null}.
        #[arg(long)]
        mappings_file: PathBuf,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ReleaseCommand {
    /// Set classification with an expected revision.
    Classify {
        id: String,
        #[arg(long)]
        classification: String,
        #[arg(long)]
        expected_revision: i64,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        yes: bool,
    },
    /// List field locks.
    Locks { id: String },
    /// Set a metadata field lock.
    Lock {
        id: String,
        field: String,
        #[arg(long)]
        value: String,
        #[arg(long)]
        reason: String,
    },
    /// Release a metadata field lock.
    Unlock { id: String, field: String },
    /// Edit Release metadata with an expected revision.
    Update {
        id: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        original_year: Option<i32>,
        #[arg(long)]
        main_artist_id: Option<String>,
        #[arg(long)]
        classification: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Permanently delete a Release; optionally take its exclusive Tracks.
    Delete {
        id: String,
        #[arg(long)]
        delete_tracks: bool,
        #[arg(long)]
        yes: bool,
    },
    /// List recorded standalone Release merges.
    Merges {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one recorded Release merge report.
    MergeShow { id: String },
    /// Preview a standalone Release merge.
    MergePreview {
        id: String,
        #[arg(long)]
        target_release_id: String,
    },
    /// Merge a standalone Release into a target Release using a preview fingerprint.
    Merge {
        id: String,
        #[arg(long)]
        target_release_id: String,
        #[arg(long)]
        preview_fingerprint: String,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Repair featured-artist title normalization for one Release.
    FeatureRepair {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// List scoped Release aliases.
    AliasList {
        id: String,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Add a scoped Release alias.
    AliasAdd {
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        scope: String,
        /// Return already_exists instead of failing with HTTP 409 when the alias already exists.
        #[arg(long)]
        if_missing: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Update a scoped Release alias.
    AliasUpdate {
        id: String,
        alias: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        scope: String,
        #[arg(long)]
        yes: bool,
    },
    /// Delete a scoped Release alias.
    AliasDelete {
        id: String,
        alias: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum TrackCommand {
    /// List field locks.
    Locks { id: String },
    /// Set a metadata field lock.
    Lock {
        id: String,
        field: String,
        #[arg(long)]
        value: String,
        #[arg(long)]
        reason: String,
    },
    /// Release a metadata field lock.
    Unlock { id: String, field: String },
    /// Lock the preferred asset choice.
    AssetLock {
        id: String,
        #[arg(long)]
        reason: String,
    },
    /// Release the asset lock.
    AssetUnlock { id: String },
    /// Explicitly accept a preferred media asset.
    Preferred {
        id: String,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Merge a Track into another canonical Track.
    Merge {
        id: String,
        #[arg(long)]
        target_track_id: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        yes: bool,
    },
    /// Inspect MQS/quality assessment.
    Quality { id: String },
    /// Replace the Track's editorial canonical genres.
    Genres {
        id: String,
        /// Canonical genre name; repeat to assign several.
        #[arg(long = "genre", required = true)]
        genres: Vec<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Edit Track metadata with an expected revision.
    Update {
        id: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        sort_title: Option<String>,
        #[arg(long)]
        comment: Option<String>,
        #[arg(long)]
        bpm: Option<i16>,
        #[arg(long)]
        membership_id: Option<String>,
        #[arg(long)]
        disc_number: Option<i16>,
        #[arg(long)]
        position: Option<i16>,
        #[arg(long)]
        display_title: Option<String>,
        #[arg(long)]
        addition: bool,
        #[arg(long)]
        no_addition: bool,
        #[arg(long)]
        release_id: Option<String>,
        #[arg(long)]
        release_revision: Option<i64>,
        #[arg(long)]
        release_title: Option<String>,
        #[arg(long)]
        release_year: Option<i16>,
        #[arg(long)]
        release_main_artist: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Read the deterministic ID3-style tag projection.
    Tags {
        id: String,
        #[arg(long)]
        membership_id: Option<String>,
    },
    /// Write the tag projection into the preferred media file.
    WriteTags {
        id: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        membership_id: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Replace the Track's structured credits from a JSON array.
    Credits {
        id: String,
        #[arg(long)]
        revision: i64,
        /// JSON file containing the credit array (artistId, role, position, billingText).
        #[arg(long)]
        credits_file: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Permanently delete a Track and all its dependent rows.
    Delete {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum AccountsCommand {
    /// List accounts with bounded search/pagination.
    List {
        #[arg(long)]
        q: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one account and its capabilities.
    Show { id: String },
    /// Show one account's detailed profile, activity, statistics and devices.
    Profile {
        id: String,
        /// IANA timezone for the statistics window (default UTC).
        #[arg(long)]
        timezone: Option<String>,
    },
    /// Enable or disable an account (disable revokes sessions and automation credentials).
    Status {
        id: String,
        #[arg(long, value_parser = ["active", "disabled"])]
        status: String,
        #[arg(long)]
        yes: bool,
    },
    /// Grant one account capability.
    Grant {
        id: String,
        #[arg(long, value_parser = CAPABILITIES)]
        capability: String,
        #[arg(long)]
        yes: bool,
    },
    /// Revoke one account capability.
    Revoke {
        id: String,
        #[arg(long, value_parser = CAPABILITIES)]
        capability: String,
        #[arg(long)]
        yes: bool,
    },
    /// Revoke every session for an account.
    RevokeSessions {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// List account invitations.
    Invitations {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Create an account invitation; the enrollment token is written to --out.
    Invite {
        #[arg(long)]
        display_name: String,
        /// Capability to grant; repeat or comma-separate.
        #[arg(long = "capability", value_delimiter = ',')]
        capabilities: Vec<String>,
        #[arg(long)]
        expires_in_hours: Option<u32>,
        /// Private file that receives the one-time enrollment response.
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Cancel a pending account invitation.
    CancelInvitation {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Re-issue an enrollment invitation for an existing never-enrolled account.
    Reinvite {
        id: String,
        #[arg(long)]
        expires_in_hours: Option<u32>,
        /// Private file that receives the one-time enrollment response.
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Edit an account display name.
    Update {
        id: String,
        #[arg(long)]
        display_name: String,
        #[arg(long)]
        yes: bool,
    },
    /// Upload a custom JPEG/PNG account avatar.
    AvatarUpload {
        id: String,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Download the current custom account avatar to a file.
    AvatarShow {
        id: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Remove the current custom account avatar.
    AvatarDelete {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum NotificationsCommand {
    /// List recent sanitized delivery rows.
    List {
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Queue a controlled test notification through the configured channels.
    Test {
        #[arg(long)]
        yes: bool,
    },
}

const CAPABILITIES: [&str; 6] = [
    "admin_jobs",
    "admin_catalog",
    "admin_storage",
    "admin_providers",
    "admin_reports",
    "admin_accounts",
];

#[derive(Subcommand, Debug)]
pub enum CorrectionsCommand {
    /// Export the versioned correction document.
    Export {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate or apply a correction document. Defaults to dry-run.
    Import {
        file: PathBuf,
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum LegacyCommand {
    /// List the supported legacy Track fields.
    TrackFields,
    /// Bounded no-write preview.
    Preview { file: PathBuf },
    /// Bounded no-write reconciliation.
    Reconcile { file: PathBuf },
}

#[derive(Subcommand, Debug)]
pub enum QualityCommand {
    /// Reference MQS calibration.
    Calibration,
    /// Reassess stale quality rows.
    Reassess {
        #[arg(long, default_value_t = 100)]
        limit: i64,
    },
}

#[derive(Args, Debug, Clone)]
pub struct ArtworkSearchArgs {
    /// Explicit target owner kind. Omit with --all-missing.
    #[arg(long, value_parser = ["artist", "release"])]
    owner_kind: Option<String>,
    /// Explicit target owner public id.
    #[arg(long)]
    owner_id: Option<String>,
    /// Image purpose.
    #[arg(long, default_value = "front", value_parser = ["front", "artist_portrait", "artist_logo"])]
    purpose: String,
    /// Target a complete Artist discography instead of one explicit owner.
    #[arg(long)]
    all_missing: bool,
    /// Artist membership anchor (required with --all-missing).
    #[arg(long)]
    artist_id: Option<String>,
    /// Fill or replace.
    #[arg(long, default_value = "fill", value_parser = ["fill", "replace"])]
    intent: String,
    /// Expected current primary artwork public id.
    #[arg(long)]
    expected_artwork_id: Option<String>,
    /// Expected current primary revision.
    #[arg(long)]
    expected_revision: Option<i32>,
    /// Expected current additional artwork public id.
    #[arg(long)]
    expected_additional_artwork_id: Option<String>,
    /// Expected current additional revision.
    #[arg(long)]
    expected_additional_revision: Option<i32>,
    /// Replacement reason.
    #[arg(long, value_parser = ["incorrect", "poor_quality", "different_image"])]
    reason: Option<String>,
}

fn artwork_search_body(args: &ArtworkSearchArgs) -> Result<Value> {
    if args.all_missing {
        if args.owner_kind.is_some()
            || args.owner_id.is_some()
            || args.intent != "fill"
            || args.expected_artwork_id.is_some()
            || args.expected_additional_artwork_id.is_some()
        {
            return Err(CliError::input(
                "all-missing search cannot include an explicit target or replacement",
            ));
        }
        let artist = args
            .artist_id
            .as_deref()
            .ok_or_else(|| CliError::input("all-missing search requires --artist-id"))?;
        if args.purpose != "front" {
            return Err(CliError::input(
                "all-missing search targets Release covers only",
            ));
        }
        return Ok(json!({
            "scope": "artist_missing",
            "artistId": public_id(artist)?,
            "purpose": args.purpose,
        }));
    }
    let kind = args
        .owner_kind
        .as_deref()
        .ok_or_else(|| CliError::input("artwork search requires --owner-kind and --owner-id"))?;
    let owner = args
        .owner_id
        .as_deref()
        .ok_or_else(|| CliError::input("artwork search requires --owner-kind and --owner-id"))?;
    let mut target = json!({
        "ownerKind": kind,
        "ownerId": public_id(owner)?,
        "intent": args.intent,
    });
    if let Some(id) = args.expected_artwork_id.as_deref() {
        target["expectedArtworkId"] = json!(public_id(id)?);
    }
    if let Some(revision) = args.expected_revision {
        target["expectedRevision"] = json!(revision);
    }
    if let Some(id) = args.expected_additional_artwork_id.as_deref() {
        target["expectedAdditionalArtworkId"] = json!(public_id(id)?);
    }
    if let Some(revision) = args.expected_additional_revision {
        target["expectedAdditionalRevision"] = json!(revision);
    }
    if let Some(reason) = args.reason.as_deref() {
        target["reason"] = json!(reason);
    }
    let mut body = json!({
        "scope": "targets",
        "purpose": args.purpose,
        "targets": [target],
    });
    if let Some(artist) = args.artist_id.as_deref() {
        body["artistId"] = json!(public_id(artist)?);
    }
    Ok(body)
}

#[derive(Subcommand, Debug)]
pub enum ArtworkCommand {
    /// Upload raw JPEG/PNG/WebP artwork within the server-configured maximum for an artist, release, track or curation.
    Upload {
        #[arg(value_parser = ["artist", "release", "track", "curation"])]
        owner_kind: String,
        owner_id: String,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Fetch artwork from a public HTTPS image URL (or configured provider allowlist).
    Fetch {
        #[arg(value_parser = ["artist", "release", "track", "curation"])]
        owner_kind: String,
        owner_id: String,
        #[arg(long)]
        url: String,
        #[arg(long)]
        yes: bool,
    },
    /// Prune old artwork revisions.
    Prune {
        #[arg(long, default_value_t = 2)]
        keep_revisions: i32,
        #[arg(long)]
        yes: bool,
    },
    /// Enforce a derivative-cache byte budget.
    PruneCache {
        #[arg(long)]
        max_bytes: i64,
        #[arg(long)]
        yes: bool,
    },
    /// List owner artwork records with optional owner filters.
    Owners {
        #[arg(long, value_parser = ["artist", "release", "track", "curation"])]
        owner_kind: Option<String>,
        #[arg(long)]
        owner_id: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one owner artwork record and its derivatives.
    OwnerShow { id: String },
    /// Queue a worker search for review-only alternatives (paid providers may be called).
    Alternatives {
        #[arg(value_parser = ["artist", "release"])]
        owner_kind: String,
        owner_id: String,
        #[arg(long, value_parser = ["front", "artist_portrait", "artist_logo"])]
        purpose: String,
        #[arg(long)]
        yes: bool,
    },
    /// Read the status and candidates of a queued review search.
    AlternativeStatus { id: String },
    /// Save a transient review-only preview to a private file.
    AlternativePreview {
        id: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Explicitly publish one reviewed alternative.
    AlternativeSelect {
        id: String,
        #[arg(long, default_value = "fill", value_parser = ["fill", "replace"])]
        intent: String,
        #[arg(long)]
        expected_artwork_id: Option<String>,
        #[arg(long)]
        expected_revision: Option<i32>,
        #[arg(long)]
        expected_additional_artwork_id: Option<String>,
        #[arg(long)]
        expected_additional_revision: Option<i32>,
        #[arg(long, value_parser = ["incorrect", "poor_quality", "different_image"])]
        reason: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// List recent durable artwork search batches.
    Searches,
    /// Show one durable artwork search and its target progress.
    SearchShow {
        id: String,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=200))]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Cancel pending and running targets in an artwork search batch.
    SearchCancel {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Submit an artwork search batch for a missing or replacement target.
    Find {
        #[command(flatten)]
        request: ArtworkSearchArgs,
        /// Optional replay-protection key for the submission.
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Preview artwork search confirmation counts without creating work.
    Preview {
        #[command(flatten)]
        request: ArtworkSearchArgs,
    },
    /// Read server-side artwork totals for one Artist discography.
    ArtistSummary {
        artist_id: String,
        #[arg(long, default_value = "front", value_parser = ["front", "artist_portrait", "artist_logo"])]
        purpose: String,
    },
    /// List effective artwork provider readiness and limits.
    Providers,
    /// Lock an owner artwork purpose against automated replacement.
    Lock {
        #[arg(value_parser = ["artist", "release"])]
        owner_kind: String,
        owner_id: String,
        #[arg(long, value_parser = ["front", "artist_portrait", "artist_logo"])]
        purpose: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        yes: bool,
    },
    /// Release an owner artwork purpose lock.
    Unlock {
        #[arg(value_parser = ["artist", "release"])]
        owner_kind: String,
        owner_id: String,
        #[arg(long, value_parser = ["front", "artist_portrait", "artist_logo"])]
        purpose: String,
        #[arg(long)]
        yes: bool,
    },
    /// Restore a retained artwork revision as a new current primary.
    Restore {
        #[arg(value_parser = ["artist", "release"])]
        owner_kind: String,
        owner_id: String,
        #[arg(long)]
        artwork_id: String,
        #[arg(long)]
        expected_artwork_id: String,
        #[arg(long)]
        expected_revision: i32,
        #[arg(long)]
        yes: bool,
    },
    /// Read proposed identity evidence for one owner.
    Identity {
        #[arg(value_parser = ["artist", "release"])]
        owner_kind: String,
        owner_id: String,
    },
    /// List owner/purpose rejected-image exclusions.
    Exclusions {
        #[arg(value_parser = ["artist", "release"])]
        owner_kind: String,
        owner_id: String,
    },
    /// Revoke a rejected-image exclusion.
    RevokeExclusion {
        #[arg(value_parser = ["artist", "release"])]
        owner_kind: String,
        owner_id: String,
        exclusion_id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Preview the nightly missing-artwork backlog without provider calls.
    NightlyPreview,
    /// Run one bounded missing-artwork sweep immediately.
    NightlyRun {
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ProvidersCommand {
    /// List provider circuit state.
    Circuits,
    /// Reset one provider circuit.
    Reset {
        host: String,
        #[arg(long)]
        yes: bool,
    },
}

pub enum Outcome {
    Report(Value),
    Done,
    /// A report was written directly (CSV file/stdout or JSON/table file).
    Written,
}

fn parse_pair(value: &str) -> std::result::Result<(String, String), String> {
    value
        .split_once('=')
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .filter(|(key, _)| !key.is_empty())
        .ok_or_else(|| "expected NAME=VALUE".to_owned())
}

fn forbidden_context(error: CliError) -> CliError {
    if error.server_code.as_deref() != Some("forbidden") {
        return error;
    }
    let lower = error.message.to_ascii_lowercase();
    let code = if lower.contains("scope") {
        "SCOPE_REQUIRED"
    } else if lower.contains("capability") {
        "CAPABILITY_REQUIRED"
    } else {
        "AUTHORIZATION_DENIED"
    };
    CliError::new(code, error.exit, error.message).with_server_context(
        error.server_code,
        error.http_status,
        error.request_id,
    )
}

trait ErrorContext {
    fn with_server_context(
        self,
        server_code: Option<String>,
        http_status: Option<u16>,
        request_id: Option<String>,
    ) -> Self;
}

impl ErrorContext for CliError {
    fn with_server_context(
        mut self,
        server_code: Option<String>,
        http_status: Option<u16>,
        request_id: Option<String>,
    ) -> Self {
        self.server_code = server_code;
        self.http_status = http_status;
        self.request_id = request_id;
        self
    }
}

/// Validate a bounded keyset page and return its query pairs.
fn page_query(limit: Option<u32>, cursor: Option<&str>) -> Result<Vec<(String, String)>> {
    let mut query = Vec::new();
    if let Some(limit) = limit {
        if !(1..=100).contains(&limit) {
            return Err(CliError::input("limit must be between 1 and 100"));
        }
        query.push(("limit".to_owned(), limit.to_string()));
    }
    if let Some(cursor) = cursor {
        query.push(("cursor".to_owned(), cursor.to_owned()));
    }
    Ok(query)
}

/// Build an edit body from an expected revision and optional scalar fields.
fn edit_body<const N: usize>(revision: i64, fields: [(&str, Option<String>); N]) -> Value {
    let mut body = json!({"revision": revision});
    for (name, value) in fields {
        if let Some(value) = value {
            body[name] = json!(value);
        }
    }
    body
}

fn call(
    client: &ApiClient,
    method: &str,
    path: &str,
    query: &[(String, String)],
    body: Option<&Value>,
) -> Result<Value> {
    client
        .admin_request(method, path, query, body)
        .map_err(forbidden_context)
}

fn confirm(operation: &str, resource: &str, yes: bool) -> Result<()> {
    if !yes {
        return Err(CliError::new(
            "CONFIRMATION_REQUIRED",
            4,
            format!("{operation} on {resource} requires --yes; no request was sent"),
        ));
    }
    eprintln!("{}: {}", operation, output::safe_text(resource));
    Ok(())
}

fn public_id(value: &str) -> Result<&str> {
    client::validate_id(value)?;
    Ok(value)
}

/// Load and validate the explicit Release mapping list for an Artist merge.
///
/// The server requires one mapping per live source Release; `null` moves that
/// Release under the target Artist. Values are validated locally so a malformed
/// document never reaches a destructive request.
fn artist_merge_mappings(path: &Path) -> Result<Vec<Value>> {
    let value = read_json_file(path, 1024 * 1024)?;
    let items = value.as_array().ok_or_else(|| {
        CliError::input(
            "mappings file must be a JSON array of sourceReleaseId/targetReleaseId objects",
        )
    })?;
    if items.len() > 2_000 {
        return Err(CliError::input(
            "at most 2,000 Release mappings are accepted",
        ));
    }
    let mut mappings = Vec::with_capacity(items.len());
    for item in items {
        let object = item
            .as_object()
            .ok_or_else(|| CliError::input("each mapping must be a JSON object"))?;
        if object
            .keys()
            .any(|key| !matches!(key.as_str(), "sourceReleaseId" | "targetReleaseId"))
        {
            return Err(CliError::input("mapping contains an unknown field"));
        }
        let source = object
            .get("sourceReleaseId")
            .and_then(Value::as_str)
            .ok_or_else(|| CliError::input("each mapping requires sourceReleaseId"))?;
        let target = match object.get("targetReleaseId") {
            None | Some(Value::Null) => Value::Null,
            Some(Value::String(target)) => Value::String(public_id(target)?.to_owned()),
            Some(_) => {
                return Err(CliError::input(
                    "targetReleaseId must be a Release UUID or null",
                ));
            }
        };
        mappings.push(json!({
            "sourceReleaseId": public_id(source)?,
            "targetReleaseId": target
        }));
    }
    Ok(mappings)
}

fn relative_path(value: &str) -> Result<&str> {
    let path = Path::new(value);
    if value.trim().is_empty()
        || value.contains('\0')
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(CliError::input(
            "path must be nonempty, relative and free of traversal components",
        ));
    }
    Ok(value)
}

fn segment(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.len() > 128
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '?' | '#'))
    {
        return Err(CliError::input("invalid path segment"));
    }
    Ok(value)
}

fn read_json_file(path: &Path, limit: u64) -> Result<Value> {
    let metadata = fs::metadata(path).map_err(|_| CliError::io("cannot read JSON input"))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(CliError::io(
            "JSON input must be a regular file within the size bound",
        ));
    }
    let bytes = fs::read(path).map_err(|_| CliError::io("cannot read JSON input"))?;
    serde_json::from_slice(&bytes).map_err(|_| CliError::input("JSON input is malformed"))
}

pub(crate) fn create_output(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .map_err(|_| CliError::io("cannot create output file"))
}

fn write_value_file(path: &Path, value: &Value, format: Output) -> Result<()> {
    let file = create_output(path)?;
    let mut writer = io::BufWriter::new(file);
    output::write(value, format, &mut writer)
}

fn write_stream(mut response: impl Read, destination: Option<&Path>) -> Result<()> {
    match destination {
        Some(path) => {
            let file = create_output(path)?;
            let mut writer = io::BufWriter::new(file);
            io::copy(&mut response, &mut writer).map_err(|error| {
                if error.kind() == std::io::ErrorKind::BrokenPipe {
                    CliError::broken_pipe()
                } else {
                    CliError::io("cannot write streamed report")
                }
            })?;
            writer
                .flush()
                .map_err(|_| CliError::io("cannot flush streamed report"))
        }
        None => {
            let stdout = io::stdout();
            let mut writer = stdout.lock();
            io::copy(&mut response, &mut writer).map_err(|error| {
                if error.kind() == std::io::ErrorKind::BrokenPipe {
                    CliError::broken_pipe()
                } else {
                    CliError::io("cannot write streamed report")
                }
            })?;
            writer
                .flush()
                .map_err(|_| CliError::io("cannot flush stdout"))
        }
    }
}

fn report(client: &ApiClient, path: &str, args: &ReportArgs, output: Output) -> Result<Outcome> {
    let mut query = Vec::new();
    if let Some(value) = args.from_millis {
        query.push(("fromMillis".to_owned(), value.to_string()));
    }
    if let Some(value) = args.to_millis {
        query.push(("toMillis".to_owned(), value.to_string()));
    }
    if let Some(value) = &args.timezone {
        query.push(("timezone".to_owned(), value.clone()));
    }
    if matches!(output, Output::Csv) {
        query.push(("format".to_owned(), "csv".to_owned()));
        let response = client
            .admin_stream(path, &query, "text/csv")
            .map_err(forbidden_context)?;
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        if !content_type.starts_with("text/csv") {
            return Err(CliError::contract("report response is not text/csv"));
        }
        write_stream(response, args.out.as_deref())?;
        return Ok(Outcome::Written);
    }
    query.push(("format".to_owned(), "json".to_owned()));
    let value = call(client, "GET", path, &query, None)?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, output)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn curation_missing(
    client: &ApiClient,
    args: &CurationMissingArgs,
    output: Output,
) -> Result<Outcome> {
    let mut query = vec![
        (
            "minCurations".to_owned(),
            args.min_curations.unwrap_or(1).to_string(),
        ),
        (
            "includeIgnored".to_owned(),
            args.include_ignored.to_string(),
        ),
    ];
    if matches!(output, Output::Csv) {
        query.push(("format".to_owned(), "csv".to_owned()));
        let response = client
            .admin_stream("api/v1/admin/reports/curation-missing", &query, "text/csv")
            .map_err(forbidden_context)?;
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        if !content_type.starts_with("text/csv") {
            return Err(CliError::contract("report response is not text/csv"));
        }
        write_stream(response, args.out.as_deref())?;
        return Ok(Outcome::Written);
    }
    query.push(("format".to_owned(), "json".to_owned()));
    let value = call(
        client,
        "GET",
        "api/v1/admin/reports/curation-missing",
        &query,
        None,
    )?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, output)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn completeness(client: &ApiClient, args: &CompletenessArgs, output: Output) -> Result<Outcome> {
    let mut query = Vec::new();
    if let Some(value) = &args.after {
        query.push(("after".to_owned(), value.clone()));
    }
    if let Some(value) = args.limit {
        query.push(("limit".to_owned(), value.to_string()));
    }
    if matches!(output, Output::Csv) {
        query.push(("format".to_owned(), "csv".to_owned()));
        let response = client
            .admin_stream("api/v1/admin/reports/completeness", &query, "text/csv")
            .map_err(forbidden_context)?;
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        if !content_type.starts_with("text/csv") {
            return Err(CliError::contract("report response is not text/csv"));
        }
        write_stream(response, args.out.as_deref())?;
        return Ok(Outcome::Written);
    }
    query.push(("format".to_owned(), "json".to_owned()));
    let value = call(
        client,
        "GET",
        "api/v1/admin/reports/completeness",
        &query,
        None,
    )?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, output)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

pub fn run(command: &Command, client: &ApiClient, output: Output) -> Result<Outcome> {
    match command {
        Command::Reports { command } => run_reports(command, client, output),
        Command::Curation { command } => run_curation(command, client, output),
        Command::Jobs { command } => run_jobs(command, client, output),
        Command::Storage { command } => run_storage(command, client),
        Command::Catalog { command } => run_catalog(command, client),
        Command::Artwork { command } => run_artwork(command, client),
        Command::Providers { command } => run_providers(command, client),
        Command::Accounts { command } => run_accounts(command, client),
        Command::Notifications { command } => run_notifications(command, client),
        Command::DropJanitor {
            volume,
            drop_directory,
            enforce,
            yes,
            latest,
            timeout_seconds,
        } => run_drop_janitor(
            client,
            volume.as_deref(),
            drop_directory.as_deref(),
            *enforce,
            *yes,
            *latest,
            *timeout_seconds,
        ),
        Command::Ingest { command } => run_ingest(command, client),
        Command::Configuration => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/configuration",
            &[],
            None,
        )?)),
        Command::SetPurgeExtensions { extensions, yes } => {
            confirm(
                "update inbound purge extensions",
                "MELODEE_AUTO_INGEST_PURGE_EXTENSIONS",
                *yes,
            )?;
            let body = serde_json::json!({ "extensions": extensions });
            Ok(Outcome::Report(call(
                client,
                "PUT",
                "api/v1/admin/configuration/purge-extensions",
                &[],
                Some(&body),
            )?))
        }
        Command::Doctor => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/doctor",
            &[],
            None,
        )?)),
        Command::Metrics => run_metrics(client),
        Command::NowPlaying { limit } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                if !(1..=500).contains(limit) {
                    return Err(CliError::input("limit must be between 1 and 500"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/now-playing",
                &query,
                None,
            )?))
        }
        Command::MailDiagnostics => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/auth/mail-diagnostics",
            &[],
            None,
        )?)),
        Command::Api {
            operation,
            params,
            query,
            data,
            data_file,
            yes,
        } => run_api(client, operation, params, query, data, data_file, *yes),
        Command::Coverage => Ok(Outcome::Report(coverage())),
    }
}

fn curation_cli_slug(value: &str, fallback: &str) -> String {
    let mut output = String::new();
    let mut separator = false;
    for character in value.to_ascii_lowercase().chars() {
        if character.is_ascii_alphanumeric() {
            if separator && !output.is_empty() {
                output.push('-');
            }
            output.push(character);
            separator = false;
        } else {
            separator = true;
        }
        if output.len() >= 80 {
            break;
        }
    }
    let trimmed = output.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed
    }
}

fn run_curation(command: &CurationCommand, client: &ApiClient, output: Output) -> Result<Outcome> {
    match command {
        CurationCommand::Import(args) => curation_import(client, args.as_ref(), output),
        CurationCommand::Preview { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/curation-imports/{}", public_id(id)?),
            &[],
            None,
        )?)),
        CurationCommand::Get { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/curations/{}", public_id(id)?),
            &[],
            None,
        )?)),
        CurationCommand::Apply {
            id,
            revision,
            cover_file,
            cover_content_type,
            cover_url,
            yes,
        } => curation_apply(
            client,
            id,
            *revision,
            cover_file.as_deref(),
            cover_content_type.as_deref(),
            cover_url.as_deref(),
            *yes,
        ),
        CurationCommand::CoverUpload {
            id,
            file,
            content_type,
            yes,
        } => {
            confirm("upload Curation cover", id, *yes)?;
            let prepared = prepare_cover_upload(client, file, content_type.as_deref())?;
            Ok(Outcome::Report(upload_prepared_artwork(
                client,
                "curation",
                id,
                &prepared.0,
                prepared.1,
            )?))
        }
        CurationCommand::CoverFetch { id, url, yes } => {
            confirm("fetch Curation cover", id, *yes)?;
            Ok(Outcome::Report(fetch_owner_artwork(
                client, "curation", id, url,
            )?))
        }
        CurationCommand::List(args) => {
            let mut query = Vec::new();
            if let Some(value) = &args.source_id {
                query.push(("sourceId".to_owned(), value.clone()));
            }
            if let Some(value) = &args.state {
                query.push(("state".to_owned(), value.clone()));
            }
            if let Some(value) = &args.q {
                query.push(("q".to_owned(), value.clone()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/curations",
                &query,
                None,
            )?))
        }
        CurationCommand::Show(args) => {
            let mut query = Vec::new();
            if let Some(value) = args.top {
                query.push(("rankLte".to_owned(), value.to_string()));
            }
            for (key, value) in [
                ("status", args.status.as_ref()),
                ("preference", args.preference.as_ref()),
                ("tab", args.tab.as_ref()),
                ("q", args.q.as_ref()),
                ("sort", args.sort.as_ref()),
            ] {
                if let Some(value) = value {
                    query.push((key.to_owned(), value.clone()));
                }
            }
            if let Some(value) = args.limit {
                query.push(("limit".to_owned(), value.to_string()));
            }
            if let Some(value) = args.offset {
                query.push(("offset".to_owned(), value.to_string()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/curations/{}/entries", public_id(&args.id)?),
                &query,
                None,
            )?))
        }
        CurationCommand::Archive { id, revision, yes } => {
            confirm("archive Curation", id, *yes)?;
            let value = call(
                client,
                "POST",
                &format!("api/v1/admin/curations/{}/archive", public_id(id)?),
                &[],
                Some(&json!({"expectedRevision": revision})),
            )?;
            Ok(Outcome::Report(value))
        }
        CurationCommand::Restore { id, revision, yes } => {
            confirm("restore Curation", id, *yes)?;
            let value = call(
                client,
                "POST",
                &format!("api/v1/admin/curations/{}/restore", public_id(id)?),
                &[],
                Some(&json!({"expectedRevision": revision})),
            )?;
            Ok(Outcome::Report(value))
        }
        CurationCommand::Export { id, out } => {
            let value = call(
                client,
                "GET",
                &format!("api/v1/admin/curations/{}/export", public_id(id)?),
                &[],
                None,
            )?;
            if let Some(path) = out {
                write_value_file(path, &value, Output::Json)?;
                Ok(Outcome::Written)
            } else {
                Ok(Outcome::Report(value))
            }
        }
        CurationCommand::Update { id, data_file, yes } => {
            confirm("update Curation", id, *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "PATCH",
                &format!("api/v1/admin/curations/{}", public_id(id)?),
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::EditionList { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/curations/{}/editions", public_id(id)?),
            &[],
            None,
        )?)),
        CurationCommand::EditionActivate {
            id,
            edition,
            revision,
            yes,
        } => {
            confirm("activate Curation edition", edition, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/curations/{}/editions/{}/activate",
                    public_id(id)?,
                    public_id(edition)?
                ),
                &[],
                Some(&json!({"expectedRevision": revision})),
            )?))
        }
        CurationCommand::SourceList => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/curation-sources",
            &[],
            None,
        )?)),
        CurationCommand::SourceShow { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/curation-sources/{}", public_id(id)?),
            &[],
            None,
        )?)),
        CurationCommand::SourceCreate { data_file, yes } => {
            confirm("create Curation source", "new source", *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/curation-sources",
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::SourceUpdate { id, data_file, yes } => {
            confirm("update Curation source", id, *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "PATCH",
                &format!("api/v1/admin/curation-sources/{}", public_id(id)?),
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::ImportList => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/curation-imports",
            &[],
            None,
        )?)),
        CurationCommand::ImportCancel { id, yes } => {
            confirm("cancel Curation import", id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/curation-imports/{}/cancel", public_id(id)?),
                &[],
                None,
            )?))
        }
        CurationCommand::Reference { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/curation-references/{}", public_id(id)?),
            &[],
            None,
        )?)),
        CurationCommand::Preference { id, data_file, yes } => {
            confirm("set Curation preference", id, *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!(
                    "api/v1/admin/curation-references/{}/preference",
                    public_id(id)?
                ),
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::MergeReference { id, data_file, yes } => {
            confirm("merge Curation references", id, *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/curation-references/{}/merge", public_id(id)?),
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::SplitReference { id, data_file, yes } => {
            confirm("split Curation reference", id, *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/curation-references/{}/split", public_id(id)?),
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::SplitEntry {
            curation,
            entry,
            data_file,
            yes,
        } => {
            confirm("split Curation entry", entry, *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/curations/{}/entries/{}/split",
                    public_id(curation)?,
                    public_id(entry)?
                ),
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::PolicyGet {
            scope_kind,
            scope_id,
        } => {
            let mut query = Vec::new();
            if let Some(value) = scope_kind {
                query.push(("scopeKind".to_owned(), value.clone()));
            }
            if let Some(value) = scope_id {
                query.push(("scopeId".to_owned(), value.clone()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/curation-policies",
                &query,
                None,
            )?))
        }
        CurationCommand::PolicySet { data_file, yes } => {
            confirm("set Curation policy", "qualification policy", *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "PUT",
                "api/v1/admin/curation-policies",
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::PolicyPreview { data_file } => {
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/curation-policies/preview",
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::Explain { reference } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/reports/acclaim/{}", public_id(reference)?),
            &[],
            None,
        )?)),
        CurationCommand::ConfirmCandidate {
            id,
            release_id,
            data_file,
            yes,
        } => curation_candidate_decision(
            client,
            id,
            "confirm-candidate",
            release_id.as_deref(),
            None,
            data_file.as_deref(),
            *yes,
        ),
        CurationCommand::RejectCandidate {
            id,
            release_id,
            reason,
            data_file,
            yes,
        } => curation_candidate_decision(
            client,
            id,
            "reject-candidate",
            release_id.as_deref(),
            reason.as_deref(),
            data_file.as_deref(),
            *yes,
        ),
        CurationCommand::ReleaseCards(args) => {
            curation_cards(client, "api/v1/admin/releases", args, output)
        }
        CurationCommand::ArtistCards(args) => {
            curation_cards(client, "api/v1/admin/artists", args, output)
        }
        CurationCommand::ReferenceCards(args) => {
            curation_cards(client, "api/v1/admin/curation-references", args, output)
        }
        CurationCommand::Reconcile { preview, yes } => {
            curation_repair(client, "reconcile", *preview, *yes, output)
        }
        CurationCommand::Recalculate { preview, yes } => {
            curation_repair(client, "recalculate", *preview, *yes, output)
        }
        CurationCommand::ViewList => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/reports/curations/views",
            &[],
            None,
        )?)),
        CurationCommand::ViewCreate { data_file, yes } => {
            confirm("save Curation view", "report view", *yes)?;
            let body = read_json_file(data_file, 1024 * 1024)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/reports/curations/views",
                &[],
                Some(&body),
            )?))
        }
        CurationCommand::ViewDelete { id, yes } => {
            confirm("delete Curation view", id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "DELETE",
                &format!("api/v1/admin/reports/curations/views/{}", public_id(id)?),
                &[],
                None,
            )?))
        }
    }
}

fn report_json(
    client: &ApiClient,
    path: &str,
    query: &[(String, String)],
    args: &CurationReportArgs,
    _output: Output,
) -> Result<Outcome> {
    let value = call(client, "GET", path, query, None)?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, Output::Json)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn report_limit_json(
    client: &ApiClient,
    path: &str,
    args: &CurationLimitReportArgs,
    _output: Output,
) -> Result<Outcome> {
    let mut query = Vec::new();
    if let Some(limit) = args.limit {
        query.push(("limit".to_owned(), limit.to_string()));
    }
    let value = call(client, "GET", path, &query, None)?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, Output::Json)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn report_acclaim(client: &ApiClient, args: &AcclaimArgs, _output: Output) -> Result<Outcome> {
    let mut query = Vec::new();
    if let Some(scope) = &args.score_scope {
        query.push(("scoreScope".to_owned(), scope.clone()));
    }
    for id in &args.curation_ids {
        query.push(("curationId".to_owned(), id.clone()));
    }
    if let Some(value) = args.min_support {
        query.push(("minSupport".to_owned(), value.to_string()));
    }
    if args.missing {
        query.push(("missing".to_owned(), "true".to_owned()));
    }
    if let Some(value) = &args.genre {
        query.push(("genre".to_owned(), value.clone()));
    }
    if args.include_boundary_ties {
        query.push(("includeBoundaryTies".to_owned(), "true".to_owned()));
    }
    if let Some(value) = args.limit {
        query.push(("limit".to_owned(), value.to_string()));
    }
    let value = call(client, "GET", "api/v1/admin/reports/acclaim", &query, None)?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, Output::Json)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn report_plan(client: &ApiClient, args: &CurationPlanArgs, _output: Output) -> Result<Outcome> {
    let body = json!({
        "budget": args.budget,
        "strategy": args.strategy,
        "includeIgnored": args.include_ignored,
    });
    let value = call(
        client,
        "POST",
        "api/v1/admin/reports/curations/acquisition-plan",
        &[],
        Some(&body),
    )?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, Output::Json)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn curation_cards(
    client: &ApiClient,
    base: &str,
    args: &CurationCardArgs,
    _output: Output,
) -> Result<Outcome> {
    let mut query = Vec::new();
    if args.include_historical {
        query.push(("includeHistorical".to_owned(), "true".to_owned()));
    }
    if let Some(limit) = args.limit {
        query.push(("limit".to_owned(), limit.to_string()));
    }
    let path = format!("{base}/{}/curations", public_id(&args.id)?);
    let value = call(client, "GET", &path, &query, None)?;
    if let Some(path) = &args.out {
        write_value_file(path, &value, Output::Json)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn curation_repair(
    client: &ApiClient,
    mode: &str,
    preview: bool,
    yes: bool,
    _output: Output,
) -> Result<Outcome> {
    if !preview {
        confirm(mode, "Curation collection state", yes)?;
    }
    let value = call(
        client,
        "POST",
        &format!("api/v1/admin/curations/{mode}"),
        &[],
        Some(&json!({"preview": preview})),
    )?;
    Ok(Outcome::Report(value))
}

const MAX_CURATION_IMPORT_STDIN_BYTES: u64 = 30 * 1024 * 1024;

enum CoverAction {
    None,
    Upload {
        content_type: String,
        bytes: Vec<u8>,
    },
    FetchUrl {
        url: String,
    },
}

fn validate_cover_flags(
    cover_file: Option<&Path>,
    cover_content_type: Option<&str>,
    cover_url: Option<&str>,
) -> Result<()> {
    if cover_file.is_some() && cover_url.is_some() {
        return Err(CliError::input(
            "specify at most one of --cover-file or --cover-url",
        ));
    }
    if cover_content_type.is_some() && cover_file.is_none() {
        return Err(CliError::input(
            "--cover-content-type requires --cover-file",
        ));
    }
    Ok(())
}

fn prepare_cover_action(
    client: &ApiClient,
    cover_file: Option<&Path>,
    cover_content_type: Option<&str>,
    cover_url: Option<&str>,
) -> Result<CoverAction> {
    validate_cover_flags(cover_file, cover_content_type, cover_url)?;
    if let Some(path) = cover_file {
        let (content_type, bytes) = prepare_cover_upload(client, path, cover_content_type)?;
        Ok(CoverAction::Upload {
            content_type,
            bytes,
        })
    } else if let Some(url) = cover_url {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return Err(CliError::input("--cover-url must not be empty"));
        }
        Ok(CoverAction::FetchUrl {
            url: trimmed.to_owned(),
        })
    } else {
        Ok(CoverAction::None)
    }
}

fn attach_curation_cover(
    client: &ApiClient,
    published: &Value,
    cover: CoverAction,
) -> Result<Option<Value>> {
    if matches!(cover, CoverAction::None) {
        return Ok(None);
    }
    let curation_id = published["curationId"]
        .as_str()
        .ok_or_else(|| CliError::contract("apply response has no curationId"))?;
    let result = match cover {
        CoverAction::None => return Ok(None),
        CoverAction::Upload {
            content_type,
            bytes,
        } => upload_prepared_artwork(client, "curation", curation_id, &content_type, bytes),
        CoverAction::FetchUrl { url } => fetch_owner_artwork(client, "curation", curation_id, &url),
    };
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) => Err(CliError::input(format!(
            "Curation {curation_id} was published, but attaching its cover failed: {error}. Retry with `melodee admin curation cover-upload {curation_id} --file ... --yes` or `melodee admin curation cover-fetch {curation_id} --url ... --yes`."
        ))),
    }
}

fn curation_apply(
    client: &ApiClient,
    id: &str,
    revision: i64,
    cover_file: Option<&Path>,
    cover_content_type: Option<&str>,
    cover_url: Option<&str>,
    yes: bool,
) -> Result<Outcome> {
    validate_cover_flags(cover_file, cover_content_type, cover_url)?;
    confirm("publish Curation import", id, yes)?;
    let cover = prepare_cover_action(client, cover_file, cover_content_type, cover_url)?;
    let mut value = call(
        client,
        "POST",
        &format!("api/v1/admin/curation-imports/{}/apply", public_id(id)?),
        &[],
        Some(&json!({"expectedRevision": revision})),
    )?;
    if let Some(cover_value) = attach_curation_cover(client, &value, cover)? {
        value["cover"] = cover_value;
    }
    Ok(Outcome::Report(value))
}

fn has_metadata_override(args: &CurationImportArgs) -> bool {
    args.title.is_some()
        || args.source_key.is_some()
        || args.curation_key.is_some()
        || args.edition_key.is_some()
        || args.source_name.is_some()
        || args.classification.is_some()
        || args.ordering.is_some()
        || args.scoring
        || args.description.is_some()
        || args.source_url.is_some()
        || args.curator.is_some()
        || args.period.is_some()
        || args.genre.is_some()
        || !args.tags.is_empty()
        || args.weight.is_some()
}

fn apply_curation_metadata_overrides(
    object: &mut serde_json::Map<String, Value>,
    args: &CurationImportArgs,
) {
    for (key, value) in [
        ("sourceKey", args.source_key.as_ref()),
        ("sourceName", args.source_name.as_ref()),
        ("curationKey", args.curation_key.as_ref()),
        ("editionKey", args.edition_key.as_ref()),
        ("title", args.title.as_ref()),
        ("classification", args.classification.as_ref()),
        ("ordering", args.ordering.as_ref()),
        ("description", args.description.as_ref()),
        ("sourceUrl", args.source_url.as_ref()),
        ("curator", args.curator.as_ref()),
        ("period", args.period.as_ref()),
        ("genre", args.genre.as_ref()),
        ("weightSuggested", args.weight.as_ref()),
    ] {
        if let Some(value) = value {
            object.insert(key.to_owned(), json!(value));
        }
    }
    if args.scoring {
        object.insert("scoringSuggested".to_owned(), json!(true));
    }
    if !args.tags.is_empty() {
        object.insert("tags".to_owned(), json!(args.tags));
    }
}

fn build_curation_import_metadata(
    args: &CurationImportArgs,
    input_kind: CurationImportKind,
) -> Result<Option<Value>> {
    if let Some(path) = &args.metadata_file {
        let mut value = read_json_file(path, 1024 * 1024)?;
        let object = value
            .as_object_mut()
            .ok_or_else(|| CliError::input("--metadata-file must contain a JSON object"))?;
        apply_curation_metadata_overrides(object, args);
        return Ok(Some(value));
    }
    if matches!(
        input_kind,
        CurationImportKind::Url | CurationImportKind::Json
    ) && !has_metadata_override(args)
    {
        return Ok(None);
    }
    let default_title = args
        .title
        .clone()
        .or_else(|| {
            args.file
                .as_ref()
                .filter(|path| path.as_os_str() != "-")
                .and_then(|path| path.file_stem())
                .and_then(|value| value.to_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "Imported Curation".to_owned());
    let default_source_key = args
        .source_key
        .clone()
        .or_else(|| {
            args.source_name
                .as_deref()
                .map(|name| curation_cli_slug(name, "local"))
        })
        .unwrap_or_else(|| "local".to_owned());
    let mut base = json!({
        "sourceKey": default_source_key,
        "sourceName": "Local import",
        "curationKey": curation_cli_slug(&default_title, "curation"),
        "editionKey": "initial",
        "title": default_title,
        "classification": "editorial",
        "ordering": "unranked",
        "scoringSuggested": false,
        "tags": [],
        "exclusions": []
    });
    if let Some(object) = base.as_object_mut() {
        apply_curation_metadata_overrides(object, args);
    }
    Ok(Some(base))
}

fn collect_import_diagnostics(detailed: &Value) -> Vec<String> {
    let mut issues = Vec::new();
    if let Some(doc_diags) = detailed["diagnostics"].as_array() {
        for diag in doc_diags {
            let code = diag["code"].as_str().unwrap_or("diagnostic");
            let message = diag["message"].as_str().unwrap_or("invalid import input");
            if let Some(line) = diag["line"].as_i64() {
                issues.push(format!("line {line} [{code}]: {message}"));
            } else {
                issues.push(format!("[{code}]: {message}"));
            }
        }
    }
    if let Some(rows) = detailed["rows"].as_array() {
        for row in rows {
            if let Some(diagnostic) = row["diagnostic"]
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let line = row["lineNumber"].as_i64().unwrap_or(0);
                issues.push(format!("line {line}: {diagnostic}"));
            }
        }
    }
    issues
}

fn curation_import(
    client: &ApiClient,
    args: &CurationImportArgs,
    output: Output,
) -> Result<Outcome> {
    let selected = usize::from(args.url.is_some())
        + usize::from(args.file.is_some())
        + usize::from(args.text.is_some());
    if selected != 1 {
        return Err(CliError::input(
            "specify exactly one of --url, --file or --text",
        ));
    }
    validate_cover_flags(
        args.cover_file.as_deref(),
        args.cover_content_type.as_deref(),
        args.cover_url.as_deref(),
    )?;
    if (args.cover_file.is_some() || args.cover_url.is_some()) && !args.apply {
        return Err(CliError::input(
            "--cover-file and --cover-url require --apply (or upload/fetch the cover after publishing)",
        ));
    }
    let is_stdin = args
        .file
        .as_ref()
        .is_some_and(|path| path.as_os_str() == "-");
    let inferred_kind = if args.url.is_some() {
        CurationImportKind::Url
    } else if let Some(kind) = args.kind {
        kind
    } else if let Some(path) = &args.file {
        if is_stdin {
            CurationImportKind::Paste
        } else {
            match path
                .extension()
                .and_then(|value| value.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("json") => CurationImportKind::Json,
                Some("csv") => CurationImportKind::Csv,
                Some("tsv") => CurationImportKind::Tsv,
                Some("html") | Some("htm") => CurationImportKind::Html,
                Some("md") | Some("markdown") => CurationImportKind::Markdown,
                Some("xlsx") => CurationImportKind::Xlsx,
                _ => CurationImportKind::Paste,
            }
        }
    } else {
        CurationImportKind::Paste
    };
    let input_kind = args.kind.unwrap_or(inferred_kind);
    if args.url.is_some() && !matches!(input_kind, CurationImportKind::Url) {
        return Err(CliError::input("--url requires input kind url"));
    }
    if args.file.is_some() && matches!(input_kind, CurationImportKind::Url) {
        return Err(CliError::input("--file cannot use input kind url"));
    }
    if args.apply && matches!(input_kind, CurationImportKind::Url) {
        return Err(CliError::input(
            "--apply cannot be used with async --url imports; stage first, inspect with `melodee admin curation preview <id>`, then run `apply`",
        ));
    }
    let cover_action = if args.apply {
        let label = args.title.as_deref().unwrap_or("imported Curation");
        confirm("publish Curation import", label, args.yes)?;
        prepare_cover_action(
            client,
            args.cover_file.as_deref(),
            args.cover_content_type.as_deref(),
            args.cover_url.as_deref(),
        )?
    } else {
        CoverAction::None
    };

    let mut body = json!({"inputKind": input_kind.as_str()});
    if let Some(url) = &args.url {
        body["url"] = json!(url);
    }
    if let Some(path) = &args.file {
        if is_stdin {
            if matches!(input_kind, CurationImportKind::Xlsx) {
                return Err(CliError::input(
                    "XLSX input requires a regular file path, not stdin (-)",
                ));
            }
            let bytes = crate::io::read_limit(io::stdin().lock(), MAX_CURATION_IMPORT_STDIN_BYTES)?;
            let text = String::from_utf8(bytes)
                .map_err(|_| CliError::input("stdin import input must be valid UTF-8"))?;
            body["fileName"] = json!("stdin");
            body["text"] = json!(text);
        } else {
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("input")
                .to_owned();
            body["fileName"] = json!(file_name);
            if matches!(input_kind, CurationImportKind::Xlsx) {
                use base64::Engine as _;
                let bytes = fs::read(path).map_err(|error| {
                    CliError::input(format!("cannot read {}: {error}", path.display()))
                })?;
                body["fileBase64"] = json!(base64::engine::general_purpose::STANDARD.encode(bytes));
            } else {
                let text = fs::read_to_string(path).map_err(|error| {
                    CliError::input(format!("cannot read {}: {error}", path.display()))
                })?;
                body["text"] = json!(text);
            }
        }
    }
    if let Some(text) = &args.text {
        body["text"] = json!(text);
    }
    if let Some(worksheet) = &args.worksheet {
        body["worksheet"] = json!(worksheet);
    }
    if let Some(metadata) = build_curation_import_metadata(args, input_kind)? {
        body["metadata"] = metadata;
    }

    let created = call(
        client,
        "POST",
        "api/v1/admin/curation-imports",
        &[],
        Some(&body),
    )?;
    if args.apply || args.preview {
        let import_id = created["id"]
            .as_str()
            .ok_or_else(|| CliError::contract("import response has no id"))?;
        let detailed = call(
            client,
            "GET",
            &format!("api/v1/admin/curation-imports/{}", public_id(import_id)?),
            &[],
            None,
        )?;
        if !args.apply {
            return Ok(Outcome::Report(detailed));
        }
        let issues = collect_import_diagnostics(&detailed);
        if !issues.is_empty() {
            let preview_list = issues.into_iter().take(5).collect::<Vec<_>>().join("; ");
            return Err(CliError::input(format!(
                "staged import {import_id} has diagnostics and was not published (inspect with `melodee admin curation preview {import_id}`): {preview_list}"
            )));
        }
        let revision = detailed["revision"]
            .as_i64()
            .ok_or_else(|| CliError::contract("staged import detail has no revision"))?;
        let published = call(
            client,
            "POST",
            &format!(
                "api/v1/admin/curation-imports/{}/apply",
                public_id(import_id)?
            ),
            &[],
            Some(&json!({"expectedRevision": revision})),
        )?;
        let mut response = json!({
            "import": detailed,
            "published": published,
        });
        if let Some(cover_value) = attach_curation_cover(client, &published, cover_action)? {
            response["cover"] = cover_value;
        }
        return Ok(Outcome::Report(response));
    }
    let _ = output;
    Ok(Outcome::Report(created))
}

fn run_reports(command: &ReportsCommand, client: &ApiClient, output: Output) -> Result<Outcome> {
    match command {
        ReportsCommand::Catalog(args) => {
            report(client, "api/v1/admin/reports/catalog", args, output)
        }
        ReportsCommand::Ingestion(args) => {
            report(client, "api/v1/admin/reports/ingestion", args, output)
        }
        ReportsCommand::Storage(args) => {
            report(client, "api/v1/admin/reports/storage", args, output)
        }
        ReportsCommand::Jobs(args) => report(client, "api/v1/admin/reports/jobs", args, output),
        ReportsCommand::Providers(args) => {
            report(client, "api/v1/admin/reports/providers", args, output)
        }
        ReportsCommand::Quality(args) => {
            report(client, "api/v1/admin/reports/quality", args, output)
        }
        ReportsCommand::Completeness(args) => completeness(client, args, output),
        ReportsCommand::CurationMissing(args) => curation_missing(client, args, output),
        ReportsCommand::Acclaim(args) => report_acclaim(client, args, output),
        ReportsCommand::CurationOverview(args) => report_json(
            client,
            "api/v1/admin/reports/curations/overview",
            &[],
            args,
            output,
        ),
        ReportsCommand::CurationCompletion(args) => report_json(
            client,
            "api/v1/admin/reports/curations/completion",
            &[],
            args,
            output,
        ),
        ReportsCommand::CurationAppearances(args) => report_limit_json(
            client,
            "api/v1/admin/reports/curations/appearances",
            args,
            output,
        ),
        ReportsCommand::CurationMissingArtists(args) => report_json(
            client,
            "api/v1/admin/reports/curations/missing-artists",
            &[],
            args,
            output,
        ),
        ReportsCommand::CurationByArtist(args) => report_json(
            client,
            "api/v1/admin/reports/curations/by-artist",
            &[],
            args,
            output,
        ),
        ReportsCommand::CurationDecadeGenre(args) => report_json(
            client,
            "api/v1/admin/reports/curations/decade-genre",
            &[],
            args,
            output,
        ),
        ReportsCommand::CurationOverlap(args) => report_json(
            client,
            "api/v1/admin/reports/curations/overlap",
            &[],
            args,
            output,
        ),
        ReportsCommand::CurationSources(args) => report_json(
            client,
            "api/v1/admin/reports/curations/sources",
            &[],
            args,
            output,
        ),
        ReportsCommand::CurationProgress(args) => report_limit_json(
            client,
            "api/v1/admin/reports/curations/progress",
            args,
            output,
        ),
        ReportsCommand::CurationPlan(args) => report_plan(client, args, output),
        ReportsCommand::MissingReleaseArtwork(args) => report(
            client,
            "api/v1/admin/reports/releases/missing-artwork",
            args,
            output,
        ),
        ReportsCommand::MissingArtistArtwork(args) => report(
            client,
            "api/v1/admin/reports/artists/missing-artwork",
            args,
            output,
        ),
        ReportsCommand::Highlights => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/reports/highlights",
            &[],
            None,
        )?)),
        ReportsCommand::Snapshots => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/reports/snapshots",
            &[],
            None,
        )?)),
        ReportsCommand::Snapshot { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/reports/snapshots/{}", public_id(id)?),
            &[],
            None,
        )?)),
        ReportsCommand::Capture { kind } => Ok(Outcome::Report(call(
            client,
            "POST",
            "api/v1/admin/reports/snapshots",
            &[],
            Some(&json!({"kind": kind.as_str()})),
        )?)),
    }
}

fn run_jobs(command: &JobsCommand, client: &ApiClient, output: Output) -> Result<Outcome> {
    match command {
        JobsCommand::List {
            limit,
            cursor,
            state,
            kind,
            from_millis,
            to_millis,
            schedule,
            volume,
            active,
        } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                if !(1..=100).contains(limit) {
                    return Err(CliError::input("limit must be between 1 and 100"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(cursor) = cursor {
                query.push(("cursor".to_owned(), cursor.clone()));
            }
            if let Some(state) = state {
                query.push(("state".to_owned(), state.clone()));
            }
            if let Some(kind) = kind {
                query.push(("kind".to_owned(), kind.clone()));
            }
            if let Some(from) = from_millis {
                query.push(("fromMillis".to_owned(), from.to_string()));
            }
            if let Some(to) = to_millis {
                query.push(("toMillis".to_owned(), to.to_string()));
            }
            if let Some(schedule) = schedule {
                query.push(("schedule".to_owned(), public_id(schedule)?.to_owned()));
            }
            if let Some(volume) = volume {
                query.push(("volume".to_owned(), public_id(volume)?.to_owned()));
            }
            if *active {
                query.push(("active".to_owned(), "true".to_owned()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/jobs",
                &query,
                None,
            )?))
        }
        JobsCommand::Controls => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/job-controls",
            &[],
            None,
        )?)),
        JobsCommand::Control {
            kind,
            enable,
            disable,
            pause,
            resume,
            max_running,
            timeout_ms,
            max_attempts,
            expected_revision,
            priority_delta,
            retry_delay_ms,
            batch_size,
        } => {
            let enabled = match (enable, disable) {
                (true, false) => true,
                (false, true) => false,
                _ => return Err(CliError::input("pass exactly one of --enable or --disable")),
            };
            let paused = match (pause, resume) {
                (true, false) => true,
                (false, true) => false,
                _ => return Err(CliError::input("pass exactly one of --pause or --resume")),
            };
            let mut body = json!({
                "enabled": enabled,
                "paused": paused,
                "maxRunning": max_running,
                "timeoutMs": timeout_ms,
                "maxAttempts": max_attempts,
                "expectedRevision": expected_revision
            });
            if let Some(value) = priority_delta {
                body["priorityDelta"] = json!(value);
            }
            if let Some(value) = retry_delay_ms {
                body["retryDelayMs"] = json!(value);
            }
            if let Some(value) = batch_size {
                body["batchSize"] = json!(value);
            }
            Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!("api/v1/admin/job-controls/{}", segment(kind)?),
                &[],
                Some(&body),
            )?))
        }
        JobsCommand::Schedules => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/job-schedules",
            &[],
            None,
        )?)),
        JobsCommand::ScheduleCreate {
            kind,
            interval_ms,
            next_run_at_millis,
            overlap_policy,
            payload,
        } => {
            let mut body = json!({
                "kind": kind,
                "intervalMs": interval_ms,
                "nextRunAtMillis": next_run_at_millis
            });
            if let Some(value) = overlap_policy {
                body["overlapPolicy"] = json!(value);
            }
            if let Some(value) = payload {
                body["payload"] = json!(value);
            }
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/job-schedules",
                &[],
                Some(&body),
            )?))
        }
        JobsCommand::ScheduleUpdate {
            id: schedule,
            enabled,
            expected_revision,
        } => Ok(Outcome::Report(call(
            client,
            "PUT",
            &format!("api/v1/admin/job-schedules/{}", public_id(schedule)?),
            &[],
            Some(&json!({"enabled": enabled, "expectedRevision": expected_revision})),
        )?)),
        JobsCommand::ScheduleDelete { id: schedule, yes } => {
            confirm("delete job schedule", schedule, *yes)?;
            let value = call(
                client,
                "DELETE",
                &format!("api/v1/admin/job-schedules/{}", public_id(schedule)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"deleted": true, "schedule_id": schedule})
            } else {
                value
            }))
        }
        JobsCommand::RunDue => {
            let value = call(
                client,
                "POST",
                "api/v1/admin/job-schedules/run-due",
                &[],
                Some(&json!({})),
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"ran": true})
            } else {
                value
            }))
        }
        JobsCommand::Show { id: job } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/jobs/{}", public_id(job)?),
            &[],
            None,
        )?)),
        JobsCommand::Cancel {
            id: job,
            reason,
            yes,
        } => {
            confirm("cancel job", job, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/jobs/{}/cancel", public_id(job)?),
                &[],
                Some(&json!({"reason": reason})),
            )?))
        }
        JobsCommand::Retry { id: job, reason } => Ok(Outcome::Report(call(
            client,
            "POST",
            &format!("api/v1/admin/jobs/{}/retry", public_id(job)?),
            &[],
            Some(&json!({"reason": reason})),
        )?)),
        JobsCommand::EnqueueIngest {
            volume,
            source_path,
            generation,
            current_year,
            main_artist_kind,
            credit_kind,
        } => {
            if *generation == 0 || !(1900..=2200).contains(current_year) {
                return Err(CliError::input(
                    "generation must be at least 1 and current year must be 1900..=2200",
                ));
            }
            let body = json!({
                "volume": public_id(volume)?,
                "sourcePath": relative_path(source_path)?,
                "generation": generation,
                "currentYear": current_year,
                "mainArtistKind": main_artist_kind,
                "creditKind": credit_kind,
            });
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/jobs/ingest",
                &[],
                Some(&body),
            )?))
        }
        JobsCommand::EnqueueNormalize {
            volume,
            source_path,
            output_path,
        } => {
            let source = relative_path(source_path)?;
            let output = relative_path(output_path)?;
            let mp3 = std::path::Path::new(output)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3"));
            if source == output || !mp3 {
                return Err(CliError::input(
                    "normalize output must be a distinct .mp3 path",
                ));
            }
            let body = json!({
                "volume": public_id(volume)?,
                "sourcePath": source,
                "outputPath": output,
            });
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/jobs/normalize",
                &[],
                Some(&body),
            )?))
        }
        JobsCommand::Progress {
            id: job,
            stage,
            percent,
            bytes_processed,
        } => {
            let mut body = json!({"stage": stage});
            if let Some(value) = percent {
                body["percent"] = json!(value);
            }
            if let Some(value) = bytes_processed {
                body["bytesProcessed"] = json!(value);
            }
            let value = call(
                client,
                "PUT",
                &format!("api/v1/admin/jobs/{}/progress", public_id(job)?),
                &[],
                Some(&body),
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"updated": true, "job_id": job})
            } else {
                value
            }))
        }
        JobsCommand::Events { id: job } => watch_job(client, public_id(job)?, true, output),
        JobsCommand::Watch { id: job } => watch_job(client, public_id(job)?, false, output),
    }
}

fn run_storage(command: &StorageCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        StorageCommand::Volumes => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/storage/volumes",
            &[],
            None,
        )?)),
        StorageCommand::Show { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/storage/volumes/{}", public_id(id)?),
            &[],
            None,
        )?)),
        StorageCommand::Asset { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/storage/assets/{}", public_id(id)?),
            &[],
            None,
        )?)),
        StorageCommand::Assets(args) => {
            let mut query = Vec::new();
            if let Some(limit) = args.limit {
                if !(1..=100).contains(&limit) {
                    return Err(CliError::input("limit must be between 1 and 100"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            for (name, value) in [
                ("cursor", args.cursor.as_ref()),
                ("format", args.format.as_ref()),
                ("availability", args.availability.as_ref()),
                ("integrity", args.integrity.as_ref()),
            ] {
                if let Some(value) = value {
                    query.push((name.to_owned(), value.clone()));
                }
            }
            if let Some(track) = &args.track {
                query.push(("track".to_owned(), public_id(track)?.to_owned()));
            }
            if let Some(volume) = &args.volume {
                query.push(("volume".to_owned(), public_id(volume)?.to_owned()));
            }
            if let Some(from) = args.from_millis {
                query.push(("fromMillis".to_owned(), from.to_string()));
            }
            if let Some(to) = args.to_millis {
                query.push(("toMillis".to_owned(), to.to_string()));
            }
            if args.preferred {
                query.push(("preferred".to_owned(), "true".to_owned()));
            }
            if args.quarantined {
                query.push(("quarantined".to_owned(), "true".to_owned()));
            }
            if args.locked {
                query.push(("locked".to_owned(), "true".to_owned()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/storage/assets",
                &query,
                None,
            )?))
        }
        StorageCommand::Inbound {
            volume,
            path,
            limit,
        } => {
            let mut query = vec![("volume".to_owned(), public_id(volume)?.to_owned())];
            if let Some(path) = path {
                query.push(("path".to_owned(), relative_path(path)?.to_owned()));
            }
            if let Some(limit) = limit {
                if !(1..=100).contains(limit) {
                    return Err(CliError::input("limit must be between 1 and 100"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/storage/inbound",
                &query,
                None,
            )?))
        }
        StorageCommand::InboundReviews {
            volume,
            path,
            limit,
            review_limit,
        } => {
            let mut query = vec![("volume".to_owned(), public_id(volume)?.to_owned())];
            if let Some(path) = path {
                query.push(("path".to_owned(), relative_path(path)?.to_owned()));
            }
            if let Some(limit) = limit {
                if !(1..=200).contains(limit) {
                    return Err(CliError::input("limit must be between 1 and 200"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(limit) = review_limit {
                if !(1..=200).contains(limit) {
                    return Err(CliError::input("review limit must be between 1 and 200"));
                }
                query.push(("reviewLimit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/storage/inbound/reviews",
                &query,
                None,
            )?))
        }
        StorageCommand::InboundAction {
            volume,
            path,
            action,
            reason,
            metadata_file,
            yes,
        } => {
            if !matches!(
                action.as_str(),
                "retry" | "ignore" | "unignore" | "metadata"
            ) {
                return Err(CliError::input(
                    "action must be retry, ignore, unignore or metadata",
                ));
            }
            if matches!(action.as_str(), "ignore" | "metadata") {
                confirm("inbound action", path, *yes)?;
            }
            let mut body = json!({
                "volume": public_id(volume)?,
                "path": relative_path(path)?,
                "action": action,
            });
            if let Some(reason) = reason {
                if reason.trim().is_empty() || reason.chars().count() > 1000 {
                    return Err(CliError::input(
                        "reason must be between 1 and 1000 characters",
                    ));
                }
                body["reason"] = json!(reason);
            }
            if action == "metadata" {
                let Some(file) = metadata_file else {
                    return Err(CliError::input(
                        "metadata action requires --metadata-file JSON",
                    ));
                };
                let text = fs::read_to_string(file)
                    .map_err(|error| CliError::input(format!("read metadata file: {error}")))?;
                if text.len() > 256 * 1024 {
                    return Err(CliError::input("metadata override must be at most 256 KiB"));
                }
                let metadata: Value = serde_json::from_str(&text)
                    .map_err(|error| CliError::input(format!("metadata JSON: {error}")))?;
                if !metadata.is_object() {
                    return Err(CliError::input("metadata override must be a JSON object"));
                }
                body["metadata"] = metadata;
            }
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/storage/inbound/actions",
                &[],
                Some(&body),
            )?))
        }
        StorageCommand::VolumeUpdate {
            id: volume,
            status,
            priority,
            expected_owner_epoch,
            min_free_bytes,
            yes,
        } => {
            confirm("update storage volume", volume, *yes)?;
            let mut body = json!({
                "status": status,
                "priority": priority,
                "expectedOwnerEpoch": expected_owner_epoch
            });
            if let Some(value) = min_free_bytes {
                body["minFreeBytes"] = json!(value);
            }
            Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!("api/v1/admin/storage/volumes/{}", public_id(volume)?),
                &[],
                Some(&body),
            )?))
        }
        StorageCommand::Move {
            asset_id,
            target_volume_id,
            target_owner_epoch,
            yes,
        } => {
            confirm("move media asset", asset_id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/storage/assets/{}/move", public_id(asset_id)?),
                &[],
                Some(&json!({
                    "targetVolumeId": public_id(target_volume_id)?,
                    "targetOwnerEpoch": target_owner_epoch
                })),
            )?))
        }
        StorageCommand::EnqueueMove {
            asset_id,
            target_volume_id,
            yes,
        } => {
            confirm("queue media asset move", asset_id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/storage/assets/{}/move-jobs",
                    public_id(asset_id)?
                ),
                &[],
                Some(&json!({"targetVolumeId": public_id(target_volume_id)?})),
            )?))
        }
        StorageCommand::Quarantine { asset_id, yes } => {
            confirm("quarantine media asset", asset_id, *yes)?;
            let value = call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/storage/assets/{}/quarantine",
                    public_id(asset_id)?
                ),
                &[],
                Some(&json!({})),
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"quarantined": true, "asset_id": asset_id})
            } else {
                value
            }))
        }
        StorageCommand::Release { asset_id } => {
            let value = call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/storage/assets/{}/release-quarantine",
                    public_id(asset_id)?
                ),
                &[],
                Some(&json!({})),
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"released": true, "asset_id": asset_id})
            } else {
                value
            }))
        }
    }
}

fn watch_job(client: &ApiClient, job: &str, once: bool, output: Output) -> Result<Outcome> {
    if matches!(output, Output::Csv) {
        return Err(CliError::input(
            "SSE job events support table or JSON output, not CSV",
        ));
    }
    let query = if once {
        vec![("once".to_owned(), "true".to_owned())]
    } else {
        Vec::new()
    };
    let response = client
        .admin_stream(
            &format!("api/v1/admin/jobs/{}/events", public_id(job)?),
            &query,
            "text/event-stream",
        )
        .map_err(forbidden_context)?;
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !content_type.starts_with("text/event-stream") {
        return Err(CliError::contract(
            "job events response is not text/event-stream",
        ));
    }
    let mut reader = BufReader::new(response);
    let mut data = String::new();
    let mut line = String::new();
    let mut emitted = 0_u64;
    loop {
        line.clear();
        let read = reader
            .read_line(&mut line)
            .map_err(|_| CliError::transport("job event stream was interrupted"))?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if let Some(rest) = trimmed.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.trim_start());
        } else if trimmed.is_empty() && !data.is_empty() {
            let value: Value = serde_json::from_str(&data)
                .map_err(|_| CliError::contract("job event is not valid JSON"))?;
            data.clear();
            emitted += 1;
            if matches!(output, Output::Json) {
                serde_json::to_writer(io::stdout().lock(), &value)
                    .map_err(|_| CliError::io("cannot write job event"))?;
                println!();
            } else {
                output::write(&value, Output::Table, &mut io::stdout().lock())?;
            }
            if once {
                return Ok(Outcome::Done);
            }
        }
    }
    if once && emitted == 0 {
        return Err(CliError::transport(
            "job event stream ended without an event",
        ));
    }
    if !once {
        return Err(CliError::transport(
            "job event stream ended before cancellation; the job may still be running",
        ));
    }
    Ok(Outcome::Done)
}

fn run_catalog(command: &CatalogCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        CatalogCommand::Artist { command } => match command {
            ArtistCommand::Inspect {
                artist,
                include_curation_cards,
                max_releases,
            } => Ok(Outcome::Report(inspect_artist(
                client,
                artist,
                *include_curation_cards,
                *max_releases,
            )?)),
            ArtistCommand::AliasList {
                id: artist,
                limit,
                cursor,
            } => {
                let query = page_query(*limit, cursor.as_deref())?;
                Ok(Outcome::Report(call(
                    client,
                    "GET",
                    &format!("api/v1/admin/artists/{}/aliases", public_id(artist)?),
                    &query,
                    None,
                )?))
            }
            ArtistCommand::Alias {
                id: artist,
                name,
                scope,
                if_missing,
            } => Ok(Outcome::Report(create_alias_with_idempotency(
                client,
                &format!("api/v1/admin/artists/{}/aliases", public_id(artist)?),
                "artist",
                artist,
                name,
                scope,
                *if_missing,
            )?)),
            ArtistCommand::AliasUpdate {
                id: artist,
                alias,
                name,
                scope,
                yes,
            } => {
                confirm("update Artist alias", alias, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "PATCH",
                    &format!(
                        "api/v1/admin/artists/{}/aliases/{}",
                        public_id(artist)?,
                        public_id(alias)?
                    ),
                    &[],
                    Some(&json!({"name": name, "scope": scope})),
                )?))
            }
            ArtistCommand::AliasDelete {
                id: artist,
                alias,
                yes,
            } => {
                confirm("delete Artist alias", alias, *yes)?;
                let value = call(
                    client,
                    "DELETE",
                    &format!(
                        "api/v1/admin/artists/{}/aliases/{}",
                        public_id(artist)?,
                        public_id(alias)?
                    ),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"deleted": true, "alias": alias})
                } else {
                    value
                }))
            }
            ArtistCommand::Locks { id: artist } => Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/artists/{}/locks", public_id(artist)?),
                &[],
                None,
            )?)),
            ArtistCommand::Lock {
                id: artist,
                field,
                value,
                reason,
            } => Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!(
                    "api/v1/admin/artists/{}/locks/{}",
                    public_id(artist)?,
                    segment(field)?
                ),
                &[],
                Some(&json!({"value": value, "reason": reason})),
            )?)),
            ArtistCommand::Unlock { id: artist, field } => {
                let value = call(
                    client,
                    "DELETE",
                    &format!(
                        "api/v1/admin/artists/{}/locks/{}",
                        public_id(artist)?,
                        segment(field)?
                    ),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"unlocked": true, "field": field})
                } else {
                    value
                }))
            }
            ArtistCommand::Update {
                id: artist,
                revision,
                display_name,
                sort_name,
                kind,
                yes,
            } => {
                confirm("edit artist", artist, *yes)?;
                let body = edit_body(
                    *revision,
                    [
                        ("displayName", display_name.clone()),
                        ("sortName", sort_name.clone()),
                        ("kind", kind.clone()),
                    ],
                );
                Ok(Outcome::Report(call(
                    client,
                    "PUT",
                    &format!("api/v1/admin/artists/{}", public_id(artist)?),
                    &[],
                    Some(&body),
                )?))
            }
            ArtistCommand::Delete {
                id: artist,
                delete_releases,
                yes,
            } => {
                confirm("delete Artist", artist, *yes)?;
                let mut query = Vec::new();
                if *delete_releases {
                    query.push(("deleteReleases".to_owned(), "true".to_owned()));
                }
                Ok(Outcome::Report(call(
                    client,
                    "DELETE",
                    &format!("api/v1/admin/artists/{}", public_id(artist)?),
                    &query,
                    None,
                )?))
            }
            ArtistCommand::Merges { limit, cursor } => {
                let query = page_query(*limit, cursor.as_deref())?;
                Ok(Outcome::Report(call(
                    client,
                    "GET",
                    "api/v1/admin/artist-merges",
                    &query,
                    None,
                )?))
            }
            ArtistCommand::MergeShow { id } => Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/artist-merges/{}", public_id(id)?),
                &[],
                None,
            )?)),
            ArtistCommand::MergePreview {
                id: artist,
                target_artist_id,
            } => Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/artists/{}/merge/preview", public_id(artist)?),
                &[],
                Some(&json!({"targetArtistId": public_id(target_artist_id)?})),
            )?)),
            ArtistCommand::Merge {
                id: artist,
                target_artist_id,
                reason,
                mappings_file,
                yes,
            } => {
                if !(3..=500).contains(&reason.chars().count()) {
                    return Err(CliError::input("merge reason must be 3–500 characters"));
                }
                let mappings = artist_merge_mappings(mappings_file)?;
                confirm("merge Artist", artist, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "POST",
                    &format!("api/v1/admin/artists/{}/merge", public_id(artist)?),
                    &[],
                    Some(&json!({
                        "targetArtistId": public_id(target_artist_id)?,
                        "reason": reason,
                        "mappings": mappings
                    })),
                )?))
            }
        },
        CatalogCommand::Release { command } => match command {
            ReleaseCommand::Classify {
                id: release,
                classification,
                expected_revision,
                reason,
                yes,
            } => {
                confirm("reclassify release", release, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "PUT",
                    &format!(
                        "api/v1/admin/releases/{}/classification",
                        public_id(release)?
                    ),
                    &[],
                    Some(&json!({
                        "classification": classification,
                        "expectedRevision": expected_revision,
                        "reason": reason
                    })),
                )?))
            }
            ReleaseCommand::Locks { id: release } => Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/releases/{}/locks", public_id(release)?),
                &[],
                None,
            )?)),
            ReleaseCommand::Lock {
                id: release,
                field,
                value,
                reason,
            } => Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!(
                    "api/v1/admin/releases/{}/locks/{}",
                    public_id(release)?,
                    segment(field)?
                ),
                &[],
                Some(&json!({"value": value, "reason": reason})),
            )?)),
            ReleaseCommand::Unlock { id: release, field } => {
                let value = call(
                    client,
                    "DELETE",
                    &format!(
                        "api/v1/admin/releases/{}/locks/{}",
                        public_id(release)?,
                        segment(field)?
                    ),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"unlocked": true, "field": field})
                } else {
                    value
                }))
            }
            ReleaseCommand::Update {
                id: release,
                revision,
                title,
                original_year,
                main_artist_id,
                classification,
                yes,
            } => {
                confirm("edit release", release, *yes)?;
                let mut body = json!({"revision": revision});
                if let Some(title) = title {
                    body["title"] = json!(title);
                }
                if let Some(year) = original_year {
                    body["originalYear"] = json!(year);
                }
                if let Some(artist) = main_artist_id {
                    body["mainArtistId"] = json!(public_id(artist)?);
                }
                if let Some(classification) = classification {
                    body["classification"] = json!(classification);
                }
                Ok(Outcome::Report(call(
                    client,
                    "PUT",
                    &format!("api/v1/admin/releases/{}", public_id(release)?),
                    &[],
                    Some(&body),
                )?))
            }
            ReleaseCommand::Delete {
                id: release,
                delete_tracks,
                yes,
            } => {
                confirm("delete Release", release, *yes)?;
                let mut query = Vec::new();
                if *delete_tracks {
                    query.push(("deleteTracks".to_owned(), "true".to_owned()));
                }
                Ok(Outcome::Report(call(
                    client,
                    "DELETE",
                    &format!("api/v1/admin/releases/{}", public_id(release)?),
                    &query,
                    None,
                )?))
            }
            ReleaseCommand::Merges { limit, cursor } => {
                let query = page_query(*limit, cursor.as_deref())?;
                Ok(Outcome::Report(call(
                    client,
                    "GET",
                    "api/v1/admin/release-merges",
                    &query,
                    None,
                )?))
            }
            ReleaseCommand::MergeShow { id } => Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/release-merges/{}", public_id(id)?),
                &[],
                None,
            )?)),
            ReleaseCommand::MergePreview {
                id: release,
                target_release_id,
            } => Ok(Outcome::Report(call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/releases/{}/merge/preview",
                    public_id(release)?
                ),
                &[],
                Some(&json!({"targetReleaseId": public_id(target_release_id)?})),
            )?)),
            ReleaseCommand::Merge {
                id: release,
                target_release_id,
                preview_fingerprint,
                reason,
                yes,
            } => {
                if preview_fingerprint.chars().count() != 64
                    || !preview_fingerprint.chars().all(|c| c.is_ascii_hexdigit())
                {
                    return Err(CliError::input(
                        "preview fingerprint must be 64 hexadecimal characters",
                    ));
                }
                let mut body = json!({
                    "targetReleaseId": public_id(target_release_id)?,
                    "previewFingerprint": preview_fingerprint
                });
                if let Some(reason) = reason {
                    if !(3..=500).contains(&reason.chars().count()) {
                        return Err(CliError::input("merge reason must be 3–500 characters"));
                    }
                    body["reason"] = json!(reason);
                }
                confirm("merge Release", release, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "POST",
                    &format!("api/v1/admin/releases/{}/merge", public_id(release)?),
                    &[],
                    Some(&body),
                )?))
            }
            ReleaseCommand::FeatureRepair { id: release, yes } => {
                confirm("repair featured-artist metadata for Release", release, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "POST",
                    &format!(
                        "api/v1/admin/releases/{}/feature-repair",
                        public_id(release)?
                    ),
                    &[],
                    None,
                )?))
            }
            ReleaseCommand::AliasList {
                id: release,
                limit,
                cursor,
            } => {
                let query = page_query(*limit, cursor.as_deref())?;
                Ok(Outcome::Report(call(
                    client,
                    "GET",
                    &format!("api/v1/admin/releases/{}/aliases", public_id(release)?),
                    &query,
                    None,
                )?))
            }
            ReleaseCommand::AliasAdd {
                id: release,
                name,
                scope,
                if_missing,
                yes,
            } => {
                confirm("add Release alias", release, *yes)?;
                Ok(Outcome::Report(create_alias_with_idempotency(
                    client,
                    &format!("api/v1/admin/releases/{}/aliases", public_id(release)?),
                    "release",
                    release,
                    name,
                    scope,
                    *if_missing,
                )?))
            }
            ReleaseCommand::AliasUpdate {
                id: release,
                alias,
                name,
                scope,
                yes,
            } => {
                confirm("update Release alias", alias, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "PATCH",
                    &format!(
                        "api/v1/admin/releases/{}/aliases/{}",
                        public_id(release)?,
                        public_id(alias)?
                    ),
                    &[],
                    Some(&json!({"name": name, "scope": scope})),
                )?))
            }
            ReleaseCommand::AliasDelete {
                id: release,
                alias,
                yes,
            } => {
                confirm("delete Release alias", alias, *yes)?;
                let value = call(
                    client,
                    "DELETE",
                    &format!(
                        "api/v1/admin/releases/{}/aliases/{}",
                        public_id(release)?,
                        public_id(alias)?
                    ),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"deleted": true, "alias": alias})
                } else {
                    value
                }))
            }
        },
        CatalogCommand::Track { command } => match command {
            TrackCommand::Locks { id: track } => Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/tracks/{}/locks", public_id(track)?),
                &[],
                None,
            )?)),
            TrackCommand::Lock {
                id: track,
                field,
                value,
                reason,
            } => Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!(
                    "api/v1/admin/tracks/{}/locks/{}",
                    public_id(track)?,
                    segment(field)?
                ),
                &[],
                Some(&json!({"value": value, "reason": reason})),
            )?)),
            TrackCommand::Unlock { id: track, field } => {
                let value = call(
                    client,
                    "DELETE",
                    &format!(
                        "api/v1/admin/tracks/{}/locks/{}",
                        public_id(track)?,
                        segment(field)?
                    ),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"unlocked": true, "field": field})
                } else {
                    value
                }))
            }
            TrackCommand::AssetLock { id: track, reason } => Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!("api/v1/admin/tracks/{}/asset-lock", public_id(track)?),
                &[],
                Some(&json!({"reason": reason})),
            )?)),
            TrackCommand::AssetUnlock { id: track } => {
                let value = call(
                    client,
                    "DELETE",
                    &format!("api/v1/admin/tracks/{}/asset-lock", public_id(track)?),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"unlocked": true})
                } else {
                    value
                }))
            }
            TrackCommand::Preferred {
                id: track,
                asset_id,
                yes,
            } => {
                confirm("change preferred asset", track, *yes)?;
                let value = call(
                    client,
                    "POST",
                    &format!("api/v1/admin/tracks/{}/preferred", public_id(track)?),
                    &[],
                    Some(&json!({"assetId": public_id(asset_id)?})),
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"preferred_asset_changed": true, "track_id": track})
                } else {
                    value
                }))
            }
            TrackCommand::Merge {
                id: track,
                target_track_id,
                reason,
                yes,
            } => {
                confirm("merge Track", track, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "POST",
                    &format!("api/v1/admin/tracks/{}/merge", public_id(track)?),
                    &[],
                    Some(&json!({
                        "targetTrackId": public_id(target_track_id)?,
                        "reason": reason
                    })),
                )?))
            }
            TrackCommand::Quality { id: track } => Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/tracks/{}/quality", public_id(track)?),
                &[],
                None,
            )?)),
            TrackCommand::Genres {
                id: track,
                genres,
                yes,
            } => {
                for genre in genres {
                    if genre.trim().is_empty() || genre.chars().count() > 100 {
                        return Err(CliError::input("genre names must be 1–100 characters"));
                    }
                }
                confirm("set canonical Track genres", track, *yes)?;
                let value = call(
                    client,
                    "PUT",
                    &format!("api/v1/admin/tracks/{}/genres", public_id(track)?),
                    &[],
                    Some(&json!({"genres": genres})),
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"track_id": track, "genres": genres})
                } else {
                    value
                }))
            }
            TrackCommand::Update {
                id: track,
                revision,
                title,
                sort_title,
                comment,
                bpm,
                membership_id,
                disc_number,
                position,
                display_title,
                addition,
                no_addition,
                release_id,
                release_revision,
                release_title,
                release_year,
                release_main_artist,
                yes,
            } => {
                confirm("edit Track", track, *yes)?;
                let mut body = serde_json::Map::new();
                body.insert("revision".to_owned(), json!(revision));
                if let Some(title) = title {
                    body.insert("title".to_owned(), json!(title));
                }
                if let Some(sort_title) = sort_title {
                    body.insert("sortTitle".to_owned(), json!(sort_title));
                }
                if let Some(comment) = comment {
                    body.insert("comment".to_owned(), json!(comment));
                }
                if let Some(bpm) = bpm {
                    body.insert("bpm".to_owned(), json!(bpm));
                }
                if let Some(membership_id) = membership_id {
                    let mut membership = serde_json::Map::new();
                    membership.insert("id".to_owned(), json!(membership_id));
                    if let Some(disc_number) = disc_number {
                        membership.insert("discNumber".to_owned(), json!(disc_number));
                    }
                    if let Some(position) = position {
                        membership.insert("position".to_owned(), json!(position));
                    }
                    if let Some(display_title) = display_title {
                        membership.insert("displayTitle".to_owned(), json!(display_title));
                    }
                    if *addition {
                        membership.insert("isAddition".to_owned(), json!(true));
                    } else if *no_addition {
                        membership.insert("isAddition".to_owned(), json!(false));
                    }
                    body.insert("membership".to_owned(), Value::Object(membership));
                } else if disc_number.is_some()
                    || position.is_some()
                    || display_title.is_some()
                    || *addition
                    || *no_addition
                {
                    return Err(CliError::input("membership fields require --membership-id"));
                }
                if let Some(release_revision) = release_revision {
                    let Some(release_id) = release_id else {
                        return Err(CliError::input("Release context requires --release-id"));
                    };
                    let mut release = serde_json::Map::new();
                    release.insert("id".to_owned(), json!(release_id));
                    release.insert("revision".to_owned(), json!(release_revision));
                    if let Some(release_title) = release_title {
                        release.insert("title".to_owned(), json!(release_title));
                    }
                    if let Some(release_year) = release_year {
                        release.insert("originalYear".to_owned(), json!(release_year));
                    }
                    if let Some(release_main_artist) = release_main_artist {
                        release.insert("mainArtistId".to_owned(), json!(release_main_artist));
                    }
                    body.insert("release".to_owned(), Value::Object(release));
                } else if release_id.is_some()
                    || release_title.is_some()
                    || release_year.is_some()
                    || release_main_artist.is_some()
                {
                    return Err(CliError::input(
                        "Release context fields require --release-revision",
                    ));
                }
                Ok(Outcome::Report(call(
                    client,
                    "PUT",
                    &format!("api/v1/admin/tracks/{}", public_id(track)?),
                    &[],
                    Some(&Value::Object(body)),
                )?))
            }
            TrackCommand::Tags {
                id: track,
                membership_id,
            } => {
                let query = membership_id
                    .as_ref()
                    .map(|value| format!("?membershipId={value}"))
                    .unwrap_or_default();
                Ok(Outcome::Report(call(
                    client,
                    "GET",
                    &format!("api/v1/admin/tracks/{}/tags{query}", public_id(track)?),
                    &[],
                    None,
                )?))
            }
            TrackCommand::WriteTags {
                id: track,
                revision,
                membership_id,
                yes,
            } => {
                confirm("write Track media tags", track, *yes)?;
                let body = match membership_id {
                    Some(membership_id) => {
                        json!({"revision": revision, "membershipId": membership_id})
                    }
                    None => json!({"revision": revision}),
                };
                Ok(Outcome::Report(call(
                    client,
                    "POST",
                    &format!("api/v1/admin/tracks/{}/tags/write", public_id(track)?),
                    &[],
                    Some(&body),
                )?))
            }
            TrackCommand::Credits {
                id: track,
                revision,
                credits_file,
                yes,
            } => {
                confirm("replace Track credits", track, *yes)?;
                let credits = read_json_file(credits_file, 256 * 1024)?;
                if !credits.is_array() {
                    return Err(CliError::input(
                        "credits file must contain a JSON array of credit objects",
                    ));
                }
                Ok(Outcome::Report(call(
                    client,
                    "PUT",
                    &format!("api/v1/admin/tracks/{}/credits", public_id(track)?),
                    &[],
                    Some(&json!({"revision": revision, "credits": credits})),
                )?))
            }
            TrackCommand::Delete { id: track, yes } => {
                confirm("delete Track", track, *yes)?;
                Ok(Outcome::Report(call(
                    client,
                    "DELETE",
                    &format!("api/v1/admin/tracks/{}", public_id(track)?),
                    &[],
                    None,
                )?))
            }
        },
        CatalogCommand::Reviews => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/reviews",
            &[],
            None,
        )?)),
        CatalogCommand::ReviewsDelete { ids, yes } => {
            if ids.is_empty() || ids.len() > 100 {
                return Err(CliError::input("pass between 1 and 100 review ids"));
            }
            for id in ids {
                public_id(id)?;
            }
            confirm(
                "delete review cases and linked tracks",
                &ids.join(","),
                *yes,
            )?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/reviews/bulk-delete",
                &[],
                Some(&json!({"reviewIds": ids, "deleteTracks": true})),
            )?))
        }
        CatalogCommand::ReviewShow { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/reviews/{}", public_id(id)?),
            &[],
            None,
        )?)),
        CatalogCommand::ReviewResolve {
            id: review,
            state,
            note,
            yes,
        } => {
            confirm("resolve review", review, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/reviews/{}/resolve", public_id(review)?),
                &[],
                Some(&json!({"state": state, "note": note})),
            )?))
        }
        CatalogCommand::Corrections { command } => match command {
            CorrectionsCommand::Export { out } => {
                let value = call(client, "GET", "api/v1/admin/corrections/export", &[], None)?;
                if let Some(path) = out {
                    write_value_file(path, &value, Output::Json)?;
                    Ok(Outcome::Written)
                } else {
                    Ok(Outcome::Report(value))
                }
            }
            CorrectionsCommand::Import { file, apply, yes } => {
                if *apply {
                    confirm(
                        "apply correction document",
                        &file.display().to_string(),
                        *yes,
                    )?;
                }
                let body = read_json_file(file, 64 * 1024 * 1024)?;
                let query = vec![("dryRun".to_owned(), (!*apply).to_string())];
                Ok(Outcome::Report(call(
                    client,
                    "POST",
                    "api/v1/admin/corrections/import",
                    &query,
                    Some(&body),
                )?))
            }
        },
        CatalogCommand::Legacy { command } => match command {
            LegacyCommand::TrackFields => Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/legacy/track-fields",
                &[],
                None,
            )?)),
            LegacyCommand::Preview { file } => Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/legacy/preview",
                &[],
                Some(&read_json_file(file, 64 * 1024 * 1024)?),
            )?)),
            LegacyCommand::Reconcile { file } => Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/legacy/reconcile",
                &[],
                Some(&read_json_file(file, 64 * 1024 * 1024)?),
            )?)),
        },
        CatalogCommand::Quality { command } => match command {
            QualityCommand::Calibration => Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/quality/calibration",
                &[],
                None,
            )?)),
            QualityCommand::Reassess { limit } => Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/quality/reassess",
                &[("limit".to_owned(), limit.to_string())],
                Some(&json!({})),
            )?)),
        },
        CatalogCommand::MatchDecision {
            scope_namespace,
            scope_value,
            subject_kind,
            subject_id,
            decision,
            evidence_ref,
            reason,
        } => {
            let mut body = json!({
                "scopeNamespace": scope_namespace,
                "scopeValue": scope_value,
                "subjectKind": subject_kind,
                "subjectId": public_id(subject_id)?,
                "decision": decision,
                "reason": reason
            });
            if let Some(value) = evidence_ref {
                body["evidenceRef"] = json!(value);
            }
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/match-decisions",
                &[],
                Some(&body),
            )?))
        }
        CatalogCommand::Split {
            merge_id,
            reason,
            yes,
        } => {
            confirm("split merge", merge_id, *yes)?;
            let value = call(
                client,
                "POST",
                &format!("api/v1/admin/merges/{}/split", public_id(merge_id)?),
                &[],
                Some(&json!({"reason": reason})),
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"split": true, "merge_id": merge_id})
            } else {
                value
            }))
        }
        CatalogCommand::Vocabulary => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/editing/vocabulary",
            &[],
            None,
        )?)),
        CatalogCommand::Merges { limit, cursor } => {
            let query = page_query(*limit, cursor.as_deref())?;
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/merges",
                &query,
                None,
            )?))
        }
        CatalogCommand::MergeShow { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/merges/{}", public_id(id)?),
            &[],
            None,
        )?)),
        CatalogCommand::AliasApply { file, dry_run, yes } => {
            apply_alias_plan(client, file, *dry_run, *yes)
        }
    }
}

fn curation_candidate_decision(
    client: &ApiClient,
    reference_id: &str,
    action: &str,
    release_id: Option<&str>,
    reason: Option<&str>,
    data_file: Option<&Path>,
    yes: bool,
) -> Result<Outcome> {
    let body = match (release_id, data_file) {
        (Some(release), None) => {
            let mut payload = json!({ "candidateId": public_id(release)? });
            if let Some(reason_text) = reason {
                payload["reason"] = json!(reason_text);
            }
            payload
        }
        (None, Some(path)) => {
            if reason.is_some() {
                return Err(CliError::usage(
                    "--reason cannot be combined with --data-file; put reason inside the JSON file",
                ));
            }
            read_json_file(path, 1024 * 1024)?
        }
        _ => {
            return Err(CliError::usage(
                "provide exactly one of --release-id <RELEASE_ID> or --data-file <FILE>",
            ));
        }
    };
    confirm(&format!("curation {action}"), public_id(reference_id)?, yes)?;
    Ok(Outcome::Report(call(
        client,
        "POST",
        &format!(
            "api/v1/admin/curation-references/{}/{}",
            public_id(reference_id)?,
            action
        ),
        &[],
        Some(&body),
    )?))
}

fn create_alias_with_idempotency(
    client: &ApiClient,
    path: &str,
    target_kind: &str,
    target_id: &str,
    name: &str,
    scope: &str,
    if_missing: bool,
) -> Result<Value> {
    let body = json!({ "name": name, "scope": scope });
    match call(client, "POST", path, &[], Some(&body)) {
        Ok(value) => Ok(value),
        Err(err) if if_missing && err.http_status == Some(409) => Ok(json!({
            "status": "already_exists",
            "targetKind": target_kind,
            "targetId": target_id,
            "name": name,
            "scope": scope,
        })),
        Err(err) => Err(err),
    }
}

fn resolve_artist_id(client: &ApiClient, artist_arg: &str) -> Result<String> {
    let trimmed = artist_arg.trim();
    if trimmed.is_empty() {
        return Err(CliError::usage(
            "artist identifier or name must not be empty",
        ));
    }
    if client::validate_id(trimmed).is_ok() {
        return Ok(trimmed.to_owned());
    }
    let results = client.search(trimmed, Some("artists"), None, Some(10), 250)?;
    let exact: Vec<&client::Artist> = results
        .artists
        .iter()
        .filter(|artist| artist.name.eq_ignore_ascii_case(trimmed))
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0].id.clone());
    }
    if results.artists.len() == 1 {
        return Ok(results.artists[0].id.clone());
    }
    if results.artists.is_empty() {
        return Err(CliError::new(
            "NOT_FOUND",
            6,
            format!("no artist matched {trimmed:?}"),
        ));
    }
    let matches: Vec<String> = results
        .artists
        .iter()
        .map(|artist| format!("{} ({})", output::safe_text(&artist.name), artist.id))
        .collect();
    Err(CliError::input(format!(
        "ambiguous artist name {trimmed:?}; pass a UUID instead. Matches: {}",
        matches.join(", ")
    )))
}

fn fetch_all_release_aliases(client: &ApiClient, release_id: &str) -> Result<Vec<Value>> {
    let mut aliases = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..20 {
        let query = page_query(Some(100), cursor.as_deref())?;
        let page = call(
            client,
            "GET",
            &format!("api/v1/admin/releases/{}/aliases", public_id(release_id)?),
            &query,
            None,
        )?;
        if let Some(items) = page.get("items").and_then(Value::as_array) {
            aliases.extend(items.iter().cloned());
        }
        cursor = page
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|next| !next.is_empty())
            .map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    Ok(aliases)
}

fn inspect_artist(
    client: &ApiClient,
    artist_arg: &str,
    include_curation_cards: bool,
    max_releases: usize,
) -> Result<Value> {
    if !(1..=1000).contains(&max_releases) {
        return Err(CliError::usage("--max-releases must be between 1 and 1000"));
    }
    let artist_id = resolve_artist_id(client, artist_arg)?;
    let mut cursor: Option<String> = None;
    let mut artist_summary: Option<Value> = None;
    let mut artist_aliases = Vec::new();
    let mut releases_out = Vec::new();
    let mut truncated = false;
    let mut reported_release_count = 0_u64;

    loop {
        let page_limit = u32::try_from((max_releases - releases_out.len()).min(100))
            .unwrap_or(100)
            .max(1);
        let detail = client.artist_detail(&artist_id, Some(page_limit), cursor.as_deref(), 250)?;
        if artist_summary.is_none() {
            reported_release_count = detail
                .get("releaseCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            artist_aliases = detail
                .get("aliases")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            artist_summary = Some(json!({
                "id": detail.get("id").cloned().unwrap_or(Value::Null),
                "name": detail.get("name").cloned().unwrap_or(Value::Null),
                "kind": detail.get("kind").cloned().unwrap_or(Value::Null),
                "sortName": detail.get("sortName").cloned().unwrap_or(Value::Null),
                "revision": detail.get("revision").cloned().unwrap_or(Value::Null),
                "trackCreditCount": detail.get("trackCreditCount").cloned().unwrap_or(Value::Null),
                "musicbrainzId": detail.get("musicbrainzId").cloned().unwrap_or(Value::Null),
                "wikidataId": detail.get("wikidataId").cloned().unwrap_or(Value::Null),
            }));
        }

        let releases_page = detail.get("releases");
        let items = releases_page
            .and_then(|page| page.get("items"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let next_cursor = releases_page
            .and_then(|page| page.get("nextCursor"))
            .and_then(Value::as_str)
            .filter(|next| !next.is_empty())
            .map(str::to_owned);

        for mut release in items {
            if releases_out.len() >= max_releases {
                truncated = true;
                break;
            }
            if let Some(release_id) = release.get("id").and_then(Value::as_str).map(str::to_owned) {
                let release_aliases = fetch_all_release_aliases(client, &release_id)?;
                if let Some(obj) = release.as_object_mut() {
                    obj.insert("aliases".to_owned(), Value::Array(release_aliases));
                }
            }
            releases_out.push(release);
        }

        if truncated {
            break;
        }
        if let Some(next) = next_cursor {
            if releases_out.len() >= max_releases {
                truncated = true;
                break;
            }
            cursor = Some(next);
        } else {
            break;
        }
    }

    let mut report = json!({
        "artist": artist_summary.unwrap_or(Value::Null),
        "aliases": artist_aliases,
        "releaseCount": reported_release_count,
        "returnedReleases": releases_out.len(),
        "truncated": truncated,
        "releases": releases_out,
    });
    if include_curation_cards {
        let cards = call(
            client,
            "GET",
            &format!("api/v1/admin/artists/{}/curations", public_id(&artist_id)?),
            &[("limit".to_owned(), "100".to_owned())],
            None,
        )?;
        if let Some(obj) = report.as_object_mut() {
            obj.insert("curationCards".to_owned(), cards);
        }
    }
    Ok(report)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AliasPlanDocument {
    #[serde(default)]
    artist_aliases: Vec<ArtistAliasPlanItem>,
    #[serde(default)]
    release_aliases: Vec<ReleaseAliasPlanItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArtistAliasPlanItem {
    artist_id: String,
    name: String,
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseAliasPlanItem {
    release_id: String,
    name: String,
    scope: Option<String>,
}

#[derive(Debug, Clone)]
struct PlannedAlias {
    target_kind: &'static str,
    target_id: String,
    name: String,
    scope: String,
    exists: bool,
    canonical_match: bool,
}

fn normalize_alias_key(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn read_alias_plan_value(path: &Path) -> Result<Value> {
    const MAX_PLAN_BYTES: u64 = 4 * 1024 * 1024;
    if path.as_os_str() == "-" {
        let bytes = crate::io::read_limit(io::stdin().lock(), MAX_PLAN_BYTES)?;
        serde_json::from_slice(&bytes).map_err(|_| CliError::input("alias plan JSON is malformed"))
    } else {
        read_json_file(path, MAX_PLAN_BYTES)
    }
}

fn parse_alias_plan(value: Value) -> Result<AliasPlanDocument> {
    let plan: AliasPlanDocument =
        serde_json::from_value(value).map_err(|_| CliError::input("alias plan JSON is invalid"))?;
    if plan.artist_aliases.is_empty() && plan.release_aliases.is_empty() {
        return Err(CliError::input(
            "alias plan must include at least one artistAliases or releaseAliases entry",
        ));
    }
    for item in &plan.artist_aliases {
        public_id(item.artist_id.trim())?;
        if item.name.trim().is_empty() {
            return Err(CliError::input("artist alias name must not be empty"));
        }
    }
    for item in &plan.release_aliases {
        public_id(item.release_id.trim())?;
        if item.name.trim().is_empty() {
            return Err(CliError::input("release alias name must not be empty"));
        }
    }
    Ok(plan)
}

fn classify_alias_entry(
    target_kind: &'static str,
    target_id: &str,
    name: &str,
    scope: &str,
    canonical_name: Option<&str>,
    existing_keys: &std::collections::HashSet<String>,
) -> PlannedAlias {
    let key = normalize_alias_key(name);
    let canonical_match = canonical_name.is_some_and(|canon| normalize_alias_key(canon) == key);
    let exists = existing_keys.contains(&key);
    PlannedAlias {
        target_kind,
        target_id: target_id.to_owned(),
        name: name.trim().to_owned(),
        scope: scope.to_owned(),
        exists,
        canonical_match,
    }
}

fn resolve_planned_aliases(
    client: &ApiClient,
    plan: &AliasPlanDocument,
) -> Result<Vec<PlannedAlias>> {
    use std::collections::{HashMap, HashSet};

    let mut artist_cache: HashMap<String, (Option<String>, HashSet<String>)> = HashMap::new();
    let mut release_cache: HashMap<String, (Option<String>, HashSet<String>)> = HashMap::new();
    let mut planned = Vec::with_capacity(plan.artist_aliases.len() + plan.release_aliases.len());

    for item in &plan.artist_aliases {
        let artist_id = item.artist_id.trim();
        let entry = match artist_cache.get(artist_id) {
            Some(cached) => cached,
            None => {
                let detail = client.artist_detail(artist_id, Some(1), None, 250)?;
                let canon = detail
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let mut keys = HashSet::new();
                if let Some(aliases) = detail.get("aliases").and_then(Value::as_array) {
                    for alias in aliases {
                        if let Some(n) = alias.get("name").and_then(Value::as_str) {
                            keys.insert(normalize_alias_key(n));
                        }
                    }
                }
                artist_cache.insert(artist_id.to_owned(), (canon, keys));
                artist_cache
                    .get(artist_id)
                    .expect("artist cache entry inserted")
            }
        };
        let scope = item.scope.as_deref().unwrap_or("curation").trim();
        planned.push(classify_alias_entry(
            "artist",
            artist_id,
            &item.name,
            if scope.is_empty() { "curation" } else { scope },
            entry.0.as_deref(),
            &entry.1,
        ));
    }

    for item in &plan.release_aliases {
        let release_id = item.release_id.trim();
        let entry = match release_cache.get(release_id) {
            Some(cached) => cached,
            None => {
                let release_detail = client.release(release_id)?;
                let canon = Some(release_detail.release.title);
                let aliases = fetch_all_release_aliases(client, release_id)?;
                let mut keys = HashSet::new();
                for alias in aliases {
                    if let Some(n) = alias.get("name").and_then(Value::as_str) {
                        keys.insert(normalize_alias_key(n));
                    }
                }
                release_cache.insert(release_id.to_owned(), (canon, keys));
                release_cache
                    .get(release_id)
                    .expect("release cache entry inserted")
            }
        };
        let scope = item.scope.as_deref().unwrap_or("curation").trim();
        planned.push(classify_alias_entry(
            "release",
            release_id,
            &item.name,
            if scope.is_empty() { "curation" } else { scope },
            entry.0.as_deref(),
            &entry.1,
        ));
    }

    Ok(planned)
}

fn execute_planned_alias(client: &ApiClient, item: &PlannedAlias) -> (&'static str, Value) {
    let endpoint = if item.target_kind == "artist" {
        format!("api/v1/admin/artists/{}/aliases", item.target_id)
    } else {
        format!("api/v1/admin/releases/{}/aliases", item.target_id)
    };
    match create_alias_with_idempotency(
        client,
        &endpoint,
        item.target_kind,
        &item.target_id,
        &item.name,
        &item.scope,
        true,
    ) {
        Ok(resp) if resp.get("status").and_then(Value::as_str) == Some("already_exists") => (
            "already_exists",
            json!({
                "targetKind": item.target_kind,
                "targetId": item.target_id,
                "name": item.name,
                "scope": item.scope,
                "action": "already_exists",
            }),
        ),
        Ok(_) => (
            "created",
            json!({
                "targetKind": item.target_kind,
                "targetId": item.target_id,
                "name": item.name,
                "scope": item.scope,
                "action": "created",
            }),
        ),
        Err(err) => (
            "error",
            json!({
                "targetKind": item.target_kind,
                "targetId": item.target_id,
                "name": item.name,
                "scope": item.scope,
                "action": "error",
                "error": err.message,
            }),
        ),
    }
}

fn apply_alias_plan(client: &ApiClient, file: &Path, dry_run: bool, yes: bool) -> Result<Outcome> {
    use std::collections::HashSet;

    let plan = parse_alias_plan(read_alias_plan_value(file)?)?;
    if !dry_run {
        confirm("apply alias plan", &file.display().to_string(), yes)?;
    }

    let planned = resolve_planned_aliases(client, &plan)?;
    let mut seen_batch = HashSet::new();
    let mut results = Vec::with_capacity(planned.len());
    let mut to_create = 0_usize;
    let mut to_skip = 0_usize;
    let mut created = 0_usize;
    let mut already_exists = 0_usize;
    let mut failed = 0_usize;

    for item in &planned {
        let batch_key = format!(
            "{}:{}:{}",
            item.target_kind,
            item.target_id,
            normalize_alias_key(&item.name)
        );
        let dup_in_batch = !seen_batch.insert(batch_key);
        let skip_reason = if item.canonical_match {
            Some("matches_canonical_name")
        } else if item.exists {
            Some("already_exists")
        } else if dup_in_batch {
            Some("duplicate_in_plan")
        } else {
            None
        };

        if let Some(reason) = skip_reason {
            to_skip += 1;
            results.push(json!({
                "targetKind": item.target_kind,
                "targetId": item.target_id,
                "name": item.name,
                "scope": item.scope,
                "action": "skip",
                "reason": reason,
            }));
            continue;
        }

        to_create += 1;
        if dry_run {
            results.push(json!({
                "targetKind": item.target_kind,
                "targetId": item.target_id,
                "name": item.name,
                "scope": item.scope,
                "action": "create",
            }));
            continue;
        }

        let (outcome, entry_json) = execute_planned_alias(client, item);
        match outcome {
            "already_exists" => already_exists += 1,
            "created" => created += 1,
            _ => failed += 1,
        }
        results.push(entry_json);
    }

    if dry_run {
        Ok(Outcome::Report(json!({
            "dryRun": true,
            "summary": {
                "total": planned.len(),
                "toCreate": to_create,
                "toSkip": to_skip,
            },
            "items": results,
        })))
    } else {
        Ok(Outcome::Report(json!({
            "dryRun": false,
            "summary": {
                "total": planned.len(),
                "created": created,
                "alreadyExists": already_exists,
                "skipped": to_skip,
                "failed": failed,
            },
            "items": results,
        })))
    }
}

fn run_ingest(command: &IngestCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        IngestCommand::SidecarInspector => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/ingest/sidecar-inspector",
            &[],
            None,
        )?)),
        IngestCommand::SidecarInspect { file } => inspect_sidecar(client, file),
    }
}

fn inspect_sidecar(client: &ApiClient, file: &Path) -> Result<Outcome> {
    let manifest = call(
        client,
        "GET",
        "api/v1/admin/ingest/sidecar-inspector",
        &[],
        None,
    )?;
    let max_bytes = manifest
        .get("maxBytes")
        .and_then(Value::as_u64)
        .ok_or_else(|| CliError::contract("sidecar manifest does not declare maxBytes"))?;
    let metadata = fs::metadata(file).map_err(|_| CliError::io("cannot read sidecar file"))?;
    if !metadata.is_file() {
        return Err(CliError::input("sidecar path must be a regular file"));
    }
    if metadata.len() == 0 || metadata.len() > max_bytes {
        return Err(CliError::input(format!(
            "sidecar must be between 1 byte and {max_bytes} bytes"
        )));
    }
    let filename = file
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| CliError::input("sidecar filename must be valid UTF-8"))?;
    if filename.is_empty()
        || filename.len() > 255
        || filename
            .chars()
            .any(|character| character.is_control() || matches!(character, '"' | '/' | '\\'))
    {
        return Err(CliError::input(
            "sidecar filename contains unsupported characters",
        ));
    }
    let bytes = fs::read(file).map_err(|_| CliError::io("cannot read sidecar file"))?;
    if bytes.len() as u64 > max_bytes {
        return Err(CliError::input("sidecar exceeds the server bound"));
    }
    let value = client
        .admin_upload_multipart(
            "api/v1/admin/ingest/sidecar-inspector/parse",
            "file",
            filename,
            bytes,
        )
        .map_err(forbidden_context)?;
    Ok(Outcome::Report(value))
}

fn read_upload_image(file: &Path, what: &str, max_bytes: Option<u64>) -> Result<Vec<u8>> {
    let metadata =
        fs::metadata(file).map_err(|_| CliError::io(format!("cannot read {what} file")))?;
    if !metadata.is_file() {
        return Err(CliError::io(format!("cannot read {what} file")));
    }
    if metadata.len() == 0 {
        return Err(CliError::input(format!("{what} must not be empty")));
    }
    if let Some(max_bytes) = max_bytes
        && metadata.len() > max_bytes
    {
        return Err(CliError::input(format!(
            "{what} must be between 1 byte and {max_bytes} bytes"
        )));
    }
    let bytes = fs::read(file).map_err(|_| CliError::io(format!("cannot read {what} file")))?;
    if bytes.is_empty() {
        return Err(CliError::input(format!("{what} must not be empty")));
    }
    if let Some(max_bytes) = max_bytes
        && u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max_bytes
    {
        return Err(CliError::input(format!(
            "{what} must be between 1 byte and {max_bytes} bytes"
        )));
    }
    Ok(bytes)
}

pub(crate) fn prepare_cover_upload(
    client: &ApiClient,
    file: &Path,
    content_type: Option<&str>,
) -> Result<(String, Vec<u8>)> {
    let content_type = content_type.map(str::to_owned).unwrap_or_else(|| {
        match file
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            _ => "image/jpeg",
        }
        .to_owned()
    });
    if content_type != "image/jpeg" && content_type != "image/png" && content_type != "image/webp" {
        return Err(CliError::input(
            "artwork content type must be image/jpeg, image/png or image/webp",
        ));
    }
    let max_artwork_bytes = client.capabilities()?.max_artwork_bytes;
    let bytes = read_upload_image(file, "artwork", max_artwork_bytes)?;
    Ok((content_type, bytes))
}

fn upload_prepared_artwork(
    client: &ApiClient,
    owner_kind: &str,
    owner_id: &str,
    content_type: &str,
    bytes: Vec<u8>,
) -> Result<Value> {
    client
        .admin_upload(
            &format!(
                "api/v1/admin/artworks/{}/{}",
                segment(owner_kind)?,
                public_id(owner_id)?
            ),
            content_type,
            bytes,
        )
        .map_err(forbidden_context)
}

fn fetch_owner_artwork(
    client: &ApiClient,
    owner_kind: &str,
    owner_id: &str,
    url: &str,
) -> Result<Value> {
    call(
        client,
        "POST",
        &format!(
            "api/v1/admin/artworks/{}/{}/fetch",
            segment(owner_kind)?,
            public_id(owner_id)?
        ),
        &[],
        Some(&json!({"url": url})),
    )
}

fn run_artwork(command: &ArtworkCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        ArtworkCommand::Upload {
            owner_kind,
            owner_id,
            file,
            content_type,
            yes,
        } => {
            confirm("upload artwork", &format!("{owner_kind} {owner_id}"), *yes)?;
            let (content_type, bytes) =
                prepare_cover_upload(client, file, content_type.as_deref())?;
            let value =
                upload_prepared_artwork(client, owner_kind, owner_id, &content_type, bytes)?;
            Ok(Outcome::Report(value))
        }
        ArtworkCommand::Fetch {
            owner_kind,
            owner_id,
            url,
            yes,
        } => {
            confirm(
                "fetch provider artwork",
                &format!("{owner_kind} {owner_id}"),
                *yes,
            )?;
            Ok(Outcome::Report(fetch_owner_artwork(
                client, owner_kind, owner_id, url,
            )?))
        }
        ArtworkCommand::Prune {
            keep_revisions,
            yes,
        } => {
            confirm("prune artwork revisions", "all owners", *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/artworks/prune",
                &[],
                Some(&json!({"keepRevisions": keep_revisions})),
            )?))
        }
        ArtworkCommand::PruneCache { max_bytes, yes } => {
            confirm("prune artwork cache", "all owners", *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/artworks/prune-cache",
                &[],
                Some(&json!({"maxBytes": max_bytes})),
            )?))
        }
        ArtworkCommand::Owners {
            owner_kind,
            owner_id,
            limit,
            cursor,
        } => {
            let mut query = page_query(*limit, cursor.as_deref())?;
            if let Some(kind) = owner_kind {
                query.push(("ownerKind".to_owned(), kind.clone()));
            }
            if let Some(id) = owner_id {
                query.push(("ownerId".to_owned(), public_id(id)?.to_owned()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/artworks",
                &query,
                None,
            )?))
        }
        ArtworkCommand::OwnerShow { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/artworks/{}", public_id(id)?),
            &[],
            None,
        )?)),
        ArtworkCommand::Alternatives {
            owner_kind,
            owner_id,
            purpose,
            yes,
        } => {
            confirm(
                "search review-only alternatives",
                &format!("{owner_kind} {owner_id} {purpose}"),
                *yes,
            )?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/artwork-alternatives",
                &[],
                Some(&json!({
                    "ownerKind": owner_kind,
                    "ownerId": public_id(owner_id)?,
                    "purpose": purpose,
                })),
            )?))
        }
        ArtworkCommand::AlternativeStatus { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/artwork-alternatives/{}", public_id(id)?),
            &[],
            None,
        )?)),
        ArtworkCommand::AlternativePreview { id, out } => {
            let bytes = client.admin_binary(
                &format!(
                    "api/v1/admin/artwork-alternatives/{}/preview",
                    public_id(id)?
                ),
                "image/jpeg",
            )?;
            fs::write(out, &bytes).map_err(|_| CliError::io("cannot write preview file"))?;
            Ok(Outcome::Done)
        }
        ArtworkCommand::AlternativeSelect {
            id,
            intent,
            expected_artwork_id,
            expected_revision,
            expected_additional_artwork_id,
            expected_additional_revision,
            reason,
            yes,
        } => {
            confirm("publish reviewed artwork alternative", id, *yes)?;
            let mut body = json!({"intent": intent});
            if let Some(value) = expected_artwork_id.as_deref() {
                body["expectedArtworkId"] = json!(public_id(value)?);
            }
            if let Some(value) = expected_revision {
                body["expectedRevision"] = json!(value);
            }
            if let Some(value) = expected_additional_artwork_id.as_deref() {
                body["expectedAdditionalArtworkId"] = json!(public_id(value)?);
            }
            if let Some(value) = expected_additional_revision {
                body["expectedAdditionalRevision"] = json!(value);
            }
            if let Some(value) = reason.as_deref() {
                body["reason"] = json!(value);
            }
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/artwork-alternatives/{}/select",
                    public_id(id)?
                ),
                &[],
                Some(&body),
            )?))
        }
        ArtworkCommand::Searches => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/artwork-searches",
            &[],
            None,
        )?)),
        ArtworkCommand::SearchShow { id, limit, cursor } => {
            let query = page_query(limit.map(|value| value.min(100)), cursor.as_deref())?;
            Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/artwork-searches/{}", public_id(id)?),
                &query,
                None,
            )?))
        }
        ArtworkCommand::SearchCancel { id, yes } => {
            confirm("cancel artwork search", id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!("api/v1/admin/artwork-searches/{}/cancel", public_id(id)?),
                &[],
                Some(&json!({})),
            )?))
        }
        ArtworkCommand::Find {
            request,
            idempotency_key,
            yes,
        } => {
            confirm("submit artwork search", &request.purpose, *yes)?;
            let body = artwork_search_body(request)?;
            let response = match idempotency_key.as_deref() {
                Some(key) if !key.is_empty() => client
                    .admin_request_headers(
                        "POST",
                        "api/v1/admin/artwork-searches",
                        &[],
                        Some(&body),
                        &[("Idempotency-Key", key)],
                    )
                    .map_err(forbidden_context)?,
                _ => call(
                    client,
                    "POST",
                    "api/v1/admin/artwork-searches",
                    &[],
                    Some(&body),
                )?,
            };
            Ok(Outcome::Report(response))
        }
        ArtworkCommand::Preview { request } => {
            let body = artwork_search_body(request)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/artwork-searches/preview",
                &[],
                Some(&body),
            )?))
        }
        ArtworkCommand::ArtistSummary { artist_id, purpose } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!(
                "api/v1/admin/artists/{}/artwork-summary",
                public_id(artist_id)?
            ),
            &[("purpose".to_owned(), purpose.clone())],
            None,
        )?)),
        ArtworkCommand::Providers => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/artwork-providers",
            &[],
            None,
        )?)),
        ArtworkCommand::Lock {
            owner_kind,
            owner_id,
            purpose,
            reason,
            yes,
        } => {
            confirm(
                "lock artwork purpose",
                &format!("{owner_kind} {owner_id} {purpose}"),
                *yes,
            )?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/artworks/{}/{}/lock",
                    segment(owner_kind)?,
                    public_id(owner_id)?
                ),
                &[],
                Some(&json!({"purpose": purpose, "reason": reason})),
            )?))
        }
        ArtworkCommand::Unlock {
            owner_kind,
            owner_id,
            purpose,
            yes,
        } => {
            confirm(
                "unlock artwork purpose",
                &format!("{owner_kind} {owner_id} {purpose}"),
                *yes,
            )?;
            Ok(Outcome::Report(call(
                client,
                "DELETE",
                &format!(
                    "api/v1/admin/artworks/{}/{}/lock",
                    segment(owner_kind)?,
                    public_id(owner_id)?
                ),
                &[("purpose".to_owned(), purpose.clone())],
                None,
            )?))
        }
        ArtworkCommand::Restore {
            owner_kind,
            owner_id,
            artwork_id,
            expected_artwork_id,
            expected_revision,
            yes,
        } => {
            confirm(
                "restore artwork revision",
                &format!("{owner_kind} {owner_id}"),
                *yes,
            )?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                &format!(
                    "api/v1/admin/artworks/{}/{}/restore",
                    segment(owner_kind)?,
                    public_id(owner_id)?
                ),
                &[],
                Some(&json!({
                    "artworkId": public_id(artwork_id)?,
                    "expectedArtworkId": public_id(expected_artwork_id)?,
                    "expectedRevision": expected_revision,
                })),
            )?))
        }
        ArtworkCommand::Identity {
            owner_kind,
            owner_id,
        } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!(
                "api/v1/admin/artworks/{}/{}/identity",
                segment(owner_kind)?,
                public_id(owner_id)?
            ),
            &[],
            None,
        )?)),
        ArtworkCommand::Exclusions {
            owner_kind,
            owner_id,
        } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!(
                "api/v1/admin/artworks/{}/{}/exclusions",
                segment(owner_kind)?,
                public_id(owner_id)?
            ),
            &[],
            None,
        )?)),
        ArtworkCommand::RevokeExclusion {
            owner_kind,
            owner_id,
            exclusion_id,
            yes,
        } => {
            confirm(
                "revoke artwork exclusion",
                &format!("{owner_kind} {owner_id} {exclusion_id}"),
                *yes,
            )?;
            Ok(Outcome::Report(call(
                client,
                "DELETE",
                &format!(
                    "api/v1/admin/artworks/{}/{}/exclusions/{}",
                    segment(owner_kind)?,
                    public_id(owner_id)?,
                    public_id(exclusion_id)?
                ),
                &[],
                None,
            )?))
        }
        ArtworkCommand::NightlyPreview => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/artwork-searches/nightly-preview",
            &[],
            None,
        )?)),
        ArtworkCommand::NightlyRun { yes } => {
            confirm("run missing-artwork sweep", "bounded manual sweep", *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/artwork-searches/nightly-run",
                &[],
                Some(&json!({})),
            )?))
        }
    }
}

fn run_providers(command: &ProvidersCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        ProvidersCommand::Circuits => Ok(Outcome::Report(call(
            client,
            "GET",
            "api/v1/admin/providers/circuits",
            &[],
            None,
        )?)),
        ProvidersCommand::Reset { host, yes } => {
            confirm("reset provider circuit", host, *yes)?;
            let value = call(
                client,
                "DELETE",
                &format!("api/v1/admin/providers/circuits/{}", segment(host)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"reset": true, "host": host})
            } else {
                value
            }))
        }
    }
}

fn run_accounts(command: &AccountsCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        AccountsCommand::List { q, limit, cursor } => {
            let mut query = Vec::new();
            if let Some(q) = q {
                query.push(("q".to_owned(), q.clone()));
            }
            if let Some(limit) = limit {
                if !(1..=100).contains(limit) {
                    return Err(CliError::input("limit must be between 1 and 100"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(cursor) = cursor {
                query.push(("cursor".to_owned(), cursor.clone()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/accounts",
                &query,
                None,
            )?))
        }
        AccountsCommand::Show { id } => Ok(Outcome::Report(call(
            client,
            "GET",
            &format!("api/v1/admin/accounts/{}", public_id(id)?),
            &[],
            None,
        )?)),
        AccountsCommand::Profile { id, timezone } => {
            let mut query = Vec::new();
            if let Some(timezone) = timezone {
                query.push(("timezone".to_owned(), timezone.clone()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                &format!("api/v1/admin/accounts/{}/profile", public_id(id)?),
                &query,
                None,
            )?))
        }
        AccountsCommand::Status { id, status, yes } => {
            confirm("change account status", id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!("api/v1/admin/accounts/{}/status", public_id(id)?),
                &[],
                Some(&json!({"status": status})),
            )?))
        }
        AccountsCommand::Grant {
            id,
            capability,
            yes,
        } => {
            confirm("grant account capability", id, *yes)?;
            let value = call(
                client,
                "PUT",
                &format!(
                    "api/v1/admin/accounts/{}/capabilities/{}",
                    public_id(id)?,
                    segment(capability)?
                ),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"granted": true, "account_id": id, "capability": capability})
            } else {
                value
            }))
        }
        AccountsCommand::Revoke {
            id,
            capability,
            yes,
        } => {
            confirm("revoke account capability", id, *yes)?;
            let value = call(
                client,
                "DELETE",
                &format!(
                    "api/v1/admin/accounts/{}/capabilities/{}",
                    public_id(id)?,
                    segment(capability)?
                ),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true, "account_id": id, "capability": capability})
            } else {
                value
            }))
        }
        AccountsCommand::RevokeSessions { id, yes } => {
            confirm("revoke account sessions", id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "DELETE",
                &format!("api/v1/admin/accounts/{}/sessions", public_id(id)?),
                &[],
                None,
            )?))
        }
        AccountsCommand::Update {
            id,
            display_name,
            yes,
        } => {
            confirm("edit account display name", id, *yes)?;
            Ok(Outcome::Report(call(
                client,
                "PUT",
                &format!("api/v1/admin/accounts/{}", public_id(id)?),
                &[],
                Some(&json!({"displayName": display_name})),
            )?))
        }
        AccountsCommand::AvatarUpload {
            id,
            file,
            content_type,
            yes,
        } => {
            confirm("upload account avatar", id, *yes)?;
            let content_type = content_type.clone().unwrap_or_else(|| {
                match file
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or("")
                {
                    "png" => "image/png",
                    "webp" => "image/webp",
                    _ => "image/jpeg",
                }
                .to_owned()
            });
            if !matches!(
                content_type.as_str(),
                "image/jpeg" | "image/png" | "image/webp"
            ) {
                return Err(CliError::input(
                    "avatar content type must be image/jpeg, image/png or image/webp",
                ));
            }
            let max_artwork_bytes = client.capabilities()?.max_artwork_bytes;
            let bytes = read_upload_image(file, "avatar", max_artwork_bytes)?;
            let value = client
                .admin_upload(
                    &format!("api/v1/admin/accounts/{}/avatar", public_id(id)?),
                    &content_type,
                    bytes,
                )
                .map_err(forbidden_context)?;
            Ok(Outcome::Report(value))
        }
        AccountsCommand::AvatarShow { id, out } => {
            let response = client
                .admin_stream(
                    &format!("api/v1/admin/accounts/{}/avatar", public_id(id)?),
                    &[],
                    "image/jpeg, image/png, image/webp",
                )
                .map_err(forbidden_context)?;
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default();
            if !content_type.starts_with("image/") {
                return Err(CliError::contract("avatar response is not an image"));
            }
            write_stream(response, Some(out))?;
            Ok(Outcome::Written)
        }
        AccountsCommand::AvatarDelete { id, yes } => {
            confirm("delete account avatar", id, *yes)?;
            let value = call(
                client,
                "DELETE",
                &format!("api/v1/admin/accounts/{}/avatar", public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"deleted": true, "account_id": id})
            } else {
                value
            }))
        }
        AccountsCommand::Invitations { limit, cursor } => {
            let query = page_query(*limit, cursor.as_deref())?;
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/accounts/invitations",
                &query,
                None,
            )?))
        }
        AccountsCommand::Invite {
            display_name,
            capabilities,
            expires_in_hours,
            out,
            yes,
        } => {
            if display_name.trim().is_empty() || display_name.chars().count() > 200 {
                return Err(CliError::input(
                    "invitation display name must be 1-200 characters",
                ));
            }
            for capability in capabilities {
                if !CAPABILITIES.contains(&capability.as_str()) {
                    return Err(CliError::input(format!(
                        "unsupported capability {capability:?}; allowed: {}",
                        CAPABILITIES.join(", ")
                    )));
                }
            }
            if let Some(hours) = expires_in_hours
                && !(1..=720).contains(hours)
            {
                return Err(CliError::input(
                    "invitation expiry must be between 1 and 720 hours",
                ));
            }
            confirm("create account invitation", display_name, *yes)?;
            let mut body = json!({"displayName": display_name});
            if !capabilities.is_empty() {
                body["capabilities"] = json!(capabilities);
            }
            if let Some(hours) = expires_in_hours {
                body["expiresInHours"] = json!(hours);
            }
            let mut value = call(
                client,
                "POST",
                "api/v1/admin/accounts/invitations",
                &[],
                Some(&body),
            )?;
            // The enrollment token is a one-time credential: it goes to a
            // private file, never to stdout or an argument.
            write_value_file(out, &value, Output::Json)?;
            if let Some(object) = value.as_object_mut() {
                object.remove("enrollmentToken");
                object.remove("enrollmentPath");
                object.insert(
                    "enrollment_token_file".to_owned(),
                    json!(out.display().to_string()),
                );
            }
            Ok(Outcome::Report(value))
        }
        AccountsCommand::CancelInvitation { id, yes } => {
            confirm("cancel account invitation", id, *yes)?;
            let value = call(
                client,
                "DELETE",
                &format!("api/v1/admin/accounts/invitations/{}", public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"cancelled": true, "invitation_id": id})
            } else {
                value
            }))
        }
        AccountsCommand::Reinvite {
            id,
            expires_in_hours,
            out,
            yes,
        } => {
            if let Some(hours) = expires_in_hours
                && !(1..=720).contains(hours)
            {
                return Err(CliError::input(
                    "invitation expiry must be between 1 and 720 hours",
                ));
            }
            confirm("re-issue account invitation", id, *yes)?;
            let mut body = serde_json::Map::new();
            if let Some(hours) = expires_in_hours {
                body.insert("expiresInHours".to_owned(), json!(hours));
            }
            let mut value = call(
                client,
                "POST",
                &format!("api/v1/admin/accounts/{}/invitations", public_id(id)?),
                &[],
                Some(&Value::Object(body)),
            )?;
            // The replacement token is a one-time credential: it goes to a
            // private file, never to stdout or an argument.
            write_value_file(out, &value, Output::Json)?;
            if let Some(object) = value.as_object_mut() {
                object.remove("enrollmentToken");
                object.remove("enrollmentPath");
                object.insert(
                    "enrollment_token_file".to_owned(),
                    json!(out.display().to_string()),
                );
            }
            Ok(Outcome::Report(value))
        }
    }
}

/// Trigger and report the ADR-0067 inbound drop janitor.
///
/// The command is API-only. It queues the existing internal `drop_janitor` job
/// through the published job-schedule surface as a transient one-off schedule,
/// waits for the bounded run, prints the bounded dry-run report the janitor
/// persisted as an existing report snapshot, and retires the schedule. It never
/// enables enforce mode; an `--enforce` request only narrows the server policy
/// and still requires the owner-controlled server switch.
fn run_drop_janitor(
    client: &ApiClient,
    volume: Option<&str>,
    drop_directory: Option<&str>,
    enforce: bool,
    yes: bool,
    latest: bool,
    timeout_seconds: u64,
) -> Result<Outcome> {
    let (volume_id, volume_name) = resolve_janitor_volume(client, volume)?;
    if latest {
        return latest_drop_janitor_report(client, &volume_id);
    }
    if let Some(drop_directory) = drop_directory
        && relative_path(drop_directory).is_err()
    {
        return Err(CliError::input(
            "drop directory must be nonempty, relative and free of traversal components",
        ));
    }
    if enforce {
        confirm("request drop-janitor enforce mode", &volume_id, yes)?;
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        });
    // A transient, one-off schedule uses the published schedule surface. The
    // payload names the volume instead of pinning its id so it never matches
    // the per-volume janitor seeding query and cannot suppress the periodic
    // janitor; the CLI retires it after the run. When the operator does not
    // name a drop, the payload omits `dropDirectory` so the API resolves the
    // volume's watcher drop (ADR-0067 §4.2) instead of assuming `incoming`.
    let payload = match drop_directory {
        Some(drop_directory) => json!({
            "action": "dropJanitor",
            "volumeName": volume_name,
            "dropDirectory": drop_directory,
            "enforce": enforce,
        }),
        None => json!({
            "action": "dropJanitor",
            "volumeName": volume_name,
            "enforce": enforce,
        }),
    }
    .to_string();
    let schedule = call(
        client,
        "POST",
        "api/v1/admin/job-schedules",
        &[],
        Some(&json!({
            "kind": "drop_janitor",
            "intervalMs": 31_536_000_000_i64,
            "nextRunAtMillis": now_ms,
            "overlapPolicy": "coalesce",
            "payload": payload,
        })),
    )?;
    let schedule_id = schedule
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| CliError::contract("the schedule response did not include id"))?;
    let outcome = trigger_drop_janitor(client, schedule_id, &volume_id, timeout_seconds);
    // Retire the transient schedule even when the wait failed, so an
    // interrupted command cannot leave a recurring janitor behind.
    if let Ok(schedule) = public_id(schedule_id) {
        let _ = call(
            client,
            "DELETE",
            &format!("api/v1/admin/job-schedules/{}", schedule),
            &[],
            None,
        );
    }
    outcome
}

/// Run due schedules, wait for the transient janitor job, and fetch its report.
fn trigger_drop_janitor(
    client: &ApiClient,
    schedule_id: &str,
    volume_id: &str,
    timeout_seconds: u64,
) -> Result<Outcome> {
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_secs(timeout_seconds.clamp(1, 3_600));
    call(
        client,
        "POST",
        "api/v1/admin/job-schedules/run-due",
        &[],
        Some(&json!({})),
    )?;
    let mut delay = std::time::Duration::from_millis(250);
    let job_id = loop {
        let jobs = call(
            client,
            "GET",
            "api/v1/admin/jobs",
            &[
                ("kind".to_owned(), "drop_janitor".to_owned()),
                ("schedule".to_owned(), public_id(schedule_id)?.to_owned()),
                ("limit".to_owned(), "10".to_owned()),
            ],
            None,
        )?;
        let found = jobs
            .get("items")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|job| job.get("id"))
            .and_then(Value::as_str);
        if let Some(job_id) = found {
            break job_id.to_owned();
        }
        if std::time::Instant::now() >= deadline {
            return Err(CliError::new(
                "TIMEOUT",
                6,
                "the janitor run was not queued in time; the transient schedule was retired",
            ));
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(std::time::Duration::from_secs(2));
    };
    eprintln!(
        "drop-janitor: queued job {} for volume {}",
        output::safe_text(&job_id),
        output::safe_text(volume_id)
    );
    let state = loop {
        let snapshot = call(
            client,
            "GET",
            &format!("api/v1/admin/jobs/{}", public_id(&job_id)?),
            &[],
            None,
        )?;
        let state = snapshot
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        if matches!(state.as_str(), "succeeded" | "failed" | "cancelled") {
            break state;
        }
        if std::time::Instant::now() >= deadline {
            return Err(CliError::new(
                "TIMEOUT",
                6,
                format!(
                    "drop-janitor job {} did not finish within {timeout_seconds}s; it continues \
                     on the server and its report will be available when it completes",
                    output::safe_text(&job_id)
                ),
            ));
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(std::time::Duration::from_secs(2));
    };
    let report = loop {
        if let Some(report) = find_drop_janitor_report(client, Some(&job_id))? {
            break report;
        }
        if std::time::Instant::now() >= deadline {
            return Err(CliError::contract(format!(
                "drop-janitor job {} finished ({state}) but its report was not found",
                output::safe_text(&job_id)
            )));
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    if state != "succeeded" {
        return Err(CliError::new(
            "JOB_FAILED",
            6,
            format!(
                "drop-janitor job {} finished {state}; its partial report was not printed",
                output::safe_text(&job_id)
            ),
        ));
    }
    Ok(Outcome::Report(report))
}

/// Resolve the target Storage Volume to its public id and display name.
fn resolve_janitor_volume(client: &ApiClient, requested: Option<&str>) -> Result<(String, String)> {
    let volumes = call(client, "GET", "api/v1/admin/storage/volumes", &[], None)?;
    let items = volumes
        .as_array()
        .ok_or_else(|| CliError::contract("the volumes response was not an array"))?;
    let describe = |item: &Value| -> Option<(String, String)> {
        let id = item.get("id").and_then(Value::as_str)?;
        let name = item.get("name").and_then(Value::as_str)?;
        Some((id.to_owned(), name.to_owned()))
    };
    if let Some(requested) = requested {
        let requested = public_id(requested)?;
        let item = items
            .iter()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(requested))
            .ok_or_else(|| CliError::input("the requested Storage Volume does not exist"))?;
        if item.get("status").and_then(Value::as_str) != Some("active") {
            return Err(CliError::input(
                "the requested Storage Volume is not active",
            ));
        }
        return describe(item)
            .ok_or_else(|| CliError::contract("the volume response omitted id or name"));
    }
    let active: Vec<&Value> = items
        .iter()
        .filter(|item| item.get("status").and_then(Value::as_str) == Some("active"))
        .collect();
    match active.as_slice() {
        [only] => describe(only)
            .ok_or_else(|| CliError::contract("the volume response omitted id or name")),
        [] => Err(CliError::input(
            "no active Storage Volume is registered; register one before running the janitor",
        )),
        _ => Err(CliError::input(
            "more than one active Storage Volume is registered; pass --volume <id>",
        )),
    }
}

/// Fetch the janitor report snapshot, newest first, optionally matching one job.
fn find_drop_janitor_report(client: &ApiClient, job_id: Option<&str>) -> Result<Option<Value>> {
    let snapshots = call(
        client,
        "GET",
        "api/v1/admin/reports/snapshots",
        &[("limit".to_owned(), "100".to_owned())],
        None,
    )?;
    let items = match snapshots.as_array() {
        Some(items) => items,
        None => return Ok(None),
    };
    for item in items {
        if item.get("kind").and_then(Value::as_str) != Some("drop_janitor") {
            continue;
        }
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let payload = call(
            client,
            "GET",
            &format!("api/v1/admin/reports/snapshots/{}", public_id(id)?),
            &[],
            None,
        )?;
        match job_id {
            Some(wanted) if payload.get("jobId").and_then(Value::as_str) != Some(wanted) => {
                continue;
            }
            _ => return Ok(Some(payload)),
        }
    }
    Ok(None)
}

/// Print the latest dry-run report for a Volume without triggering a run.
fn latest_drop_janitor_report(client: &ApiClient, volume: &str) -> Result<Outcome> {
    let snapshots = call(
        client,
        "GET",
        "api/v1/admin/reports/snapshots",
        &[("limit".to_owned(), "100".to_owned())],
        None,
    )?;
    let items = snapshots
        .as_array()
        .ok_or_else(|| CliError::contract("the snapshots response was not an array"))?;
    for item in items {
        if item.get("kind").and_then(Value::as_str) != Some("drop_janitor") {
            continue;
        }
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let payload = call(
            client,
            "GET",
            &format!("api/v1/admin/reports/snapshots/{}", public_id(id)?),
            &[],
            None,
        )?;
        if payload.get("volume").and_then(Value::as_str) == Some(volume) {
            return Ok(Outcome::Report(payload));
        }
    }
    Err(CliError::input(format!(
        "no drop-janitor report exists for volume {}; run `melodee admin drop-janitor` first",
        output::safe_text(volume)
    )))
}

fn run_notifications(command: &NotificationsCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        NotificationsCommand::List { limit } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                if !(1..=100).contains(limit) {
                    return Err(CliError::input("limit must be between 1 and 100"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(call(
                client,
                "GET",
                "api/v1/admin/notifications",
                &query,
                None,
            )?))
        }
        NotificationsCommand::Test { yes } => {
            confirm("queue controlled test notification", "all channels", *yes)?;
            Ok(Outcome::Report(call(
                client,
                "POST",
                "api/v1/admin/notifications/test",
                &[],
                Some(&json!({})),
            )?))
        }
    }
}

fn run_metrics(client: &ApiClient) -> Result<Outcome> {
    let response = client
        .admin_stream("api/v1/admin/metrics", &[], "text/plain")
        .map_err(forbidden_context)?;
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !content_type.starts_with("text/plain") {
        return Err(CliError::contract("metrics response is not text/plain"));
    }
    write_stream(response, None)?;
    Ok(Outcome::Done)
}

fn run_api(
    client: &ApiClient,
    operation_id: &str,
    params: &[(String, String)],
    query: &[(String, String)],
    data: &Option<String>,
    data_file: &Option<PathBuf>,
    yes: bool,
) -> Result<Outcome> {
    let operation = operations::find(operation_id)
        .ok_or_else(|| CliError::input("unknown OpenAPI operation id"))?;
    if operation.method != "GET" {
        confirm("admin operation", operation_id, yes)?;
    }
    let mut path = operation.path.to_owned();
    for name in operation.path_params {
        let value = params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .ok_or_else(|| CliError::input(format!("missing --param {name}=VALUE")))?;
        path = path.replace(&format!("{{{name}}}"), segment(value)?);
    }
    for name in operation.query_params {
        if !query.iter().any(|(key, _)| key == name) {
            // Query parameters are optional in this contract; required query
            // parameters would be rejected by the server, never guessed here.
            let _ = name;
        }
    }
    let body = match (data, data_file) {
        (Some(text), None) => Some(
            serde_json::from_str(text).map_err(|_| CliError::input("--data is not valid JSON"))?,
        ),
        (None, Some(path)) => Some(read_json_file(path, 64 * 1024 * 1024)?),
        (None, None) => None,
        (Some(_), Some(_)) => unreachable!("clap conflicts"),
    };
    if body.is_none() && operation.request_schema.is_some() {
        return Err(CliError::input(
            "this operation requires --data or --data-file with its published request body",
        ));
    }
    if body.is_some() && operation.method == "GET" {
        return Err(CliError::input("GET operations do not accept a body"));
    }
    Ok(Outcome::Report(call(
        client,
        operation.method,
        &path,
        query,
        body.as_ref(),
    )?))
}

fn coverage_command(id: &str) -> &'static str {
    match id {
        "adminReportCatalog" => "admin reports catalog",
        "adminReportIngestion" => "admin reports ingestion",
        "adminReportCompleteness" => "admin reports completeness",
        "adminReportAcclaim" => "admin reports acclaim ...",
        "adminExplainAcclaim" => "admin curation explain ID",
        "adminListReleaseCurations" => "admin curation release-cards ID ...",
        "adminListArtistCurations" => "admin curation artist-cards ID ...",
        "adminListReferenceCurations" => "admin curation reference-cards ID ...",
        "adminCurationOverview" => "admin reports curation-overview",
        "adminCurationCompletion" => "admin reports curation-completion",
        "adminCurationAppearances" => "admin reports curation-appearances ...",
        "adminCurationMissingArtists" => "admin reports curation-missing-artists",
        "adminCurationByArtist" => "admin reports curation-by-artist",
        "adminCurationDecadeGenre" => "admin reports curation-decade-genre",
        "adminCurationOverlap" => "admin reports curation-overlap",
        "adminCurationSources" => "admin reports curation-sources",
        "adminCurationProgress" => "admin reports curation-progress ...",
        "adminCurationAcquisitionPlan" => "admin reports curation-plan ...",
        "adminListCurationViews" => "admin curation view-list",
        "adminCreateCurationView" => "admin curation view-create --data-file FILE --yes",
        "adminDeleteCurationView" => "admin curation view-delete ID --yes",
        "adminReconcileCurations" => "admin curation reconcile [--preview] [--yes]",
        "adminRecalculateCurations" => "admin curation recalculate [--preview] [--yes]",
        "adminReportCurationMissing" => "admin reports curation-missing ...",
        "adminListCurations" => "admin curation list ...",
        "adminCreateCurationImport" => "admin curation import ...",
        "adminGetCurationImport" => "admin curation preview ID",
        "adminApplyCurationImport" => "admin curation apply ID --revision N --yes",
        "adminListCurationEntries" => "admin curation show ID ...",
        "adminArchiveCuration" => "admin curation archive ID --revision N --yes",
        "adminRestoreCuration" => "admin curation restore ID --revision N --yes",
        "adminExportCuration" => "admin curation export ID [--out FILE]",
        "adminGetCuration" => "admin curation get ID",
        "adminUpdateCuration" => "admin curation update ID --data-file FILE --yes",
        "adminListCurationEditions" => "admin curation edition-list ID",
        "adminActivateCurationEdition" => {
            "admin curation edition-activate ID EDITION --revision N --yes"
        }
        "adminSplitCurationEntry" => {
            "admin curation split-entry CURATION ENTRY --data-file FILE --yes"
        }
        "adminListCurationSources" => "admin curation source-list",
        "adminCreateCurationSource" => "admin curation source-create --data-file FILE --yes",
        "adminGetCurationSource" => "admin curation source-show ID",
        "adminUpdateCurationSource" => "admin curation source-update ID --data-file FILE --yes",
        "adminListCurationImports" => "admin curation import-list",
        "adminCancelCurationImport" => "admin curation import-cancel ID --yes",
        "adminGetCurationReference" => "admin curation reference ID",
        "adminSetCurationPreference" => "admin curation preference ID --data-file FILE --yes",
        "adminMergeCurationReferences" => {
            "admin curation merge-reference ID --data-file FILE --yes"
        }
        "adminSplitCurationReference" => "admin curation split-reference ID --data-file FILE --yes",
        "adminRejectCurationCandidate" => {
            "admin curation reject-candidate ID (--release-id RELEASE | --data-file FILE) --yes"
        }
        "adminConfirmCurationCandidate" => {
            "admin curation confirm-candidate ID (--release-id RELEASE | --data-file FILE) --yes"
        }
        "adminGetCurationPolicy" => "admin curation policy-get ...",
        "adminSetCurationPolicy" => "admin curation policy-set --data-file FILE --yes",
        "adminPreviewCurationPolicy" => "admin curation policy-preview --data-file FILE",

        "adminReportStorage" => "admin reports storage",
        "adminReportJobs" => "admin reports jobs",
        "adminReportProviders" => "admin reports providers",
        "adminReportQuality" => "admin reports quality",
        "adminListReportSnapshots" => "admin reports snapshots",
        "adminGetReportSnapshot" => "admin reports snapshot ID",
        "adminCaptureReportSnapshot" => "admin reports capture --kind KIND",
        "adminListJobs" => "admin jobs list ...",
        "adminListJobControls" => "admin jobs controls",
        "adminUpdateJobControl" => "admin jobs control KIND ...",
        "adminListJobSchedules" => "admin jobs schedules",
        "adminCreateJobSchedule" => "admin jobs schedule-create ...",
        "adminUpdateJobSchedule" => "admin jobs schedule-update ID ...",
        "adminDeleteJobSchedule" => "admin jobs schedule-delete ID --yes",
        "adminRunDueJobSchedules" => "admin jobs run-due",
        "adminGetJob" => "admin jobs show ID",
        "adminCancelJob" => "admin jobs cancel ID --reason ... --yes",
        "adminJobEvents" => "admin jobs events ID | admin jobs watch ID",
        "adminUpdateJobProgress" => "admin jobs progress ID ...",
        "adminRetryJob" => "admin jobs retry ID --reason ...",
        "enqueueIngest" => "admin jobs enqueue-ingest VOLUME ...",
        "enqueueNormalize" => "admin jobs enqueue-normalize VOLUME ...",
        "adminListStorageVolumes" => "admin storage volumes",
        "adminListStorageAssets" => "admin storage assets ...",
        "adminBrowseInbound" => "admin storage inbound --volume ...",
        "adminBrowseInboundReviews" => "admin storage inbound-reviews --volume ...",
        "adminInboundAction" => {
            "admin storage inbound-action --volume ... --path ... --action retry|ignore|unignore|metadata"
        }
        "listAdminAccounts" => "admin accounts list ...",
        "adminGetAccountProfile" => "admin accounts profile ID ...",
        "adminNowPlaying" => "admin now-playing ...",
        "adminGetConfiguration" => "admin configuration",
        "adminUpdatePurgeExtensions" => "admin set-purge-extensions [--ext EXT ...] --yes",
        "adminGetDoctor" => "admin doctor",
        "adminListLogs" => "admin logs ...",
        "adminMusicbrainzStatus" => "admin musicbrainz status",
        "adminTriggerMusicbrainzSync" => "admin musicbrainz sync",
        "adminSearchMusicbrainzArtists" => "admin musicbrainz artists ...",
        "adminListMusicbrainzArtistReleases" => "admin musicbrainz artist-releases ID ...",
        "adminLinkReleaseMusicbrainz" => "admin catalog release link-musicbrainz ID ...",
        "adminReportMissingReleaseArtwork" => "admin reports missing-release-artwork ...",
        "adminReportMissingArtistArtwork" => "admin reports missing-artist-artwork ...",
        "adminReportHighlights" => "admin reports highlights",
        "adminBulkDeleteReviews" => "admin catalog reviews-delete ID ... --yes",
        "adminPreviewArtistMerge" => "admin catalog artist merge-preview ID --target-artist-id ID",
        "adminMergeArtist" => {
            "admin catalog artist merge ID --target-artist-id ID --reason ... --mappings-file FILE --yes"
        }
        "adminListArtistMerges" => "admin catalog artist merges ...",
        "adminGetArtistMerge" => "admin catalog artist merge-show ID",
        "adminPreviewReleaseMerge" => {
            "admin catalog release merge-preview ID --target-release-id ID"
        }
        "adminMergeRelease" => {
            "admin catalog release merge ID --target-release-id ID --preview-fingerprint HEX --reason ... --yes"
        }
        "adminListReleaseMerges" => "admin catalog release merges ...",
        "adminGetReleaseMerge" => "admin catalog release merge-show ID",
        "adminRepairReleaseFeatures" => "admin catalog release feature-repair ID --yes",
        "adminListReleaseAliases" => "admin catalog release alias-list ID ...",
        "adminCreateReleaseAlias" => "admin catalog release alias-add ID ... --yes",
        "adminUpdateReleaseAlias" => "admin catalog release alias-update ID ALIAS ... --yes",
        "adminDeleteReleaseAlias" => "admin catalog release alias-delete ID ALIAS --yes",
        "adminGetSidecarInspector" => "admin ingest sidecar-inspector",
        "adminInspectSidecar" => "admin ingest sidecar-inspect FILE",
        "adminGetStorageVolumeDetail" => "admin storage show ID",
        "getAdminAccount" => "admin accounts show ID",
        "setAdminAccountStatus" => "admin accounts status ID ... --yes",
        "grantAdminAccountCapability" => "admin accounts grant ID ... --yes",
        "revokeAdminAccountCapability" => "admin accounts revoke ID ... --yes",
        "revokeAdminAccountSessions" => "admin accounts revoke-sessions ID --yes",
        "adminListNotifications" => "admin notifications list",
        "adminTestNotification" => "admin notifications test --yes",
        "getMetrics" => "admin metrics",
        "getAuthMailDiagnostics" => "admin mail-diagnostics",
        "adminGetReview" => "admin catalog review-show ID",
        "setTrackGenres" => "admin catalog track genres ID ... --yes",
        "adminUpdateStorageVolume" => "admin storage volume-update ID ... --yes",
        "adminMoveAsset" => "admin storage move ASSET --target-volume-id ... --yes",
        "adminEnqueueStorageMove" => "admin storage enqueue-move ASSET ... --yes",
        "adminQuarantineAsset" => "admin storage quarantine ASSET --yes",
        "adminReleaseAssetQuarantine" => "admin storage release ASSET",
        "adminListReviews" => "admin catalog reviews",
        "adminResolveReview" => "admin catalog review-resolve ID ... --yes",
        "adminArtistLocks" => "admin catalog artist locks ID",
        "adminSetArtistLock" => "admin catalog artist lock ID FIELD ...",
        "adminReleaseArtistLock" => "admin catalog artist unlock ID FIELD",
        "adminListArtistAliases" => "admin catalog artist alias-list ID ...",
        "adminCreateArtistAlias" => "admin catalog artist alias ID ...",
        "adminUpdateArtistAlias" => "admin catalog artist alias-update ID ALIAS ... --yes",
        "adminDeleteArtistAlias" => "admin catalog artist alias-delete ID ALIAS --yes",
        "adminReleaseLocks" => "admin catalog release locks ID",
        "adminSetReleaseLock" => "admin catalog release lock ID FIELD ...",
        "adminReleaseReleaseLock" => "admin catalog release unlock ID FIELD",
        "adminSetReleaseClassification" => "admin catalog release classify ID ... --yes",
        "adminTrackLocks" => "admin catalog track locks ID",
        "adminSetTrackLock" => "admin catalog track lock ID FIELD ...",
        "adminReleaseTrackLock" => "admin catalog track unlock ID FIELD",
        "adminLockTrackAsset" => "admin catalog track asset-lock ID ...",
        "adminReleaseTrackAsset" => "admin catalog track asset-unlock ID",
        "adminSetPreferredAsset" => "admin catalog track preferred ID ... --yes",
        "adminMergeTrack" => "admin catalog track merge ID ... --yes",
        "adminSplitMerge" => "admin catalog split MERGE ... --yes",
        "adminTrackQuality" => "admin catalog track quality ID",
        "adminListProviderCircuits" => "admin providers circuits",
        "adminResetProviderCircuit" => "admin providers reset HOST --yes",
        "adminQualityCalibration" => "admin catalog quality calibration",
        "adminReassessQuality" => "admin catalog quality reassess",
        "adminExportCorrections" => "admin catalog corrections export",
        "adminImportCorrections" => "admin catalog corrections import FILE [--apply --yes]",
        "adminLegacyTrackFields" => "admin catalog legacy track-fields",
        "adminLegacyPreview" => "admin catalog legacy preview FILE",
        "adminLegacyReconcile" => "admin catalog legacy reconcile FILE",
        "adminRecordMatchDecision" => "admin catalog match-decision ...",
        "adminPruneArtwork" => "admin artwork prune --yes",
        "adminPruneArtworkCache" => "admin artwork prune-cache --max-bytes ... --yes",
        "adminUploadArtwork" => "admin artwork upload KIND ID --file ... --yes",
        "adminFetchProviderArtwork" => "admin artwork fetch KIND ID --url ... --yes",
        "adminUpdateArtist" => "admin catalog artist update ID --revision N ... --yes",
        "adminUpdateRelease" => "admin catalog release update ID --revision N ... --yes",
        "adminUpdateTrack" => "admin catalog track update ID --revision N [--title ...] --yes",
        "adminTrackTags" => "admin catalog track tags ID [--membership-id ID]",
        "adminWriteTrackTags" => {
            "admin catalog track write-tags ID --revision N [--membership-id ID] --yes"
        }
        "adminReplaceTrackCredits" => {
            "admin catalog track credits ID --revision N --credits-file FILE --yes"
        }
        "getAdminEditingVocabulary" => "admin catalog vocabulary",
        "adminListMerges" => "admin catalog merges ...",
        "adminGetMerge" => "admin catalog merge-show ID",
        "adminListOwnerArtworks" => "admin artwork owners ...",
        "adminGetOwnerArtwork" => "admin artwork owner-show ID",
        "adminListArtworkSearches" => "admin artwork searches",
        "adminSearchArtworkAlternatives" => {
            "admin artwork alternatives KIND ID --purpose ... --yes"
        }
        "adminGetArtworkAlternativeRequest" => "admin artwork alternative-status ID",
        "adminPreviewArtworkAlternative" => "admin artwork alternative-preview ID --out FILE",
        "adminSelectArtworkAlternative" => "admin artwork alternative-select ID ... --yes",
        "adminGetArtworkSearch" => "admin artwork search-show ID ...",
        "adminCancelArtworkSearch" => "admin artwork search-cancel ID --yes",
        "adminSubmitArtworkSearch" => "admin artwork find ... --yes",
        "adminPreviewArtworkSearch" => "admin artwork preview ...",
        "adminArtistArtworkSummary" => "admin artwork artist-summary ID ...",
        "adminListArtworkProviders" => "admin artwork providers",
        "adminLockArtworkPurpose" => "admin artwork lock KIND ID ... --yes",
        "adminUnlockArtworkPurpose" => "admin artwork unlock KIND ID ... --yes",
        "adminRestoreArtwork" => "admin artwork restore KIND ID ... --yes",
        "adminGetArtworkIdentity" => "admin artwork identity KIND ID",
        "adminListArtworkExclusions" => "admin artwork exclusions KIND ID",
        "adminRevokeArtworkExclusion" => "admin artwork revoke-exclusion KIND ID ... --yes",
        "adminPreviewNightlyArtwork" => "admin artwork nightly-preview",
        "adminRunNightlyArtwork" => "admin artwork nightly-run --yes",
        "adminGetStorageAsset" => "admin storage asset ID",
        "deleteAdminArtist" => "admin catalog artist delete ID [--delete-releases] --yes",
        "adminListArtistRelationships" => "admin catalog artist relationships ID ...",
        "adminCreateArtistRelationship" => "admin catalog artist relationship-create ID ...",
        "adminUpdateArtistRelationship" => "admin catalog artist relationship-update ID ...",
        "adminDeleteArtistRelationship" => "admin catalog artist relationship-delete ID --yes",
        "deleteAdminRelease" => "admin catalog release delete ID [--delete-tracks] --yes",
        "deleteAdminTrack" => "admin catalog track delete ID --yes",
        "updateAdminAccount" => "admin accounts update ID --display-name NAME --yes",
        "uploadAdminAccountAvatar" => "admin accounts avatar-upload ID --file ... --yes",
        "getAdminAccountAvatar" => "admin accounts avatar-show ID --out FILE",
        "deleteAdminAccountAvatar" => "admin accounts avatar-delete ID --yes",
        "listAdminAccountInvitations" => "admin accounts invitations ...",
        "createAdminAccountInvitation" => {
            "admin accounts invite --display-name NAME --out FILE --yes"
        }
        "cancelAdminAccountInvitation" => "admin accounts cancel-invitation ID --yes",
        "reissueAdminAccountInvitation" => {
            "admin accounts reinvite ID --out FILE [--expires-in-hours N] --yes"
        }
        "adminListDynamicPlaylists" => "playlist list --scope catalog ...",
        "adminCreateDynamicPlaylist" => "playlist create --scope catalog ...",
        "adminPreviewDynamicPlaylistImport" => {
            "playlist import FILE --format definition --scope catalog --preview"
        }
        "adminApplyDynamicPlaylistImport" => {
            "playlist import --format definition --scope catalog --plan ID --apply ..."
        }
        "adminPreviewDynamicPlaylist" => "playlist preview --file FILE --scope catalog ...",
        "adminDeleteDynamicPlaylist" => "playlist delete ID --revision N --yes",
        "adminGetDynamicPlaylist" => "playlist show ID --scope catalog",
        "adminUpdateDynamicPlaylist" => "playlist update ID --scope catalog ...",
        "adminSetDynamicPlaylistActive" => "playlist activate ID --revision N --scope catalog",
        "adminExportDynamicPlaylistDefinition" => {
            "playlist export ID --format definition --scope catalog"
        }
        _ => "admin api OPERATION_ID ...",
    }
}

pub fn coverage_live(id: &str) -> &'static str {
    match id {
        "adminReportCatalog"
        | "adminReportIngestion"
        | "adminReportStorage"
        | "adminReportJobs"
        | "adminReportProviders"
        | "adminReportQuality"
        | "adminListReportSnapshots"
        | "adminGetReportSnapshot"
        | "adminCaptureReportSnapshot"
        | "adminListJobControls"
        | "adminUpdateJobControl"
        | "adminListJobSchedules"
        | "adminCreateJobSchedule"
        | "adminUpdateJobSchedule"
        | "adminDeleteJobSchedule"
        | "adminRunDueJobSchedules"
        | "adminGetJob"
        | "adminCancelJob"
        | "adminJobEvents"
        | "adminUpdateJobProgress"
        | "adminListStorageVolumes"
        | "adminUpdateStorageVolume"
        | "adminQuarantineAsset"
        | "adminReleaseAssetQuarantine"
        | "adminListReviews"
        | "adminArtistLocks"
        | "adminSetArtistLock"
        | "adminReleaseArtistLock"
        | "adminCreateArtistAlias"
        | "adminReleaseLocks"
        | "adminSetReleaseLock"
        | "adminReleaseReleaseLock"
        | "adminSetReleaseClassification"
        | "adminTrackLocks"
        | "adminSetTrackLock"
        | "adminReleaseTrackLock"
        | "adminMergeTrack"
        | "adminSplitMerge"
        | "adminTrackQuality"
        | "adminListProviderCircuits"
        | "adminQualityCalibration"
        | "adminReassessQuality"
        | "adminExportCorrections"
        | "adminImportCorrections"
        | "adminLegacyTrackFields"
        | "adminLegacyPreview"
        | "adminLegacyReconcile"
        | "adminRecordMatchDecision"
        | "adminPruneArtwork"
        | "adminPruneArtworkCache"
        | "adminUploadArtwork"
        | "adminRetryJob"
        | "adminMoveAsset"
        | "adminEnqueueStorageMove"
        | "adminSetPreferredAsset"
        | "adminResolveReview"
        | "adminResetProviderCircuit"
        | "adminFetchProviderArtwork"
        | "adminLockTrackAsset"
        | "adminReleaseTrackAsset"
        | "enqueueIngest"
        | "enqueueNormalize"
        | "adminListJobs"
        | "adminListStorageAssets"
        | "adminBrowseInbound"
        | "listAdminAccounts"
        | "getAdminAccount"
        | "adminGetReview"
        | "setTrackGenres"
        | "setAdminAccountStatus"
        | "grantAdminAccountCapability"
        | "revokeAdminAccountCapability"
        | "revokeAdminAccountSessions"
        | "getMetrics"
        | "adminListNotifications"
        | "adminTestNotification" => "verified (C6 live)",
        // Added after the recorded disposable-live baseline: deterministic
        // loopback mock tests only, no live exercise yet.
        "adminGetConfiguration"
        | "adminGetDoctor"
        | "adminListLogs"
        | "adminMusicbrainzStatus"
        | "adminTriggerMusicbrainzSync"
        | "adminSearchMusicbrainzArtists"
        | "adminListMusicbrainzArtistReleases"
        | "adminLinkReleaseMusicbrainz"
        | "adminReportMissingReleaseArtwork"
        | "adminReportMissingArtistArtwork"
        | "adminBulkDeleteReviews"
        | "adminPreviewArtistMerge"
        | "adminMergeArtist"
        | "adminListArtistMerges"
        | "adminGetArtistMerge"
        | "adminPreviewReleaseMerge"
        | "adminMergeRelease"
        | "adminListReleaseMerges"
        | "adminGetReleaseMerge"
        | "adminRepairReleaseFeatures"
        | "adminGetStorageVolumeDetail"
        | "adminBrowseInboundReviews"
        | "adminReportHighlights"
        | "adminUpdatePurgeExtensions" => "mock-verified",
        _ => "not exercised",
    }
}

fn coverage_limitation(id: &str) -> &'static str {
    match id {
        "adminGetJob"
        | "adminJobEvents"
        | "adminUpdateJobProgress"
        | "adminCancelJob"
        | "adminRetryJob" => {
            "job ids come from schedules/worker state; no job-list endpoint is published"
        }
        "adminListNotifications" | "adminTestNotification" => {
            "requires operations.read/write plus the admin_jobs capability"
        }
        "adminDeleteJobSchedule" => {
            "retirement is idempotent, hides the schedule from active listings and retains occurrence/job history"
        }
        "adminUploadArtwork" => {
            "raw JPEG/PNG/WebP body of 1 byte..server-configured maximum; decoded dimensions are server-bounded to 12,000 px and 80,000,000 pixels"
        }
        "adminReportIngestion" => {
            "inclusive epoch-ms range defaults to 30 days, maximum 366 days; IANA timezone defaults to UTC and invalid zones are 422"
        }
        "adminLegacyPreview" | "adminLegacyReconcile" => "bounded no-write preview/reconcile only",
        "adminListReviews" => {
            "live-verified with one open fixture review; real review-queue scale is external"
        }
        "adminMoveAsset" | "adminEnqueueStorageMove" => {
            "live-verified with two loopback-mounted volumes and a synthetic asset; real NAS/mount-loss qualification is external"
        }
        "adminFetchProviderArtwork" | "adminResetProviderCircuit" => {
            "public HTTPS image URLs are fetched with SSRF bounds; loopback hosts require an explicit provider allowlist; real provider-host qualification is external"
        }
        "enqueueIngest" | "enqueueNormalize" => {
            "requires an active volume and a safety-checked inbound path"
        }
        "deleteAdminArtist" | "deleteAdminRelease" | "deleteAdminTrack" => {
            "permanent deletion; the optional cascade is explicit and shared Tracks are detached, not deleted"
        }
        "adminPreviewArtistMerge" | "adminMergeArtist" => {
            "one explicit mapping is required per live source Release; targetReleaseId null moves the Release under the target Artist; apply is audit-reasoned and journaled"
        }
        "adminPreviewReleaseMerge" | "adminMergeRelease" => {
            "standalone Release merge requires the target Release and the preview fingerprint from a fresh preview; apply is audit-reasoned and journaled"
        }
        "adminRepairReleaseFeatures" => {
            "repairs featured-artist title normalization for one Release and records a journal entry per changed Track"
        }
        "updateAdminAccount"
        | "uploadAdminAccountAvatar"
        | "getAdminAccountAvatar"
        | "deleteAdminAccountAvatar" => {
            "requires admin_accounts and recent interactive authentication; avatar bytes are bounded to the server-configured maximum"
        }
        _ => "",
    }
}

pub fn coverage() -> Value {
    let rows: Vec<Value> = operations::admin_operations()
        .map(|operation| {
            json!({
                "operation_id": operation.id,
                "method": operation.method,
                "path": operation.path,
                "required_scope": operation.scope,
                "request_schema": operation.request_schema,
                "request_content": operation.request_content,
                "response_schema": operation.response_schema,
                "response_content": operation.response_content,
                "success_status": operation.success_status,
                "cli_command": coverage_command(operation.id),
                "implementation": "implemented",
                "test": "generated catalog + C6 mock + C6 live",
                "live": coverage_live(operation.id),
                "limitations": coverage_limitation(operation.id),
            })
        })
        .collect();
    json!({
        "contract": operations::CONTRACT_VERSION,
        "operation_count": operations::OPERATION_COUNT,
        "admin_operation_count": rows.len(),
        "rows": rows
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn parse_alias_plan_validates_uuids_and_non_empty_entries() {
        let valid = json!({
            "artistAliases": [
                { "artistId": "22222222-2222-4222-8222-222222222222", "name": "Queensryche" }
            ],
            "releaseAliases": [
                { "releaseId": "33333333-3333-4333-8333-333333333333", "name": "Scenes from a Memory", "scope": "curation" }
            ]
        });
        let parsed = parse_alias_plan(valid).expect("valid plan");
        assert_eq!(parsed.artist_aliases.len(), 1);
        assert_eq!(parsed.release_aliases.len(), 1);

        let empty = json!({ "artistAliases": [], "releaseAliases": [] });
        assert!(parse_alias_plan(empty).is_err());

        let bad_id = json!({ "artistAliases": [{ "artistId": "not-a-uuid", "name": "Band" }] });
        assert!(parse_alias_plan(bad_id).is_err());
    }

    #[test]
    fn classify_alias_entry_detects_canonical_and_existing_matches() {
        let existing: HashSet<String> = ["scenes from a memory".to_owned()].into_iter().collect();

        let dup_existing = classify_alias_entry(
            "release",
            "33333333-3333-4333-8333-333333333333",
            "  Scenes   from a MEMORY ",
            "curation",
            Some("Metropolis Pt. 2: Scenes From A Memory"),
            &existing,
        );
        assert!(dup_existing.exists);
        assert!(!dup_existing.canonical_match);

        let canon = classify_alias_entry(
            "artist",
            "22222222-2222-4222-8222-222222222222",
            "dream  theater",
            "curation",
            Some("Dream Theater"),
            &HashSet::new(),
        );
        assert!(canon.canonical_match);
    }
}
