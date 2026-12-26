//! Garde-fous réseau et sécurité des requêtes HTTP (US-04-05, FR-API-006,
//! architecture § 9.5, § 13.1).
//!
//! * **Limitation de débit** : par personne et par établissement avec une
//!   session, par adresse sans elle. Une école entière, ou les abonnés d'un
//!   opérateur mobile, peuvent n'avoir qu'une adresse : elle n'est comptée que
//!   si personne n'est identifié, et seuls les secrets faux (mot de passe, second
//!   facteur, jeton reçu par e-mail) y rencontrent une petite limite. Compteur à
//!   fenêtre fixe de 60 s dans Redis (`REDIS_URL`) ou, à défaut, en mémoire du
//!   processus (développement / tests). Les réponses
//!   `429 TOO_MANY_REQUESTS` incluent `Retry-After` ; chaque dépassement est
//!   compté (`rate_limit_exceeded_total{dimension,route}`) et journalisé sans
//!   identité brute. Si le backend Redis est indisponible, la requête passe
//!   (échec ouvert, Redis non autoritaire ADR-005) et l'incident est observé
//!   (`rate_limit_unavailable_total{classe}`).
//! * **En-têtes de sécurité** sur toutes les réponses : `X-Content-Type-Options`,
//!   `X-Frame-Options`, `Referrer-Policy`, `Content-Security-Policy`,
//!   `Permissions-Policy`, `Cache-Control: no-store` et `Strict-Transport-Security`
//!   lorsque la requête arrive en HTTPS (`x-forwarded-proto` ou schéma `https`).
//! * **Délai maximal de traitement** (`API_REQUEST_TIMEOUT_SECONDS`, 30 s par
//!   défaut) : au-delà, la réponse est `504 REQUEST_TIMEOUT` corrélée
//!   (`request_id`/`trace_id`), comptée (`request_timeouts_total{route}`) et
//!   journalisée.
//! * **Taille maximale de requête** (`API_MAX_BODY_BYTES`, 1 Mio par défaut)
//!   appliquée par `DefaultBodyLimit` (réponse `413`).
//!
//! Les routes de santé (`/health/*`), `/version` et `/metrics` ne sont pas
//! limitées en débit. La personne et l'établissement viennent du jeton d'accès
//! `Bearer` **vérifié en signature** (sans lecture en base : le handler revalide
//! ensuite la session), l'adresse de [`RequestContext::ip`].

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use iam::{hash_token, verify_access_token, verify_download_token};
use tenant_db::rate_limit::{
    DecisionDebit, LimiteurRedis, RateLimitError, cle_de_debit_valide, parametres_debit_valides,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

use crate::observability::{RequestContext, route_label};
use crate::session::maintenant_unix;
use crate::state::AppState;

/// Fenêtre de comptage de la limitation de débit (secondes).
pub const FENETRE_DEBIT_SECONDES: u32 = 60;
/// Délai maximal de traitement par défaut (secondes).
pub const TIMEOUT_DEFAUT_SECONDES: u64 = 30;
/// Bornes acceptées pour `API_REQUEST_TIMEOUT_SECONDS`.
pub const TIMEOUT_MIN_SECONDES: u64 = 1;
pub const TIMEOUT_MAX_SECONDES: u64 = 300;
/// Taille maximale de corps par défaut (1 Mio) et borne haute (10 Mio).
pub const TAILLE_MAX_CORPS_DEFAUT: usize = 1024 * 1024;
pub const TAILLE_MAX_CORPS_MAX: usize = 10 * 1024 * 1024;
/// Capacité maximale du limiteur en mémoire (garde-fou mémoire).
const ENTREES_MEMOIRE_MAX: usize = 50_000;
/// Essais d'un secret évalués à la fois pour une adresse. Les suivants attendent
/// au lieu d'être refusés, et sont jugés d'après les échecs qui les précèdent.
const ESSAIS_SIMULTANES: usize = 8;
/// Une école vaut vingt personnes à plein régime : elle ne prend pas tout le
/// service, mais des centaines de familles ouvrent les bulletins le même soir.
const PERSONNES_A_LA_FOIS: u32 = 20;
/// Réponse gardée par le navigateur et revérifiée à chaque lecture.
const REVALIDATION: &str = "private, no-cache";

const MESSAGE_TROP_DE_REQUETES: &str = "Trop de requêtes. Réessayez dans quelques instants.";
const MESSAGE_DELAI_DEPASSE: &str = "Le délai de traitement de la requête est dépassé.";

/// Limites de débit par minute pour chaque classe de route et chaque dimension.
/// `*_ip` ne compte que les demandes sans session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitesDebit {
    pub auth_ip: u32,
    /// Secrets faux présentés depuis une adresse.
    pub auth_echecs_ip: u32,
    pub auth_utilisateur: u32,
    pub auth_tenant: u32,
    pub export_ip: u32,
    pub export_utilisateur: u32,
    pub export_tenant: u32,
    pub api_ip: u32,
    pub api_utilisateur: u32,
    pub api_tenant: u32,
}

