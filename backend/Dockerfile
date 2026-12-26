# syntax=docker/dockerfile:1
# Images api et worker (architecture § 16.2, EN-01-03).
# Contexte de build : backend/ ; cibles : api, worker.
# Utilisateur non root (UID 10001) — exigence EN-01-05.

FROM rust:1.100-bookworm AS builder
WORKDIR /src

# SHA Git embarqué dans le binaire (repli de GET /version).
ARG GIT_SHA=unknown
ENV GIT_SHA=${GIT_SHA}

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations

RUN cargo build --release --locked -p api --bin api \
    && cargo build --release --locked -p worker --bin migrate --bin worker --bin compte-plateforme

FROM debian:bookworm-slim AS runtime-base
# Mise à jour des paquets de base au build : les correctifs de sécurité Debian
# publiés après l'image de base sont inclus (scan Trivy bloquant en CI, EN-01-05).
RUN apt-get update \
    && apt-get upgrade -y --no-install-recommends \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 appgroup \
    && useradd --system --uid 10001 --gid appgroup --no-create-home --home-dir /app appuser \
    && mkdir -p /app \
    && chown appuser:appgroup /app
USER 10001:10001
WORKDIR /app

FROM runtime-base AS api
COPY --from=builder /src/target/release/api /usr/local/bin/api
ENV API_BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
CMD ["/usr/local/bin/api"]

FROM runtime-base AS worker
COPY --from=builder /src/target/release/worker /usr/local/bin/worker
COPY --from=builder /src/target/release/migrate /usr/local/bin/migrate
COPY --from=builder /src/target/release/compte-plateforme /usr/local/bin/compte-plateforme
# Les tâches ponctuelles (migrations, premier compte de la plateforme) surchargent
# la commande par ["/usr/local/bin/migrate"] ou ["/usr/local/bin/compte-plateforme", …].
CMD ["/usr/local/bin/worker"]
