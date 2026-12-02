# syntax=docker/dockerfile:1.7
FROM node:22.23.1-alpine AS build
WORKDIR /app
# Public Google OAuth client id used only for the explicit identity-link flow.
# This is not a client secret; omit it to disable browser Google linking.
ARG VITE_GOOGLE_CLIENT_ID=""
ARG SOURCE_REVISION="development"
ENV VITE_GOOGLE_CLIENT_ID=$VITE_GOOGLE_CLIENT_ID
ENV SOURCE_REVISION=$SOURCE_REVISION
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM nginx:1.29-alpine
ARG APP_VERSION="2026.11.0-rc.0"
ARG SOURCE_REVISION="development"
ARG API_CONTRACT=">=1.0.0 <2.0.0"
LABEL org.opencontainers.image.title="Melodee Auth UI" \
      org.opencontainers.image.description="Same-origin Melodee sign-in, consent and account security UI" \
      org.opencontainers.image.version=$APP_VERSION \
      org.opencontainers.image.revision=$SOURCE_REVISION \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.source="https://github.com/melodee-project/melodee/tree/main/auth-ui" \
      io.melodee.api-contract=$API_CONTRACT \
      io.melodee.release-status="release-candidate"
ENV MELODEE_API_UPSTREAM=melodee-api:8080
ENV MELODEE_UI_PORT=8443
COPY deploy/nginx/default.conf.template /etc/nginx/templates/default.conf.template
COPY deploy/nginx/security-headers.conf /etc/nginx/snippets/security-headers.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 8443
# TLS material is mounted by the operator; the image contains no key.