impl Default for LimitesDebit {
    fn default() -> Self {
        Self {
            auth_ip: 600,
            auth_echecs_ip: 30,
            auth_utilisateur: 20,
            auth_tenant: 600,
            export_ip: 60,
            export_utilisateur: 10,
            export_tenant: 30,
            api_ip: 300,
            api_utilisateur: 300,
            api_tenant: 6_000,
        }
    }
}

impl LimitesDebit {
    /// Lit les limites de base depuis l'environnement (les limites par
    /// dimension en dérivent par multiplicateurs documentés dans
    /// `docs/runbooks/garde-fous-reseau.md`).
    pub fn depuis_env() -> anyhow::Result<Self> {
        let defauts = Self::default();
        let auth = variable_u64(
            "API_RATE_LIMIT_AUTH_PER_MINUTE",
            u64::from(defauts.auth_echecs_ip),
            1,
            10_000,
        )? as u32;
        let auth_ip = variable_u64(
            "API_RATE_LIMIT_AUTH_IP_PER_MINUTE",
            u64::from(defauts.auth_ip),
            1,
            100_000,
        )? as u32;
        let export = variable_u64(
            "API_RATE_LIMIT_EXPORT_PER_MINUTE",
            u64::from(defauts.export_utilisateur),
            1,
            10_000,
        )? as u32;
        let api = variable_u64(
            "API_RATE_LIMIT_API_PER_MINUTE",
            u64::from(defauts.api_ip),
            1,
            100_000,
        )? as u32;
        Ok(Self {
            auth_ip: auth_ip.max(auth),
            auth_echecs_ip: auth,
            auth_utilisateur: auth,
            auth_tenant: auth.saturating_mul(PERSONNES_A_LA_FOIS),
            export_ip: export.saturating_mul(6),
            export_utilisateur: export,
            export_tenant: export.saturating_mul(3),
            api_ip: api,
            api_utilisateur: api,
            api_tenant: api.saturating_mul(PERSONNES_A_LA_FOIS),
        })
    }
}

/// Configuration des garde-fous réseau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigGardeFous {
    pub timeout_requete: Duration,
    pub taille_max_corps: usize,
    pub limites: LimitesDebit,
    /// Mandataires de confiance devant l'API (`API_TRUSTED_PROXY_HOPS`) : rang,
    /// depuis la droite de `X-Forwarded-For`, de l'adresse du visiteur. `0` :
    /// seule compte l'adresse du pair TCP.
    pub mandataires_de_confiance: usize,
}

impl Default for ConfigGardeFous {
    fn default() -> Self {
        Self {
            timeout_requete: Duration::from_secs(TIMEOUT_DEFAUT_SECONDES),
            taille_max_corps: TAILLE_MAX_CORPS_DEFAUT,
            limites: LimitesDebit::default(),
            mandataires_de_confiance: 0,
        }
    }
}

impl ConfigGardeFous {
    /// Lit `API_REQUEST_TIMEOUT_SECONDS`, `API_MAX_BODY_BYTES` et les limites
    /// de débit depuis l'environnement ; une valeur invalide échoue au
    /// démarrage avec un message explicite (jamais de secret).
    pub fn depuis_env() -> anyhow::Result<Self> {
        let timeout_secondes = variable_u64(
            "API_REQUEST_TIMEOUT_SECONDS",
            TIMEOUT_DEFAUT_SECONDES,
            TIMEOUT_MIN_SECONDES,
            TIMEOUT_MAX_SECONDES,
        )?;
        let taille_max_corps = variable_u64(
            "API_MAX_BODY_BYTES",
            TAILLE_MAX_CORPS_DEFAUT as u64,
            1,
            TAILLE_MAX_CORPS_MAX as u64,
        )? as usize;
        Ok(Self {
            timeout_requete: Duration::from_secs(timeout_secondes),
            taille_max_corps,
            limites: LimitesDebit::depuis_env()?,
            mandataires_de_confiance: variable_u64("API_TRUSTED_PROXY_HOPS", 0, 0, 10)? as usize,
        })
    }
}

