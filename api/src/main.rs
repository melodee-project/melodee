//! `melodee-api` binary entry point.
//!
//! The binary stays thin: parse and validate configuration, install logging,
//! bind the listener and serve the router until a shutdown signal arrives. All
//! testable behavior lives in the library so it can be exercised without a
//! socket.

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

use melodee_api::http::{AppState, BuildInfo, NativeApi};
use melodee_api::job_handlers::{
    CleanupHandler, ImportStateHandler, IngestHandler, MoveHandler, NormalizeHandler, ProbeHandler,
    ReassessHandler, ReconcileHandler, ReportHandler,
};
use melodee_api::{Database, config::Settings, http, jobs_runtime, notify, telemetry};
use tokio::net::TcpListener;
use tracing::{error, info};

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-V" | "--version") => {
            println!("melodee-api {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("bootstrap") => return bootstrap_command(&args[1..]).await,
        Some("migrate") => return migrate_command(&args[1..]).await,
        Some("storage") => return storage_command(&args[1..]).await,
        None | Some("serve") => {}
        Some(other) => {
            eprintln!(
                "melodee-api: unknown command {other:?}\n\
                 Commands: serve (default), migrate, bootstrap, storage init\n\n{}",
                melodee_api::bootstrap_cli::USAGE
            );
            return ExitCode::FAILURE;
        }
    }
    // Configuration and logging are the only failures that happen before the
    // tracing subscriber exists, so they report on stderr directly.
    let settings = match Settings::from_env() {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("melodee-api: configuration error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = telemetry::init(&settings.log) {
        eprintln!("melodee-api: logging initialisation error: {err}");
        return ExitCode::FAILURE;
    }

    let state = match build_state(&settings).await {
        Ok(state) => state,
        Err(reason) => {
            error!(reason, "startup dependency failure");
            return ExitCode::FAILURE;
        }
    };

    let build = BuildInfo::current();
    info!(
        service = build.service(),
        version = build.version(),
        bind = %settings.http.bind(),
        log_format = %settings.log.format(),
        log_filter = %settings.log.filter(),
        native_api = state.has_api(),
        "starting melodee-api"
    );

    let worker_shutdown = melodee_api::cancel::CancellationToken::new();
    let worker = state.api().map(|api| {
        let shutdown = worker_shutdown.clone();
        tokio::spawn(worker_loop(api.pool().clone(), shutdown))
    });
    let notifier = state.api().and_then(|api| {
        let telegram = notify::TelegramConfig::from_env();
        let smtp = settings.smtp().cloned();
        (telegram.is_some() || smtp.is_some())
            .then(|| tokio::spawn(notification_loop(api.pool().clone(), telegram, smtp)))
    });
    let served = serve(settings.http.bind(), state).await;
    if let Some(handle) = worker {
        // Ask the in-flight handler to cancel, then bound the wait. The blocking
        // pool cannot be aborted, but a cancellation-aware subprocess is killed
        // and publication is staged/atomic, so the lease is safe to retry.
        worker_shutdown.cancel();
        match tokio::time::timeout(std::time::Duration::from_secs(10), handle).await {
            Ok(Ok(())) => info!("worker loop stopped cleanly"),
            Ok(Err(error)) => error!(reason = %error, "worker loop task failed"),
            Err(_) => {
                tracing::warn!(
                    "worker loop did not stop within 10s; its lease will expire and be retried"
                );
            }
        }
    }
    if let Some(handle) = notifier {
        handle.abort();
        let _ = handle.await;
    }
    match served {
        Ok(()) => {
            info!("shutdown complete");
            ExitCode::SUCCESS
        }
        Err(err) => {
            error!(error = %err, "http server terminated with an error");
            ExitCode::FAILURE
        }
    }
}

