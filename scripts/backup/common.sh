#!/usr/bin/env bash
# Fonctions communes aux scripts de sauvegarde/restauration (EN-01-06).
# Sourcé par les scripts du dossier — ne pas exécuter directement.

backup_die() {
    printf 'ERREUR: %s\n' "$*" >&2
    exit 1
}

backup_log() {
    printf '%s\n' "$*"
}

require_cmd() {
    command -v "$1" >/dev/null 2>&1 || backup_die "commande requise introuvable : $1"
}

# Horodatage UTC surchargeable (BACKUP_TIMESTAMP) pour des chemins déterministes
# en CI ou lors d'un exercice de restauration.
timestamp_utc() {
    if [ -n "${BACKUP_TIMESTAMP:-}" ]; then
        printf '%s' "${BACKUP_TIMESTAMP}"
    else
        date -u +%Y%m%dT%H%M%SZ
    fi
}

require_encryption_key() {
    [ -n "${BACKUP_ENCRYPTION_KEY:-}" ] \
        || backup_die "BACKUP_ENCRYPTION_KEY requis : les sauvegardes logiques doivent être chiffrées (architecture § 8.6)."
}

sha256_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        backup_die "sha256sum/shasum requis pour l'empreinte SHA-256"
    fi
}

# Chiffrement symétrique AES-256-CBC + PBKDF2 (200 000 itérations).
# La clé est lue depuis l'environnement (BACKUP_ENCRYPTION_KEY), jamais en argument.
encrypt_file() {
    local input="$1" output="$2"
    require_cmd openssl
    require_encryption_key
    openssl enc -aes-256-cbc -salt -pbkdf2 -iter 200000 \
        -in "$input" -out "$output" -pass env:BACKUP_ENCRYPTION_KEY
}

decrypt_file() {
    local input="$1" output="$2"
    require_cmd openssl
    require_encryption_key
    openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 \
        -in "$input" -out "$output" -pass env:BACKUP_ENCRYPTION_KEY
}

endpoint_args() {
    if [ -n "${S3_ENDPOINT_URL:-}" ]; then
        printf '%s\0%s\0' --endpoint-url "$S3_ENDPOINT_URL"
    fi
}