fn variable_u64(nom: &str, defaut: u64, min: u64, max: u64) -> anyhow::Result<u64> {
    let brut = match std::env::var(nom) {
        Ok(valeur) => valeur,
        Err(std::env::VarError::NotPresent) => return Ok(defaut),
        Err(std::env::VarError::NotUnicode(_)) => {
            anyhow::bail!("{nom} contient des caractères invalides")
        }
    };
    let brut = brut.trim();
    if brut.is_empty() {
        return Ok(defaut);
    }
    let valeur: u64 = brut
        .parse()
        .with_context(|| format!("{nom} doit être un entier positif"))?;
    if !(min..=max).contains(&valeur) {
        anyhow::bail!("{nom} doit être compris entre {min} et {max} (reçu {valeur})");
    }
    Ok(valeur)
}

/// Limiteur de débit en mémoire du processus (sans Redis : développement et
/// tests), compteur à fenêtre fixe par clé.
pub struct LimiteurMemoire {
    entrees: Mutex<HashMap<String, EntreeMemoire>>,
    max_entrees: usize,
}

struct EntreeMemoire {
    debut: tokio::time::Instant,
    compteur: u32,
    fenetre_secondes: u32,
}

impl LimiteurMemoire {
    pub fn new() -> Self {
        Self {
            entrees: Mutex::new(HashMap::new()),
            max_entrees: ENTREES_MEMOIRE_MAX,
        }
    }

    fn expirer(
        cle: &str,
        entree: &mut EntreeMemoire,
        maintenant: tokio::time::Instant,
        fenetre_secondes: u32,
    ) -> Duration {
        let fenetre = Duration::from_secs(u64::from(entree.fenetre_secondes.max(1)));
        let ecoule = maintenant.saturating_duration_since(entree.debut);
        if ecoule >= fenetre {
            entree.debut = maintenant;
            entree.compteur = 0;
            entree.fenetre_secondes = fenetre_secondes.max(1);
            return Duration::from_secs(u64::from(entree.fenetre_secondes));
        }
        let _ = cle;
        fenetre.saturating_sub(ecoule)
    }

    /// Même contrat que [`LimiteurRedis::verifier`] sur des clés `rl:` validées.
    pub async fn verifier(
        &self,
        cle: &str,
        limite: u32,
        fenetre_secondes: u32,
    ) -> Result<DecisionDebit, RateLimitError> {
        if !cle_de_debit_valide(cle) {
            return Err(RateLimitError::CleInvalide);
        }
        if !parametres_debit_valides(limite, fenetre_secondes) {
            return Err(RateLimitError::ParametreInvalide);
        }
        let maintenant = tokio::time::Instant::now();
        let mut garde = self.entrees.lock().unwrap_or_else(|p| p.into_inner());
        if garde.len() >= self.max_entrees {
            garde.retain(|_, entree| {
                maintenant.saturating_duration_since(entree.debut)
                    < Duration::from_secs(u64::from(entree.fenetre_secondes.max(1)))
            });
            if garde.len() >= self.max_entrees
                && let Some(plus_ancienne) = garde
                    .iter()
                    .min_by_key(|(_, entree)| entree.debut)
                    .map(|(cle, _)| cle.clone())
            {
                garde.remove(&plus_ancienne);
            }
        }
        let entree = garde.entry(cle.to_string()).or_insert(EntreeMemoire {
            debut: maintenant,
            compteur: 0,
            fenetre_secondes,
        });
        let restant_fenetre = Self::expirer(cle, entree, maintenant, fenetre_secondes);
        entree.compteur = entree.compteur.saturating_add(1);
        if entree.compteur > limite {
            let secondes = restant_fenetre
                .as_millis()
                .div_ceil(1000)
                .try_into()
                .unwrap_or(u64::from(fenetre_secondes));
            return Ok(DecisionDebit::Refuse {
                retry_after_secondes: secondes.max(1),
            });
        }
        Ok(DecisionDebit::Autorise {
            restant: limite - entree.compteur,
        })
    }

