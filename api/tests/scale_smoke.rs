//! Bounded in-process concurrency smoke suite.
//!
//! **Not** a scale qualification. It checks only that the router answers a fixed
//! number of concurrent in-process requests without panics, error statuses or
//! unbounded behaviour, so an accidental blocking call in the request path is
//! noticeable. The representative 40,000-Track and 600,000-Track measurements of
//! requirement ENG-03 / gate V20 are separate later work.
//!
//! Bounds: 2,000 requests at concurrency 8, no sockets, no sleeps, no I/O. That
//! keeps the suite short enough to run per change while still exercising task
//! scheduling across a multi-threaded runtime.
//!
//! Run with `make test-scale`. Excluded from `make test`.

use std::time::Instant;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use melodee_api::http::router;
use tower::ServiceExt;

const REQUESTS: usize = 2_000;
const CONCURRENCY: usize = 8;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn liveness_survives_bounded_concurrent_load() {
    let app = router();
    let per_worker = REQUESTS / CONCURRENCY;
    let started = Instant::now();

    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..CONCURRENCY {
        let app = app.clone();
        workers.spawn(async move {
            for _ in 0..per_worker {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .uri("/healthz")
                            .body(Body::empty())
                            .expect("request must build"),
                    )
                    .await
                    .expect("router must not fail");

                assert_eq!(response.status(), StatusCode::OK);

                let body = to_bytes(response.into_body(), 8 * 1024)
                    .await
                    .expect("body must be readable");
                assert!(!body.is_empty(), "liveness body must not be empty");
            }
        });
    }

    let mut completed = 0_usize;
    while let Some(result) = workers.join_next().await {
        result.expect("worker must not panic");
        completed += per_worker;
    }

    let elapsed = started.elapsed();
    assert_eq!(completed, REQUESTS);
    // Printed for the packet record; `make test-scale` runs without capture.
    println!(
        "scale smoke: {completed} requests at concurrency {CONCURRENCY} in {elapsed:?} ({:.0} req/s)",
        f64::from(u32::try_from(completed).expect("count fits u32")) / elapsed.as_secs_f64()
    );
}
