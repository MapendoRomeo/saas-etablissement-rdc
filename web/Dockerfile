# syntax=docker/dockerfile:1
# Image web Next.js en mode production (architecture § 16.2, EN-01-03).
# Contexte de build : web/ ; cible : runner. Utilisateur non root (UID 10001).

FROM node:25-alpine AS deps
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci

FROM node:25-alpine AS builder
WORKDIR /app
ARG APP_VERSION=0.1.0
ARG GIT_SHA=local
ENV NEXT_PUBLIC_APP_VERSION=${APP_VERSION}
ENV NEXT_PUBLIC_GIT_SHA=${GIT_SHA}
ENV NEXT_TELEMETRY_DISABLED=1
COPY --from=deps /app/node_modules ./node_modules
COPY . .
RUN npm run build

FROM node:25-alpine AS runner
WORKDIR /app
ENV NODE_ENV=production
ENV NEXT_TELEMETRY_DISABLED=1
ENV PORT=3000
ENV HOSTNAME=0.0.0.0
# Correctifs Alpine au build + suppression des outils de build inutiles à
# l'exécution (npm/corepack/yarn), qui embarquent des dépendances tierces non
# nécessaires au serveur Next.js standalone (scan Trivy bloquant, EN-01-05).
RUN apk update \
    && apk upgrade --no-cache \
    && addgroup -S -g 10001 appgroup \
    && adduser -S -u 10001 -G appgroup appuser \
    && rm -rf /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/corepack \
        /opt/yarn-v1.22.22 /usr/local/bin/npm /usr/local/bin/npx \
        /usr/local/bin/corepack /usr/local/bin/yarn /usr/local/bin/yarnpkg
COPY --from=builder --chown=appuser:appgroup /app/.next/standalone ./
COPY --from=builder --chown=appuser:appgroup /app/.next/static ./.next/static
USER 10001:10001
EXPOSE 3000
CMD ["node", "server.js"]