    /// Même contrat que [`LimiteurRedis::consulter`].
    pub async fn consulter(
        &self,
        cle: &str,
        limite: u32,
        fenetre_secondes: u32,
    ) -> Result<DecisionDebit, RateLimitError> {
        if !cle_de_debit_valide(cle) {
            return Err(RateLimitError::CleInvalide);
        }
        if !parametres_debit_valides(limite, fenetre_secondes) {
            return Err(RateLimitError::ParametreInvalide);
        }
        let garde = self.entrees.lock().unwrap_or_else(|p| p.into_inner());
        let courante = garde.get(cle).and_then(|entree| {
            let fenetre = Duration::from_secs(u64::from(entree.fenetre_secondes.max(1)));
            let reste = fenetre.saturating_sub(entree.debut.elapsed());
            (!reste.is_zero()).then_some((entree.compteur, reste))
        });
        Ok(match courante {
            Some((compteur, reste)) if compteur >= limite => DecisionDebit::Refuse {
                retry_after_secondes: reste.as_secs_f64().ceil() as u64,
            },
            _ => DecisionDebit::Autorise {
                restant: limite - courante.map_or(0, |(compteur, _)| compteur),
            },
        })
    }
}

impl Default for LimiteurMemoire {
    fn default() -> Self {
        Self::new()
    }
}

/// Backend de limitation de débit : Redis partagé ou mémoire du processus.
pub enum LimiteurDebit {
    Memoire(LimiteurMemoire),
    Redis(LimiteurRedis),
}

impl LimiteurDebit {
    pub async fn verifier(
        &self,
        cle: &str,
        limite: u32,
        fenetre_secondes: u32,
    ) -> Result<DecisionDebit, RateLimitError> {
        match self {
            Self::Memoire(limiteur) => limiteur.verifier(cle, limite, fenetre_secondes).await,
            Self::Redis(limiteur) => limiteur.verifier(cle, limite, fenetre_secondes).await,
        }
    }

    pub async fn consulter(
        &self,
        cle: &str,
        limite: u32,
        fenetre_secondes: u32,
    ) -> Result<DecisionDebit, RateLimitError> {
        match self {
            Self::Memoire(limiteur) => limiteur.consulter(cle, limite, fenetre_secondes).await,
            Self::Redis(limiteur) => limiteur.consulter(cle, limite, fenetre_secondes).await,
        }
    }
}

/// Files d'attente des essais sans session, une par adresse active.
#[derive(Default)]
struct FilesEssais(Mutex<HashMap<String, Arc<Semaphore>>>);

impl FilesEssais {
    async fn attendre(&self, cle: &str) -> Option<OwnedSemaphorePermit> {
        let file = {
            let mut files = self.0.lock().unwrap_or_else(|p| p.into_inner());
            // Une file inoccupée n'est plus tenue que par cette table.
            files.retain(|_, file| Arc::strong_count(file) > 1);
            files
                .entry(cle.to_string())
                .or_insert_with(|| Arc::new(Semaphore::new(ESSAIS_SIMULTANES)))
                .clone()
        };
        file.acquire_owned().await.ok()
    }
}

/// Ensemble des garde-fous partagés par l'API (configuration + limiteur).
pub struct GardeFous {
    pub config: ConfigGardeFous,
    pub limiteur: LimiteurDebit,
    essais: FilesEssais,
}

impl GardeFous {
    pub fn nouveau(config: ConfigGardeFous, limiteur: LimiteurDebit) -> Self {
        Self {
            config,
            limiteur,
            essais: FilesEssais::default(),
        }
    }

    /// Construit les garde-fous depuis l'environnement : `REDIS_URL` active le
    /// limiteur Redis distribué ; sans lui, un limiteur en mémoire par processus
    /// est utilisé (journalisé) pour le développement local.
    pub fn depuis_env(redis_url: Option<&str>) -> anyhow::Result<Self> {
        let config = ConfigGardeFous::depuis_env()?;
        let limiteur = match redis_url.map(str::trim).filter(|url| !url.is_empty()) {
            Some(url) => {
                let limiteur = LimiteurRedis::depuis_url(url)
                    .context("configuration du limiteur de débit Redis invalide")?;
                tracing::info!("limitation de débit adossée à Redis");
                LimiteurDebit::Redis(limiteur)
            }
            None => {
                tracing::warn!(
                    "REDIS_URL absent : limitation de débit en mémoire du processus unique \
                     (développement local uniquement)"
                );
                LimiteurDebit::Memoire(LimiteurMemoire::new())
            }
        };
        Ok(Self::nouveau(config, limiteur))
    }

