# syntax=docker/dockerfile:1
# CLI image. The CLI is an on-demand API client: no daemon, no server ports and
# no bundled browser. Configuration and any issued token live in the mounted
# workspace (HOME), never in the image.
FROM rust:1.100-bookworm AS build
ARG VERSION=2026.11.0-rc.1
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml VERSION ./
COPY src ./src
RUN test "$(cat VERSION)" = "${VERSION}" \
 && cargo build --locked --release --bin melodee

FROM debian:bookworm-slim
ARG VERSION=2026.11.0-rc.1
ARG VCS_REF=unknown
LABEL org.opencontainers.image.title="melodee-cli" \
      org.opencontainers.image.description="Melodee command-line interface (API-only)" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${VCS_REF}" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.source="https://github.com/melodee-project/melodee/tree/main/cli"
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
