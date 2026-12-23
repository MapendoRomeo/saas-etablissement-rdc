//! Suite d'isolation croisée des infrastructures — cache Redis, stockage
//! objet S3-compatible et file de jobs (US-04-04, architecture § 6.4 et
//! § 6.6, PRD § 10).
//!
//! Chaque vecteur exerce les clients réels branchés par US-04-04 :
//!
//! - `cache` : clés préfixées `t:{tenant_id}:…` avec TTL réellement posé dans
//!   Redis ; une clé logique écrite par le tenant A n'est jamais lue par le
//!   tenant B ;
//! - `stockage` : objets rangés sous `tenants/{tenant_id}/…` dans un bucket
//!   privé, déposés et servis uniquement par URL présignée SigV4 de courte
//!   durée ; un accès non signé ou altéré est refusé (`403`), une URL du
//!   tenant A ne donne jamais accès à l'objet du tenant B ;
//! - `job` : payload sans tenant ou au tenant invalide rejeté, tenant archivé
//!   ou inconnu rejeté avant toute lecture, contexte d'exécution sous RLS
//!   cloisonné, file Redis `t:{tenant_id}:jobs:{file}` isolée et payload au
//!   tenant forgé rejeté.
//!
//! Le rapport d'exécution est écrit dans le répertoire désigné par
//! `ISOLATION_REPORT_DIR` (artefact CI `isolation-report`) lorsqu'il est défini.
//!
//! Exécuté par la CI avec des services PostgreSQL, Redis et MinIO éphémères ;
//! localement, avec `docker compose up` et les variables `DATABASE_URL`,
//! `REDIS_URL` et `S3_*` :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored` afin que
//! `cargo test --workspace` reste utilisable sans infrastructure démarrée.

use std::path::Path;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use kernel::{TenantId, UserId};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tenant_db::cache::TenantCache;
use tenant_db::jobs::{
    JobError, TenantJob, TenantQueue, ouvrir_contexte_job, verifier_tenant_actif,
};
use tenant_db::storage::{StorageConfig, TenantStorage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

const APP_ROLE: &str = "app_rw";
/// Mot de passe éphémère du rôle applicatif pour les tests (jamais utilisé hors
/// base de test/CI par défaut).
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

/// Écrit un rapport d'exécution si `ISOLATION_REPORT_DIR` est défini.
fn ecrire_rapport(nom_fichier: &str, contenu: &str) {
    let Ok(dir) = std::env::var("ISOLATION_REPORT_DIR") else {
        return;
    };
    let dir = dir.trim();
    if dir.is_empty() {
        return;
    }
    let chemin = Path::new(dir).join(nom_fichier);
    let resultat = chemin
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&chemin, contenu));
    if let Err(err) = resultat {
        eprintln!(
            "avertissement : rapport d'isolation non écrit dans {} : {err}",
            chemin.display()
        );
    }
}

/// Envoie une requête HTTP/1.1 brute sur le flux TCP de `hote` et retourne le
/// code de statut et le corps décodé.
async fn requete_http(hote: &str, requete: &[u8]) -> anyhow::Result<(u16, Vec<u8>)> {
    let mut flux = tokio::net::TcpStream::connect(hote)
        .await
        .with_context(|| format!("connexion HTTP vers {hote} impossible"))?;
    flux.write_all(requete).await?;
    flux.flush().await?;
    let mut reponse = Vec::new();
    flux.read_to_end(&mut reponse)
        .await
        .context("lecture de la réponse HTTP")?;
    let separateur = reponse
        .windows(4)
        .position(|fenetre| fenetre == b"\r\n\r\n")
        .context("réponse HTTP sans fin d'en-têtes")?;
    let entetes = String::from_utf8_lossy(&reponse[..separateur]).into_owned();
    let statut = entetes
        .lines()
        .next()
        .and_then(|ligne| ligne.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .with_context(|| {
            format!(
                "statut HTTP illisible : {}",
                entetes.lines().next().unwrap_or("")
            )
        })?;
    let corps = decoder_corps(&entetes, reponse[separateur + 4..].to_vec());
    Ok((statut, corps))
}

/// Décode un corps `Transfer-Encoding: chunked` s'il y a lieu.
fn decoder_corps(entetes: &str, corps: Vec<u8>) -> Vec<u8> {
    if !entetes
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        return corps;
    }
    let mut decode = Vec::new();
    let mut reste = corps.as_slice();
    while let Some(fin_ligne) = reste.windows(2).position(|fenetre| fenetre == b"\r\n") {
        let taille_texte = String::from_utf8_lossy(&reste[..fin_ligne]);
        let taille = usize::from_str_radix(taille_texte.split(';').next().unwrap_or("").trim(), 16)
            .unwrap_or(0);
        reste = &reste[fin_ligne + 2..];
        if taille == 0 || reste.len() < taille {
            if taille > 0 && taille <= reste.len() {
                decode.extend_from_slice(&reste[..taille]);
            }
            break;
        }
        decode.extend_from_slice(&reste[..taille]);
        reste = &reste[taille..];
        if reste.starts_with(b"\r\n") {
            reste = &reste[2..];
        }
    }
    decode
}

