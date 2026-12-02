# syntax=docker/dockerfile:1.7
# Same-origin Admin UI image. TLS, /api routing and /auth are provided by the
# system edge; this image serves only the /admin/ application on internal HTTP.
FROM node:22.23.1-alpine AS build
WORKDIR /app

# Public, build-time configuration only. Never pass secrets to Vite.
ARG VITE_BASE_PATH="/admin/"
ARG SOURCE_REVISION="development"
ARG VITE_ENVIRONMENT_LABEL=""
ENV VITE_BASE_PATH=$VITE_BASE_PATH
ENV SOURCE_REVISION=$SOURCE_REVISION
ENV VITE_ENVIRONMENT_LABEL=$VITE_ENVIRONMENT_LABEL

COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM nginx:1.29-alpine
ARG APP_VERSION="2026.11.0-rc.0"
ARG SOURCE_REVISION="development"
ARG API_CONTRACT=">=1.0.0 <2.0.0"
LABEL org.opencontainers.image.title="Melodee Admin UI" \
      org.opencontainers.image.description="Melodee catalog operations and administration UI" \
      org.opencontainers.image.version=$APP_VERSION \
      org.opencontainers.image.revision=$SOURCE_REVISION \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.source="https://github.com/melodee-project/melodee/tree/main/admin-ui" \
      io.melodee.api-contract=$API_CONTRACT \
      io.melodee.release-status="release-candidate"
ENV MELODEE_UI_PORT=8080
# The build uses base /admin/, so the document root holds an `admin/` directory.
COPY --from=build /app/dist /usr/share/nginx/html/admin
# Static files must be world-readable for the unprivileged nginx worker.
RUN chmod -R a+rX /usr/share/nginx/html/admin
COPY deploy/nginx/default.conf.template /etc/nginx/templates/default.conf.template
COPY deploy/nginx/security-headers.conf /etc/nginx/snippets/security-headers.conf
EXPOSE 8080