/// Schema preflight/apply command for operators and deployment jobs.
async fn migrate_command(args: &[String]) -> ExitCode {
    let mut check = false;
    let mut require_current = false;
    for argument in args {
        match argument.as_str() {
            "--check" => check = true,
            "--require-current" => require_current = true,
            "-h" | "--help" => {
                print!("{}", melodee_api::db_cli::USAGE);
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!(
                    "melodee-api migrate: unknown option {other:?}\n\n{}",
                    melodee_api::db_cli::USAGE
                );
                return ExitCode::FAILURE;
            }
        }
    }
    let settings = match Settings::from_env() {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("melodee-api: configuration error: {err}");
            return ExitCode::FAILURE;
        }
    };
    match melodee_api::db_cli::run(&settings, check, require_current).await {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("melodee-api migrate: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Local operator bootstrap command for an empty installation.
///
/// This runs before the tracing subscriber is installed so the one-time challenge
/// goes only to the operator's console and never into structured logs.
async fn bootstrap_command(args: &[String]) -> ExitCode {
    let options = match melodee_api::bootstrap_cli::parse_options(args) {
        Ok(Some(options)) => options,
        Ok(None) => {
            print!("{}", melodee_api::bootstrap_cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!(
                "melodee-api bootstrap: {error}\n\n{}",
                melodee_api::bootstrap_cli::USAGE
            );
            return ExitCode::FAILURE;
        }
    };
    let settings = match Settings::from_env() {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("melodee-api: configuration error: {err}");
            return ExitCode::FAILURE;
        }
    };
    match melodee_api::bootstrap_cli::run(&settings, &options).await {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("melodee-api bootstrap: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Local operator command that initialises and registers a Storage Volume.
///
/// Registration is a filesystem-sensitive administrative action, so it stays a
/// local command with explicit paths rather than an HTTP route.
async fn storage_command(args: &[String]) -> ExitCode {
    let options = match melodee_api::storage_cli::parse_options(args) {
        Ok(Some(options)) => options,
        Ok(None) => {
            print!("{}", melodee_api::storage_cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!(
                "melodee-api storage: {error}\n\n{}",
                melodee_api::storage_cli::USAGE
            );
            return ExitCode::FAILURE;
        }
    };
    let settings = match Settings::from_env() {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("melodee-api: configuration error: {err}");
            return ExitCode::FAILURE;
        }
    };
    match melodee_api::storage_cli::run(&settings, &options).await {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("melodee-api storage: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Durable worker loop for the registered library handlers.
///
/// Only specialized kinds are claimed, so the Reassess handler cannot consume an
/// Ingest or Cleanup job it does not implement. The loop backs off on idle/error and
/// is aborted after the HTTP server finishes its graceful shutdown; an in-flight
/// job lease expires and is retried if the process stops.
#[allow(clippy::too_many_lines)] // explicit ordered specialized-kind dispatch
async fn worker_loop(pool: sqlx::PgPool, shutdown: melodee_api::cancel::CancellationToken) {
    let reassess = ReassessHandler::new();
    let cleanup = CleanupHandler::new();
    let report = ReportHandler::new();
    let move_asset = MoveHandler::new();
    let probe = ProbeHandler::new();
    let reconcile = ReconcileHandler::new();
    let ingest = IngestHandler::new();
    let normalize = NormalizeHandler::new();
    let import_state = ImportStateHandler::new();
    loop {
        if shutdown.is_cancelled() {
            info!("worker loop stopped for shutdown");
            return;
        }
        let now = melodee_domain::reporting::Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let mut executed = false;
        match jobs_runtime::run_once_kind_with_shutdown(
            &pool,
            "api-worker",
            &reassess,
            now,
            30_000,
            melodee_domain::jobs::JobKind::Reassess,
            &shutdown,
        )
        .await
        {
            Ok(Some(report)) => {
                info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                executed = true;
            }
            Ok(None) => {}
            Err(error) => error!(reason = error.reason_code(), "worker reassess failed"),
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &cleanup,
                now,
                30_000,
                melodee_domain::jobs::JobKind::Cleanup,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker cleanup failed"),
            }
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &report,
                now,
                30_000,
                melodee_domain::jobs::JobKind::Report,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker report failed"),
            }
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &move_asset,
                now,
                30_000,
                melodee_domain::jobs::JobKind::Publish,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker move failed"),
            }
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &probe,
                now,
                30_000,
                melodee_domain::jobs::JobKind::Probe,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker probe failed"),
            }
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &reconcile,
                now,
                30_000,
                melodee_domain::jobs::JobKind::Reconcile,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker reconcile failed"),
            }
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &ingest,
                now,
                120_000,
                melodee_domain::jobs::JobKind::Ingest,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker ingest failed"),
            }
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &normalize,
                now,
                60_000,
                melodee_domain::jobs::JobKind::Normalize,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker normalize failed"),
            }
        }
        if !executed {
            match jobs_runtime::run_once_kind_with_shutdown(
                &pool,
                "api-worker",
                &import_state,
                now,
                30_000,
                melodee_domain::jobs::JobKind::ImportState,
                &shutdown,
            )
            .await
            {
                Ok(Some(report)) => {
                    info!(job = %report.job.public_id().to_hyphenated(), state = report.state, "worker job finished");
                    executed = true;
                }
                Ok(None) => {}
                Err(error) => error!(reason = error.reason_code(), "worker import state failed"),
            }
        }
        if !executed {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    }
}

/// Drain queued operational notifications across the configured channels.
async fn notification_loop(
    pool: sqlx::PgPool,
    telegram: Option<notify::TelegramConfig>,
    smtp: Option<melodee_api::config::SmtpSettings>,
) {
    match notify::reset_sending(&pool).await {
        Ok(recovered) if recovered > 0 => {
            let now = melodee_domain::reporting::Timestamp::from_millis(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| {
                        u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                    }),
            );
            let day = now.as_millis() / (24 * 60 * 60 * 1_000);
            if let Err(error) = notify::publish(
                &pool,
                "notifications.recovered",
                "warning",
                &format!("Notification worker recovered {recovered} interrupted deliveries"),
                Some(&format!("notifications.recovered:{day}")),
                telegram.is_some(),
                smtp.is_some(),
            )
            .await
            {
                error!(
                    reason = error.to_string(),
                    "notification recovery notice failed"
                );
            }
        }
        Ok(_) => {}
        Err(error) => error!(reason = error.to_string(), "notification recovery failed"),
    }
    loop {
        let now = melodee_domain::reporting::Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        if let Some(config) = &telegram {
            match notify::deliver_due(&pool, config, now).await {
                Ok(delivered) if delivered > 0 => {
                    info!(
                        delivered,
                        endpoint = config.endpoint_label(),
                        "notifications delivered"
                    );
                }
                Ok(_) => {}
                Err(error) => error!(reason = error.to_string(), "notification delivery failed"),
            }
        }
        if let Some(smtp) = &smtp {
            match notify::deliver_email_due(&pool, smtp, now).await {
                Ok(delivered) if delivered > 0 => {
                    info!(delivered, channel = "email", "notifications delivered");
                }
                Ok(_) => {}
                Err(error) => error!(reason = error.to_string(), "email notification failed"),
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
    }
}

async fn serve(bind: SocketAddr, state: AppState) -> std::io::Result<()> {
    let app = http::router_with_state(state);
    let listener = TcpListener::bind(bind).await?;
    info!(address = %listener.local_addr()?, "http listener bound");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
}

/// Build application state, connecting optional dependencies before the listener.
///
/// Without `MELODEE_DATABASE_URL` the service is liveness-only. With it, the
/// secured native API is enabled over that database and every mounted active or
/// locked volume whose identity marker verifies. A configured but unreachable
/// database is a startup failure; an unmounted volume only makes its assets
/// unavailable and never causes a local fallback.
async fn build_state(settings: &Settings) -> Result<AppState, &'static str> {
    let build = BuildInfo::current();
    let Some(database) = settings.database() else {
        return Ok(AppState::with_build(build));
    };
    let db = Database::connect(database.expose())
        .await
        .map_err(|error| error.reason_code())?;
    let volumes = http::api::load_volumes(db.pool())
        .await
        .map_err(|error| error.reason_code())?;
    let mut api = NativeApi::new(db.pool().clone(), volumes);
    if let Some(smtp) = settings.smtp() {
        let delivery = melodee_api::mail::build_delivery(smtp).map_err(|error| {
            error!(
                reason = error.reason_code(),
                "SMTP configuration is invalid"
            );
            error.reason_code()
        })?;
        api = api.with_magic_link_delivery(delivery);
        info!(smtp_host = %smtp.host, smtp_tls = ?smtp.tls, "authentication mail enabled");
    }
    if let Some(google) = settings.google() {
        api = api.with_google(google.clone());
        info!(google_issuer = %google.issuer, "Google identity enabled");
    }
    if let Some(webauthn) = settings.webauthn() {
        api = api.with_webauthn(webauthn);
        info!(rp_id = %webauthn.rp_id, origin = %webauthn.origin, "WebAuthn enabled");
    }
    api = api.with_provider_artwork_hosts(settings.artwork_provider_hosts());
    api = api.with_device_client_id(settings.device_client_id());
    api = api.with_public_base_url(settings.public_base_url());
    api = api.with_browser_return_url(settings.auth_browser_return_url());
    if let Some(test) = settings.test_credential() {
        let now = melodee_domain::reporting::Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let account = melodee_api::auth::automation::seed_test_credential(
            db.pool(),
            &test.account,
            &test.token,
            &test.scopes,
            now,
        )
        .await
        .map_err(|error| {
            error!(
                reason = error.reason_code(),
                "test credential provisioning failed"
            );
            error.reason_code()
        })?;
        info!(
            account = %account.public_id().to_hyphenated(),
            scopes = ?test.scopes,
            "disposable CLI test credential provisioned"
        );
    }
    Ok(AppState::with_api(build, Arc::new(api)))
}

/// Resolve when the process is asked to stop.
async fn shutdown_signal() {
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(err) => {
                error!(error = %err, "cannot register SIGTERM handler");
                // Never resolve: losing the handler must not end the process.
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        result = tokio::signal::ctrl_c() => {
            if let Err(err) = result {
                error!(error = %err, "cannot listen for interrupt signal");
            }
            info!("interrupt received; shutting down");
        }
        () = terminate => {
            info!("termination signal received; shutting down");
        }
    }
}