fn requete_put(hote: &str, cible: &str, corps: &[u8]) -> Vec<u8> {
    let mut requete = format!(
        "PUT {cible} HTTP/1.1\r\nHost: {hote}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        corps.len()
    )
    .into_bytes();
    requete.extend_from_slice(corps);
    requete
}

fn requete_get(hote: &str, cible: &str) -> Vec<u8> {
    format!("GET {cible} HTTP/1.1\r\nHost: {hote}\r\nConnection: close\r\n\r\n").into_bytes()
}

/// Extrait la cible (chemin + requête) d'une URL présignée.
fn cible_url<'a>(url: &'a str, endpoint: &str) -> anyhow::Result<&'a str> {
    url.strip_prefix(endpoint)
        .with_context(|| format!("URL présignée hors de l'endpoint {endpoint}"))
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL), Redis (REDIS_URL) et MinIO (S3_*) — exécuté en CI ou avec --include-ignored"]
async fn la_suite_d_isolation_des_infrastructures_isole_cache_stockage_et_jobs()
-> anyhow::Result<()> {
    let redis_url =
        std::env::var("REDIS_URL").context("REDIS_URL doit être défini pour le test Redis")?;
    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini pour le test PostgreSQL")?;
    let storage_config = StorageConfig::depuis_env()
        .context("variables S3_ENDPOINT, S3_REGION, S3_BUCKET, S3_ACCESS_KEY_ID et S3_SECRET_ACCESS_KEY requises")?;

    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let tenant_c = TenantId::new();

    let mut preuves: Vec<(&str, &'static str, String)> = Vec::new();

    // 1. `cache` : clés préfixées avec TTL réellement posé dans Redis et
    //    cloisonnées par tenant.
    let cache = TenantCache::depuis_url(&redis_url).context("client Redis du cache")?;
    let cle_logique = format!("isolation:{}", Uuid::now_v7().simple());
    cache
        .set(tenant_a, &cle_logique, b"valeur-tenant-a", 120)
        .await
        .context("écriture cache tenant A")?;
    let ttl = cache
        .ttl(tenant_a, &cle_logique)
        .await
        .context("TTL cache tenant A")?;
    assert!(
        (1..=120).contains(&ttl),
        "le TTL Redis doit être posé (constaté : {ttl} s)"
    );
    assert_eq!(
        cache
            .get(tenant_a, &cle_logique)
            .await
            .context("lecture cache tenant A")?
            .as_deref(),
        Some(&b"valeur-tenant-a"[..])
    );
    assert_eq!(
        cache
            .get(tenant_b, &cle_logique)
            .await
            .context("lecture cache tenant B")?,
        None,
        "le tenant B ne doit jamais lire la valeur de cache du tenant A"
    );
    assert!(
        cache
            .invalider(tenant_a, &[cle_logique.as_str()])
            .await
            .context("invalidation cache tenant A")?
            >= 1
    );
    assert_eq!(
        cache
            .get(tenant_a, &cle_logique)
            .await
            .context("lecture après invalidation")?,
        None
    );
    preuves.push((
        "cache",
        "tenant_db::cache::TenantCache",
        format!(
            "clés Redis préfixées t:{{tenant_id}}:… avec TTL réellement posé ({ttl} s constatés) ; valeur du tenant A jamais lue par le tenant B ; invalidation explicite effective"
        ),
    ));

    // 2. `stockage` : bucket privé, préfixe `tenants/{tenant_id}/` et URLs
    //    présignées SigV4 de courte durée.
    let stockage = TenantStorage::new(storage_config.clone());
    let endpoint = storage_config.endpoint().to_string();
    let hote = storage_config.host().to_string();
    let maintenant = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("horloge système antérieure à l'époque Unix")?
        .as_secs();
    let chemin_relatif = format!("isolation/{}.txt", Uuid::now_v7().simple());
    let contenu_a = format!("secret-tenant-a-{}", Uuid::now_v7().simple()).into_bytes();
    let contenu_b = format!("secret-tenant-b-{}", Uuid::now_v7().simple()).into_bytes();

    let url_put_a = stockage
        .presign_put(tenant_a, &chemin_relatif, 120, maintenant)
        .context("URL PUT tenant A")?;
    assert!(url_put_a.starts_with(&format!(
        "{endpoint}/{}/tenants/{tenant_a}/",
        storage_config.bucket()
    )));
    let (statut, corps) = requete_http(
        &hote,
        &requete_put(&hote, cible_url(&url_put_a, &endpoint)?, &contenu_a),
    )
    .await
    .context("dépôt PUT tenant A")?;
    assert_eq!(
        statut,
        200,
        "le dépôt présigné du tenant A doit réussir : {}",
        String::from_utf8_lossy(&corps)
    );

    let url_get_a = stockage
        .presign_get(tenant_a, &chemin_relatif, 120, maintenant)
        .context("URL GET tenant A")?;
    let (statut, corps) = requete_http(
        &hote,
        &requete_get(&hote, cible_url(&url_get_a, &endpoint)?),
    )
    .await
    .context("lecture GET tenant A")?;
    assert_eq!(statut, 200, "la lecture présignée du tenant A doit réussir");
    assert_eq!(
        corps, contenu_a,
        "l'objet servi au tenant A doit être celui déposé"
    );

    // Le tenant B ne peut ni lire l'objet de A, ni le déposer sous le même
    // chemin relatif sans rester dans son propre préfixe.
    let url_get_b = stockage
        .presign_get(tenant_b, &chemin_relatif, 120, maintenant)
        .context("URL GET tenant B")?;
    assert!(url_get_b.starts_with(&format!(
        "{endpoint}/{}/tenants/{tenant_b}/",
        storage_config.bucket()
    )));
    assert!(!url_get_b.contains(&tenant_a.to_string()));
    let (statut, _) = requete_http(
        &hote,
        &requete_get(&hote, cible_url(&url_get_b, &endpoint)?),
    )
    .await
    .context("lecture GET tenant B avant dépôt")?;
    assert!(
        statut == 404 || statut == 403,
        "un objet absent du préfixe B doit échouer (constaté : {statut})"
    );

    // Accès direct non signé → refusé par le bucket privé.
    let chemin_objet_a = format!(
        "/{}/tenants/{tenant_a}/{chemin_relatif}",
        storage_config.bucket()
    );
    let (statut, _) = requete_http(&hote, &requete_get(&hote, &chemin_objet_a))
        .await
        .context("accès non signé au bucket")?;
    assert_eq!(
        statut, 403,
        "un accès non signé au bucket privé doit être refusé"
    );

    // URL altérée (chemin d'un autre tenant, signature inchangée) → refusée.
    let url_get_a_alteree = url_get_a.replace(
        &format!("/tenants/{tenant_a}/"),
        &format!("/tenants/{tenant_b}/"),
    );
    assert_ne!(url_get_a_alteree, url_get_a);
    let (statut, _) = requete_http(
        &hote,
        &requete_get(&hote, cible_url(&url_get_a_alteree, &endpoint)?),
    )
    .await
    .context("lecture d'une URL altérée")?;
    assert_eq!(
        statut, 403,
        "une URL présignée altérée doit être refusée (signature invalide)"
    );

    // Dépôt du tenant B sous le même chemin relatif : les deux préfixes sont
    // disjoints et l'objet de A reste intact.
    let url_put_b = stockage
        .presign_put(tenant_b, &chemin_relatif, 120, maintenant)
        .context("URL PUT tenant B")?;
    let (statut, _) = requete_http(
        &hote,
        &requete_put(&hote, cible_url(&url_put_b, &endpoint)?, &contenu_b),
    )
    .await
    .context("dépôt PUT tenant B")?;
    assert_eq!(statut, 200, "le dépôt présigné du tenant B doit réussir");
    let (statut, corps) = requete_http(
        &hote,
        &requete_get(&hote, cible_url(&url_get_a, &endpoint)?),
    )
    .await
    .context("relecture GET tenant A")?;
    assert_eq!(statut, 200);
    assert_eq!(
        corps, contenu_a,
        "le dépôt du tenant B sous le même chemin relatif ne doit pas modifier l'objet du tenant A"
    );
    let (statut, corps) = requete_http(
        &hote,
        &requete_get(&hote, cible_url(&url_get_b, &endpoint)?),
    )
    .await
    .context("relecture GET tenant B")?;
    assert_eq!(statut, 200);
    assert_eq!(corps, contenu_b);
    preuves.push((
        "stockage",
        "tenant_db::storage::TenantStorage",
        "objets rangés sous tenants/{tenant_id}/… dans un bucket privé ; accès non signé 403, URL altérée 403, objet A du tenant A lisible par A seul (B 404/403), dépôt B sous même chemin sans effet sur A"
            .to_string(),
    ));

    // 3. `job` : file Redis cloisonnée + vérification du tenant en base avant
    //    toute lecture.
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .context("connexion PostgreSQL (rôle admin) impossible")?;
    sqlx::migrate!("../../migrations")
        .run(&admin)
        .await
        .context("application des migrations")?;
    sqlx::query("ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_test_password'")
        .execute(&admin)
        .await
        .context("provisionnement du mot de passe de test de app_rw")?;
    let options = PgConnectOptions::from_str(&database_url)
        .context("DATABASE_URL invalide")?
        .username(APP_ROLE)
        .password(APP_ROLE_TEST_PASSWORD);
    let app = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .context("connexion PostgreSQL avec le rôle applicatif app_rw impossible")?;

    let user_a = UserId::new();
    let user_c = UserId::new();
    let membership_a = Uuid::now_v7();
    let membership_c = Uuid::now_v7();
    for (tenant, suffixe, statut) in [
        (tenant_a, "a", "active"),
        (tenant_b, "b", "archived"),
        (tenant_c, "c", "active"),
    ] {
        sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, $4)")
            .bind(tenant.as_uuid())
            .bind(format!("infra-{suffixe}-{}", tenant.as_uuid().simple()))
            .bind(format!("Tenant infrastructure {suffixe}"))
            .bind(statut)
            .execute(&admin)
            .await
            .context("création du tenant de test")?;
    }
    for user in [user_a, user_c] {
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, status)
             VALUES ($1, $2, 'test-hash', 'active')",
        )
        .bind(user.as_uuid())
        .bind(format!("infra-{}@example.rdc", user.as_uuid().simple()))
        .execute(&admin)
        .await
        .context("création de l'utilisateur de test")?;
    }
    for (membership, tenant, user) in [
        (membership_a, tenant_a, user_a),
        (membership_c, tenant_c, user_c),
    ] {
        sqlx::query(
            "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
             VALUES ($1, $2, $3, 'active')",
        )
        .bind(membership)
        .bind(tenant.as_uuid())
        .bind(user.as_uuid())
        .execute(&admin)
        .await
        .context("création de l'appartenance de test")?;
    }

    let tenant_db = TenantDb::new(app);

    // Payload sans tenant ou au tenant invalide → rejeté.
    let id_job = Uuid::now_v7().to_string();
    for charge in [
        format!(r#"{{"id":"{id_job}","kind":"notifications.email","payload":{{}}}}"#),
        format!(
            r#"{{"id":"{id_job}","tenant_id":"","kind":"notifications.email","payload":{{}}}}"#
        ),
        format!(
            r#"{{"id":"{id_job}","tenant_id":"pas-un-uuid","kind":"notifications.email","payload":{{}}}}"#
        ),
    ] {
        assert!(
            matches!(
                TenantJob::depuis_json(charge.as_bytes()),
                Err(JobError::TenantInvalide)
            ),
            "un job au tenant absent ou invalide doit être rejeté : {charge}"
        );
    }

    // Tenant inconnu ou archivé → rejeté avant toute lecture.
    assert!(matches!(
        verifier_tenant_actif(&tenant_db, TenantId::new()).await,
        Err(JobError::TenantInvalide)
    ));
    assert!(matches!(
        verifier_tenant_actif(&tenant_db, tenant_b).await,
        Err(JobError::TenantInvalide)
    ));
    verifier_tenant_actif(&tenant_db, tenant_a)
        .await
        .context("le tenant actif A doit être accepté")?;

    let job_a = TenantJob::nouveau(
        tenant_a,
        "notifications.email",
        serde_json::json!({"membership_id": membership_a.to_string()}),
    )
    .context("création du job A")?;
    let job_relu = TenantJob::depuis_json(&job_a.vers_json()).context("relecture du job A")?;
    assert_eq!(job_relu, job_a);

    let job_archive = TenantJob::nouveau(tenant_b, "notifications.email", serde_json::json!({}))
        .context("création du job archivé")?;
    assert!(
        matches!(
            ouvrir_contexte_job(&tenant_db, &job_archive).await,
            Err(JobError::TenantInvalide)
        ),
        "un job au tenant archivé doit échouer sans ouvrir de contexte"
    );

    // Un job portant le tenant C ne voit pas l'appartenance de A, mais voit
    // la sienne.
    let job_c = TenantJob::nouveau(
        tenant_c,
        "notifications.email",
        serde_json::json!({"membership_id": membership_a.to_string()}),
    )
    .context("création du job C")?;
    let mut tx_c = ouvrir_contexte_job(&tenant_db, &job_c)
        .await
        .context("ouverture du contexte du job C")?;
    let cible_a: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenant_memberships WHERE id = $1")
            .bind(membership_a)
            .fetch_optional(&mut *tx_c)
            .await
            .context("lecture de l'appartenance A sous le tenant C")?;
    assert!(
        cible_a.is_none(),
        "un job du tenant C ne doit lire aucune donnée du tenant A"
    );
    let cible_c: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenant_memberships WHERE id = $1")
            .bind(membership_c)
            .fetch_optional(&mut *tx_c)
            .await
            .context("lecture de l'appartenance C sous le tenant C")?;
    assert_eq!(cible_c, Some(membership_c));
    tx_c.rollback().await?;

    // File Redis cloisonnée : un job A publié dans la file de A est invisible
    // du tenant B et un payload au tenant forgé est rejeté.
    let file = TenantQueue::depuis_url(&redis_url).context("file de jobs Redis")?;
    file.publier(tenant_a, "notifications", &job_a, 300)
        .await
        .context("publication du job A")?;
    assert!(
        matches!(
            file.publier(tenant_b, "notifications", &job_a, 300).await,
            Err(JobError::TenantIncoherent)
        ),
        "publier un job A dans la file du tenant B doit être refusé"
    );
    assert_eq!(
        file.tirer(tenant_b, "notifications")
            .await
            .context("tirage de la file B")?,
        None,
        "la file du tenant B ne doit jamais contenir le job du tenant A"
    );
    assert_eq!(
        file.tirer(tenant_a, "notifications")
            .await
            .context("tirage de la file A")?,
        Some(job_a)
    );
    preuves.push((
        "job",
        "tenant_db::jobs::{TenantJob, verifier_tenant_actif, ouvrir_contexte_job, TenantQueue}",
        "file Redis t:{tenant_id}:jobs:{file} isolée (job A invisible de B) ; tenant absent/invalide/archivé/inconnu rejeté avant toute lecture ; job du tenant C ne lit pas l'appartenance A sous RLS"
            .to_string(),
    ));

    // Rapport d'exécution lisible (artefact CI) : un vecteur par ligne.
    let mut rapport = String::from(
        "# Rapport d'exécution — isolation croisée des infrastructures (cache Redis, stockage S3, jobs)\n\n\
         | Code vecteur | Primitive testée | Preuve |\n|---|---|---|\n",
    );
    for (vecteur, primitive, preuve) in &preuves {
        rapport.push_str(&format!("| `{vecteur}` | `{primitive}` | {preuve} |\n"));
    }
    ecrire_rapport("cross-tenant-isolation-infra.md", &rapport);

    Ok(())
}