    /// Garde-fous de test hors ligne : limiteur en mémoire, limites très
    /// élevées pour ne pas perturber les tests métier existants, derrière un
    /// mandataire de confiance.
    #[cfg(any(test, feature = "banc-essai"))]
    pub fn pour_tests() -> Self {
        let limites = LimitesDebit {
            auth_ip: 1_000_000,
            auth_echecs_ip: 1_000_000,
            auth_utilisateur: 1_000_000,
            auth_tenant: 1_000_000,
            export_ip: 1_000_000,
            export_utilisateur: 1_000_000,
            export_tenant: 1_000_000,
            api_ip: 1_000_000,
            api_utilisateur: 1_000_000,
            api_tenant: 1_000_000,
        };
        Self::nouveau(
            ConfigGardeFous {
                limites,
                mandataires_de_confiance: 1,
                ..ConfigGardeFous::default()
            },
            LimiteurDebit::Memoire(LimiteurMemoire::new()),
        )
    }
}

/// Classe de route pour la limitation de débit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClasseDebit {
    /// Authentification, MFA, invitation, révocation de session : stricte.
    Auth,
    /// Exports et opérations coûteuses.
    Export,
    /// Autres endpoints API ; routes inconnues (`other`).
    Api,
}

impl ClasseDebit {
    /// `None` pour les routes techniques exemptées (santé, version, métriques).
    fn depuis_route(route: &str) -> Option<Self> {
        if matches!(
            route,
            "/health/live" | "/health/live/db" | "/health/ready" | "/version" | "/metrics"
        ) {
            return None;
        }
        if matches!(
            route,
            "/api/v1/audit/events/export"
                | "/api/v1/finance/balances/export"
                | "/api/v1/payroll/runs/{id}/calculate"
                | "/api/v1/payroll/runs/{id}/payslips/pdf"
                | "/api/v1/report-cards/generate"
                | "/api/v1/report-cards/pdf"
                | "/api/v1/reports/{report}/export"
                | "/api/v1/reports/{report}/exports"
        ) {
            return Some(Self::Export);
        }
        if matches!(
            route,
            "/api/v1/auth/session" | "/api/v1/auth/sessions" | "/api/v1/auth/mfa"
        ) {
            return Some(Self::Api);
        }
        if route.starts_with("/api/v1/auth/") || route == "/api/v1/invitations/accept" {
            return Some(Self::Auth);
        }
        Some(Self::Api)
    }

    fn libelle(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Export => "export",
            Self::Api => "api",
        }
    }

    fn limites(self, limites: &LimitesDebit) -> (u32, u32, u32) {
        match self {
            Self::Auth => (
                limites.auth_ip,
                limites.auth_utilisateur,
                limites.auth_tenant,
            ),
            Self::Export => (
                limites.export_ip,
                limites.export_utilisateur,
                limites.export_tenant,
            ),
            Self::Api => (limites.api_ip, limites.api_utilisateur, limites.api_tenant),
        }
    }
}

/// Clé de débit de la dimension IP : l'adresse est hachée (SHA-256) pour ne pas
/// stocker d'adresse brute dans Redis.
fn cle_ip(ip: &str, classe: ClasseDebit) -> String {
    format!("rl:ip:{}:{}", hash_token(ip), classe.libelle())
}

/// Clé des secrets faux présentés depuis une adresse.
fn cle_echecs(ip: &str) -> String {
    format!("rl:ip:{}:auth-echecs", hash_token(ip))
}

/// Clé de débit de la dimension utilisateur.
fn cle_utilisateur(user_id: Uuid, classe: ClasseDebit) -> String {
    format!("rl:user:{user_id}:{}", classe.libelle())
}

/// Clé de débit de la dimension tenant.
fn cle_tenant(tenant_id: Uuid, classe: ClasseDebit) -> String {
    format!("rl:tenant:{tenant_id}:{}", classe.libelle())
}

/// Personne et établissement que nomme la requête : ceux de son jeton d'accès ou,
/// sans en-tête d'autorisation, du lien signé qu'elle ouvre. Le jeton doit être
/// signé et en cours de validité.
fn session_presentee(state: &AppState, headers: &HeaderMap, chemin: &str) -> Option<(Uuid, Uuid)> {
    let (secret, maintenant) = (state.auth.secret(), maintenant_unix());
    let Some(entete) = headers.get(header::AUTHORIZATION) else {
        let lien = chemin.strip_prefix("/api/v1/downloads/")?;
        let claims = verify_download_token(secret, lien, maintenant).ok()?;
        return Some((claims.sub, claims.tenant_id.as_uuid()));
    };
    let jeton = entete.to_str().ok()?.strip_prefix("Bearer ")?.trim();
    let claims = verify_access_token(secret, jeton, maintenant).ok()?;
    Some((claims.sub, claims.tenant_id.as_uuid()))
}

