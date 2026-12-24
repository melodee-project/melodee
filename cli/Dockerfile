# syntax=docker/dockerfile:1.7
# CLI image. The CLI is an on-demand API client: no daemon, no server ports and
# no bundled browser. Configuration and any issued token live in the mounted
# workspace (HOME), never in the image.
# rust:1.100-bookworm index (linux/amd64, linux/arm64) resolved 2026-12-02
FROM rust:1.100-bookworm@sha256:49b7b30d7c9511319995d1d5f6ad7a1859588064d6d8cb67dac487c548d71d86 AS build
ARG VERSION=2026.12.13
WORKDIR /src
COPY --from=melodee-metadata . /shared/melodee-metadata
COPY Cargo.toml Cargo.lock rust-toolchain.toml VERSION ./
COPY src ./src
RUN test "$(cat VERSION)" = "${VERSION}" \
 && cargo build --locked --release --bin melodee

# debian:bookworm-slim index (linux/amd64, linux/arm64) resolved 2026-12-02
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
ARG VERSION=2026.12.13
# Build provenance: a candidate/release build uses
# `scripts/provenance.py build --candidate`; a direct `docker build` keeps the
# explicit "unrecorded" markers so it cannot be mistaken for a recorded build.
ARG SOURCE_REVISION=unrecorded
ARG SOURCE_DIRTY=unrecorded
ARG SOURCE_SHA256=unrecorded
ARG VCS_REF=${SOURCE_REVISION}
LABEL org.opencontainers.image.title="melodee-cli" \
      org.opencontainers.image.description="Melodee command-line interface (API-only)" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${VCS_REF}" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.source="https://github.com/melodee-project/melodee/tree/main/cli" \
      io.melodee.source.revision="${SOURCE_REVISION}" \
      io.melodee.source.dirty="${SOURCE_DIRTY}" \
      io.melodee.source.sha256="${SOURCE_SHA256}"
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && groupadd --system melodee \
 && useradd --system --gid melodee --home-dir /workspace --shell /usr/sbin/nologin melodee \
 && mkdir -p /workspace \
 && chown -R melodee:melodee /workspace
COPY --from=build /src/target/release/melodee /usr/local/bin/melodee
USER melodee
ENV HOME=/workspace \
    XDG_CONFIG_HOME=/workspace/.config \
    XDG_STATE_HOME=/workspace/.state
WORKDIR /workspace
ENTRYPOINT ["/usr/local/bin/melodee"]
CMD ["--help"]
