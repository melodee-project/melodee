# Bounded soak regression

**Scope:** ordinary-gate regression, not S6 endurance qualification.

`tests/soak.rs` repeats, without sleeps:

* 200 durable session issue/authenticate/revoke cycles;
* 200 job enqueue/claim/complete cycles;
* 50 catalog/storage/job report queries.

It fails on any operation error/panic and asserts a generous 60 s bound. On the
reference host the suite completes in about 0.8 s (gate total is dominated by the
ingestion suite). It runs against a disposable PostgreSQL database and is
configured in `scripts/do-prechecks.py` and the CI database job.

This does not prove a 24-hour endurance run, resource-leak freedom, long-lived
connection churn, media/NFS soak, or production load. Those remain S6 work. It
does give the ordinary gate a deterministic churn regression instead of a planned
skip.