/// Statuts par lesquels une route refuse un secret faux : mot de passe, second
/// facteur, jeton de réinitialisation, d'invitation ou de remplacement. Aucun : la
/// route n'en essaie pas.
fn refus_du_secret(route: &str) -> &'static [StatusCode] {
    match route {
        "/api/v1/auth/login" | "/api/v1/auth/mfa/verify" => &[StatusCode::UNAUTHORIZED],
        "/api/v1/auth/reset-password" | "/api/v1/invitations/accept" => &[StatusCode::NOT_FOUND],
        // Le lien, puis le mot de passe du compte.
        "/api/v1/auth/mfa/replacement" => &[StatusCode::NOT_FOUND, StatusCode::UNAUTHORIZED],
        _ => &[],
    }
}

fn requete_https(request: &Request) -> bool {
    if request.uri().scheme_str() == Some("https") {
        return true;
    }
    request
        .headers()
        .get("x-forwarded-proto")
        .and_then(|valeur| valeur.to_str().ok())
        .and_then(|valeur| valeur.split(',').next())
        .is_some_and(|proto| proto.trim().eq_ignore_ascii_case("https"))
}

fn ajouter_entetes_securite(headers: &mut HeaderMap, https: bool) {
    const ENTETES: [(&str, &str); 5] = [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'",
        ),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=()",
        ),
    ];
    for (nom, valeur) in ENTETES {
        headers.insert(
            HeaderName::from_static(nom),
            HeaderValue::from_static(valeur),
        );
    }
    // Le logo de l'école se revérifie au lieu de se retélécharger à chaque page.
    // Toute autre réponse ne se garde pas.
    if headers
        .get(header::CACHE_CONTROL)
        .is_none_or(|valeur| valeur != REVALIDATION)
    {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    if https {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
}

fn reponse_trop_de_requetes(context: &RequestContext, secondes: u64) -> Response {
    let mut reponse = crate::iam::reponse_erreur(
        context,
        StatusCode::TOO_MANY_REQUESTS,
        "TOO_MANY_REQUESTS",
        MESSAGE_TROP_DE_REQUETES,
        vec![],
    );
    if let Ok(valeur) = HeaderValue::from_str(&secondes.max(1).to_string()) {
        reponse.headers_mut().insert(header::RETRY_AFTER, valeur);
    }
    reponse
}

fn reponse_delai_depasse(context: &RequestContext) -> Response {
    crate::iam::reponse_erreur(
        context,
        StatusCode::GATEWAY_TIMEOUT,
        "REQUEST_TIMEOUT",
        MESSAGE_DELAI_DEPASSE,
        vec![],
    )
}

/// Requête soumise aux limites de débit.
struct Controle<'a> {
    state: &'a AppState,
    context: &'a RequestContext,
    route: &'a str,
    classe: ClasseDebit,
}

/// Essai d'un secret sans session : la clé de ses échecs et sa place dans la file,
/// tenue jusqu'à ce que son issue soit comptée.
struct Essai {
    cle: String,
    _place: Option<OwnedSemaphorePermit>,
}

