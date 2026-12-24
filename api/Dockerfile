# syntax=docker/dockerfile:1.7
# Reproducible, non-root API image. Build the Auth UI and Admin UI separately and
# deploy them behind the same origin; this image serves only the headless API.
# Base images are pinned to a multi-arch index digest; the tag stays readable and
# the digest makes the build input immutable. Update with
# `python3 scripts/base-images.py --write` (reviewed dependency change), then
# rerun the component gates.
# rust:1.100-bookworm index (linux/amd64, linux/arm64) resolved 2026-12-02
FROM rust:1.100-bookworm@sha256:49b7b30d7c9511319995d1d5f6ad7a1859588064d6d8cb67dac487c548d71d86 AS build
ARG VERSION=1.19.0
WORKDIR /src
COPY --from=melodee-metadata . /shared/melodee-metadata
COPY Cargo.toml Cargo.lock rust-toolchain.toml VERSION ./
COPY crates ./crates
COPY src ./src
COPY assets ./assets
COPY migrations ./migrations
COPY openapi ./openapi
RUN test "$(cat VERSION)" = "${VERSION}" \
 && cargo build --release --locked --bin melodee-api

# debian:bookworm-slim index (linux/amd64, linux/arm64) resolved 2026-12-02
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS runtime
# Release metadata is derived from VERSION and the release tag by the release
# workflow. The default keeps a local build working; the `version` precheck
# rejects a Dockerfile default that drifts from VERSION.
ARG VERSION=1.19.0
# Build provenance. A candidate/release build goes through
# `scripts/provenance.py build --candidate`, which records the exact source
# revision, dirty flag and tracked-source digest in these labels and in the
# build manifest. A direct `docker build` leaves the "unrecorded" defaults so
# the manifest verifier can reject it instead of silently describing HEAD.
ARG SOURCE_REVISION=unrecorded
ARG SOURCE_DIRTY=unrecorded
ARG SOURCE_SHA256=unrecorded
ARG VCS_REF=${SOURCE_REVISION}
LABEL org.opencontainers.image.title="melodee-api" \
      org.opencontainers.image.description="Headless Melodee Canonical Music Architecture API" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${VCS_REF}" \
      org.opencontainers.image.source="https://github.com/melodee-project/melodee/tree/main/api" \
      io.melodee.source.revision="${SOURCE_REVISION}" \
      io.melodee.source.dirty="${SOURCE_DIRTY}" \
      io.melodee.source.sha256="${SOURCE_SHA256}"
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      ca-certificates curl ffmpeg libchromaprint-tools \
 && rm -rf /var/lib/apt/lists/* \
 && groupadd --system melodee \
 && useradd --system --gid melodee --home-dir /var/lib/melodee \
      --shell /usr/sbin/nologin melodee \
 && mkdir -p /var/lib/melodee /usr/share/melodee \
 && chown -R melodee:melodee /var/lib/melodee
COPY --from=build /src/target/release/melodee-api /usr/local/bin/melodee-api
COPY --from=build /src/openapi /usr/share/melodee/openapi
USER melodee
ENV MELODEE_HTTP_BIND=0.0.0.0:8080 \
    RUST_LOG=info
EXPOSE 8080
# Process liveness only. Dependency/storage readiness is `/readyz` and is
# reported by the API, metrics and Compose health output; it must never turn a
# dependency outage into a container restart loop or hide diagnostics.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8080/healthz >/dev/null || exit 1
ENTRYPOINT ["/usr/local/bin/melodee-api"]
CMD ["serve"]
