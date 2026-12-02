# syntax=docker/dockerfile:1
# Reproducible, non-root API image. Build the Auth UI and Admin UI separately and
# deploy them behind the same origin; this image serves only the headless API.
FROM rust:1.100-bookworm AS build
ARG VERSION=1.0.1
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml VERSION ./
COPY crates ./crates
COPY src ./src
COPY migrations ./migrations
COPY openapi ./openapi
RUN test "$(cat VERSION)" = "${VERSION}" \
 && cargo build --release --locked --bin melodee-api

FROM debian:bookworm-slim AS runtime
# Release metadata is derived from VERSION and the release tag by the release
# workflow. The default keeps a local build working; the `version` precheck
# rejects a Dockerfile default that drifts from VERSION.
ARG VERSION=1.0.1
ARG VCS_REF=unknown
LABEL org.opencontainers.image.title="melodee-api" \
      org.opencontainers.image.description="Headless Melodee Canonical Music Architecture API" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${VCS_REF}" \
      org.opencontainers.image.source="https://github.com/melodee-project/melodee/tree/main/api"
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
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8080/readyz >/dev/null || exit 1
ENTRYPOINT ["/usr/local/bin/melodee-api"]
CMD ["serve"]