impl Controle<'_> {
    /// `Break(Some(_))` : refus `429`. `Break(None)` : limiteur indisponible, la
    /// requête passe sans autre contrôle.
    fn juger(
        &self,
        dimension: &'static str,
        decision: Result<DecisionDebit, RateLimitError>,
    ) -> ControlFlow<Option<Response>> {
        match decision {
            Ok(DecisionDebit::Autorise { .. }) => ControlFlow::Continue(()),
            Ok(DecisionDebit::Refuse {
                retry_after_secondes,
            }) => {
                self.state
                    .metrics
                    .record_rate_limit_exceeded(self.route, dimension);
                tracing::warn!(
                    request_id = %self.context.request_id,
                    trace_id = %self.context.trace_id,
                    route = %self.route,
                    classe = self.classe.libelle(),
                    dimension,
                    retry_after_secondes,
                    "rate_limit_exceeded"
                );
                ControlFlow::Break(Some(reponse_trop_de_requetes(
                    self.context,
                    retry_after_secondes,
                )))
            }
            Err(erreur) => {
                self.state
                    .metrics
                    .record_rate_limit_unavailable(self.classe.libelle());
                tracing::warn!(
                    request_id = %self.context.request_id,
                    trace_id = %self.context.trace_id,
                    route = %self.route,
                    classe = self.classe.libelle(),
                    error = %erreur,
                    "rate_limit_unavailable"
                );
                // Redis non autoritaire (ADR-005) : échec ouvert pour ne pas
                // rendre l'API indisponible ; l'incident est observable.
                ControlFlow::Break(None)
            }
        }
    }

    /// Compte la demande, puis vérifie que l'adresse d'un essai sans session n'a
    /// pas épuisé ses échecs. `Continue` rend l'essai à conclure.
    async fn admettre(
        &self,
        session: Option<(Uuid, Uuid)>,
    ) -> ControlFlow<Option<Response>, Option<Essai>> {
        let garde_fous = &self.state.garde_fous;
        let limites = &garde_fous.config.limites;
        let ip = self.context.ip.as_deref().unwrap_or("inconnue");
        let (limite_ip, limite_utilisateur, limite_tenant) = self.classe.limites(limites);
        let dimensions = match session {
            Some((user_id, tenant_id)) => vec![
                (
                    "user",
                    cle_utilisateur(user_id, self.classe),
                    limite_utilisateur,
                ),
                ("tenant", cle_tenant(tenant_id, self.classe), limite_tenant),
            ],
            None => vec![("ip", cle_ip(ip, self.classe), limite_ip)],
        };
        for (dimension, cle, limite) in dimensions {
            let decision = garde_fous
                .limiteur
                .verifier(&cle, limite, FENETRE_DEBIT_SECONDES)
                .await;
            self.juger(dimension, decision)?;
        }
        if session.is_some() || refus_du_secret(self.route).is_empty() {
            return ControlFlow::Continue(None);
        }
        let cle = cle_echecs(ip);
        let place = garde_fous.essais.attendre(&cle).await;
        let decision = garde_fous
            .limiteur
            .consulter(&cle, limites.auth_echecs_ip, FENETRE_DEBIT_SECONDES)
            .await;
        self.juger("ip_failures", decision)?;
        ControlFlow::Continue(Some(Essai { cle, _place: place }))
    }

    /// Compte un essai raté, frein du compte compris. Au-delà de la limite, le
    /// refus remplace la réponse.
    async fn conclure(&self, essai: &Essai, reponse: Response) -> Response {
        let statut = reponse.status();
        if !refus_du_secret(self.route).contains(&statut) && statut != StatusCode::TOO_MANY_REQUESTS
        {
            return reponse;
        }
        let garde_fous = &self.state.garde_fous;
        let decision = garde_fous
            .limiteur
            .verifier(
                &essai.cle,
                garde_fous.config.limites.auth_echecs_ip,
                FENETRE_DEBIT_SECONDES,
            )
            .await;
        match self.juger("ip_failures", decision) {
            ControlFlow::Break(Some(refus)) => refus,
            _ => reponse,
        }
    }
}

fn contexte_de_la_requete(request: &Request) -> RequestContext {
    request
        .extensions()
        .get::<RequestContext>()
        .cloned()
        .unwrap_or_else(|| RequestContext {
            request_id: "req_indisponible".to_string(),
            trace_id: "indisponible".to_string(),
            ip: None,
            appareil: None,
        })
}

