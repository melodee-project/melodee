# syntax=docker/dockerfile:1.7
# node:22.23.1-alpine index (linux/amd64, linux/arm64) resolved 2026-12-02
FROM node:22.23.1-alpine@sha256:16e22a550f3863206a3f701448c45f7912c6896a62de43add43bb9c86130c3e2 AS build
WORKDIR /app
# Public Google OAuth client id used only for the explicit identity-link flow.
# This is not a client secret; omit it to disable browser Google linking.
ARG VITE_GOOGLE_CLIENT_ID=""
ARG SOURCE_REVISION="unrecorded"
ENV VITE_GOOGLE_CLIENT_ID=$VITE_GOOGLE_CLIENT_ID
ENV SOURCE_REVISION=$SOURCE_REVISION
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

# nginx:1.29-alpine index (linux/amd64, linux/arm64) resolved 2026-12-02
FROM nginx:1.29-alpine@sha256:5616878291a2eed594aee8db4dade5878cf7edcb475e59193904b198d9b830de
ARG APP_VERSION="2026.11.0-rc.0"
ARG SOURCE_REVISION="unrecorded"
ARG API_CONTRACT=">=1.0.0 <2.0.0"
# Build provenance. Candidate/release builds run through
# `scripts/provenance.py build --candidate`, which records the exact source
# revision, dirty flag and tracked-source digest. A bare `docker build` keeps
# the "unrecorded" defaults so the verifier rejects it rather than trusting a
# hand-set revision label.
ARG SOURCE_DIRTY="unrecorded"
ARG SOURCE_SHA256="unrecorded"
LABEL org.opencontainers.image.title="Melodee Auth UI" \
      org.opencontainers.image.description="Same-origin Melodee sign-in, consent and account security UI" \
      org.opencontainers.image.version=$APP_VERSION \
      org.opencontainers.image.revision=$SOURCE_REVISION \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.source="https://github.com/melodee-project/melodee/tree/main/auth-ui" \
      io.melodee.api-contract=$API_CONTRACT \
      io.melodee.release-status="release-candidate" \
      io.melodee.source.revision="$SOURCE_REVISION" \
      io.melodee.source.dirty="$SOURCE_DIRTY" \
      io.melodee.source.sha256="$SOURCE_SHA256"
ENV MELODEE_API_UPSTREAM=melodee-api:8080
ENV MELODEE_UI_PORT=8443
COPY deploy/nginx/default.conf.template /etc/nginx/templates/default.conf.template
COPY deploy/nginx/security-headers.conf /etc/nginx/snippets/security-headers.conf
COPY --from=build /app/dist /usr/share/nginx/html
# The static listener runs unprivileged. Root-owned writable paths would force
# the image to run as root, so hand nginx only the paths it must write: the
# generated config, the pid/temp cache and the served document root.
RUN chmod -R a+rX /usr/share/nginx/html \
 && chown -R nginx:nginx /usr/share/nginx/html /var/cache/nginx /run /etc/nginx/conf.d
USER nginx
EXPOSE 8443
# TLS material is mounted by the operator; the image contains no key.