/// Middleware transversal des garde-fous (appliqué sous l'observabilité).
pub async fn middleware(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let context = contexte_de_la_requete(&request);
    let path = request.uri().path().to_string();
    let route = route_label(request.extensions().get::<MatchedPath>(), &path);
    let https = requete_https(&request);

    let controle = ClasseDebit::depuis_route(&route).map(|classe| Controle {
        state: &state,
        context: &context,
        route: &route,
        classe,
    });
    let mut essai = None;
    if let Some(controle) = &controle {
        let session = session_presentee(&state, request.headers(), &path);
        match controle.admettre(session).await {
            ControlFlow::Continue(en_cours) => essai = en_cours,
            ControlFlow::Break(None) => {}
            ControlFlow::Break(Some(mut refus)) => {
                ajouter_entetes_securite(refus.headers_mut(), https);
                return refus;
            }
        }
    }

    let timeout = state.garde_fous.config.timeout_requete;
    let mut response = match tokio::time::timeout(timeout, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            state.metrics.record_request_timeout(&route);
            tracing::warn!(
                request_id = %context.request_id,
                trace_id = %context.trace_id,
                route = %route,
                timeout_ms = timeout.as_millis() as u64,
                "request_timeout"
            );
            reponse_delai_depasse(&context)
        }
    };
    if let (Some(controle), Some(essai)) = (&controle, &essai) {
        response = controle.conclure(essai, response).await;
    }
    ajouter_entetes_securite(response.headers_mut(), https);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_routes_sont_classees_et_les_sondes_exemptees() {
        assert_eq!(ClasseDebit::depuis_route("/health/live"), None);
        assert_eq!(ClasseDebit::depuis_route("/health/ready"), None);
        assert_eq!(ClasseDebit::depuis_route("/version"), None);
        assert_eq!(ClasseDebit::depuis_route("/metrics"), None);
        assert_eq!(
            ClasseDebit::depuis_route("/api/v1/auth/login"),
            Some(ClasseDebit::Auth)
        );
        assert_eq!(
            ClasseDebit::depuis_route("/api/v1/auth/refresh"),
            Some(ClasseDebit::Auth)
        );
        assert_eq!(
            ClasseDebit::depuis_route("/api/v1/auth/switch-tenant"),
            Some(ClasseDebit::Auth)
        );
        assert_eq!(
            ClasseDebit::depuis_route("/api/v1/invitations/accept"),
            Some(ClasseDebit::Auth)
        );
        assert_eq!(
            ClasseDebit::depuis_route("/api/v1/auth/session"),
            Some(ClasseDebit::Api)
        );
        assert_eq!(
            ClasseDebit::depuis_route("/api/v1/audit/events/export"),
            Some(ClasseDebit::Export)
        );
        assert_eq!(
            ClasseDebit::depuis_route("/api/v1/users"),
            Some(ClasseDebit::Api)
        );
        assert_eq!(ClasseDebit::depuis_route("other"), Some(ClasseDebit::Api));
    }

    /// FR-API-006 : ce qui occupe le serveur suit la limite stricte des exports.
    #[test]
    fn les_calculs_et_les_pdf_de_classe_suivent_la_limite_stricte() {
        for route in [
            "/api/v1/report-cards/pdf",
            "/api/v1/report-cards/generate",
            "/api/v1/payroll/runs/{id}/calculate",
            "/api/v1/payroll/runs/{id}/payslips/pdf",
            "/api/v1/finance/balances/export",
            "/api/v1/reports/{report}/exports",
        ] {
            assert_eq!(
                ClasseDebit::depuis_route(route),
                Some(ClasseDebit::Export),
                "{route}"
            );
        }
        // Un seul bulletin, une seule fiche : la limite ordinaire.
        for route in [
            "/api/v1/report-cards/{id}/pdf",
            "/api/v1/payroll/payslips/{id}/pdf",
        ] {
            assert_eq!(
                ClasseDebit::depuis_route(route),
                Some(ClasseDebit::Api),
                "{route}"
            );
        }
    }

    #[test]
    fn la_cle_ip_est_hachee_et_distincte_par_classe() {
        let cle = cle_ip("203.0.113.7", ClasseDebit::Auth);
        assert!(cle_de_debit_valide(&cle));
        assert!(!cle.contains("203.0.113.7"));
        assert_eq!(cle, cle_ip("203.0.113.7", ClasseDebit::Auth));
        assert_ne!(cle, cle_ip("203.0.113.8", ClasseDebit::Auth));
        assert_ne!(cle, cle_ip("203.0.113.7", ClasseDebit::Api));
        let tenant = Uuid::now_v7();
        let user = Uuid::now_v7();
        assert!(cle_de_debit_valide(&cle_tenant(
            tenant,
            ClasseDebit::Export
        )));
        assert!(cle_de_debit_valide(&cle_utilisateur(
            user,
            ClasseDebit::Auth
        )));
        assert_ne!(
            cle_tenant(tenant, ClasseDebit::Export),
            cle_tenant(tenant, ClasseDebit::Api)
        );
    }

    #[test]
    fn les_limites_par_defaut_sont_plus_strictes_sur_auth_et_export() {
        let limites = LimitesDebit::default();
        assert!(limites.auth_echecs_ip < limites.api_ip);
        assert!(limites.auth_echecs_ip < limites.auth_ip);
        assert!(limites.export_utilisateur < limites.api_utilisateur);
        assert!(limites.auth_utilisateur < limites.auth_tenant);
        assert!(limites.export_utilisateur < limites.export_tenant);
        assert!(limites.api_utilisateur < limites.api_tenant);
    }
}
