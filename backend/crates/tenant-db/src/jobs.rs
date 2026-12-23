//! Jobs asynchrones portant et vérifiant le tenant (US-04-04, architecture
//! § 6.4).
//!
//! Tout job transporte explicitement son `tenant_id` ; à la consommation, le
//! payload est validé ([`TenantJob::depuis_json`]), le tenant est vérifié
//! comme valide et actif ([`verifier_tenant_actif`]) puis le contexte
//! d'exécution est ouvert sous RLS ([`ouvrir_contexte_job`]). Un job au tenant
//! absent, invalide, inconnu, suspendu ou forgé échoue avant toute lecture de
//! donnée. La file Redis est elle-même cloisonnée : les jobs d'un tenant sont
//! rangés sous `t:{tenant_id}:jobs:{file}`, avec expiration obligatoire, et un
//! payload dont le tenant ne correspond pas à la file demandée est rejeté.

use std::fmt;
use std::sync::Arc;

use kernel::TenantId;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::redis::{RedisConfig, RedisError, Reponse};
use crate::scope;
use crate::{TenantDb, TenantTx};

/// Durée de vie maximale d'une file de jobs dans Redis (7 jours).
pub const FILE_TTL_MAX_SECONDES: u32 = 7 * 24 * 60 * 60;
const TAILLE_IDENTIFIANT_MAX: usize = 64;

/// Erreur de manipulation ou de vérification d'un job (sans donnée tenantée).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    FormatInvalide,
    TypeInvalide,
    TenantInvalide,
    TenantIncoherent,
    FileInvalide,
    TtlInvalide { max_secondes: u32 },
    Redis(String),
    Base(String),
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FormatInvalide => f.write_str("payload de job invalide ou incomplet"),
            Self::TypeInvalide => f.write_str(
                "type de job invalide : une lettre minuscule suivie de [a-z0-9._-], 64 caractères au plus",
            ),
            Self::TenantInvalide => f.write_str(
                "tenant du job absent, invalide ou inactif : le job est rejeté",
            ),
            Self::TenantIncoherent => f.write_str(
                "le tenant du job ne correspond pas au tenant de la file demandée",
            ),
            Self::FileInvalide => f.write_str(
                "nom de file invalide : une lettre minuscule suivie de [a-z0-9._-], 64 caractères au plus",
            ),
            Self::TtlInvalide { max_secondes } => write!(
                f,
                "durée de vie de file obligatoire, entre 1 et {max_secondes} secondes"
            ),
            Self::Redis(message) => write!(f, "erreur Redis : {message}"),
            Self::Base(message) => write!(f, "erreur PostgreSQL : {message}"),
        }
    }
}

impl std::error::Error for JobError {}

impl From<RedisError> for JobError {
    fn from(err: RedisError) -> Self {
        Self::Redis(err.to_string())
    }
}

/// Job asynchrone transportant le tenant auquel il appartient.
#[derive(Debug, Clone, PartialEq)]
pub struct TenantJob {
    pub id: Uuid,
    pub tenant_id: TenantId,
    pub kind: String,
    pub payload: Value,
}

impl TenantJob {
    /// Crée un job (identifiant UUIDv7) pour un tenant donné.
    pub fn nouveau(tenant_id: TenantId, kind: &str, payload: Value) -> Result<Self, JobError> {
        valider_identifiant(kind, JobError::TypeInvalide)?;
        Ok(Self {
            id: Uuid::now_v7(),
            tenant_id,
            kind: kind.to_string(),
            payload,
        })
    }

    /// Sérialise le job en JSON : `{"id", "tenant_id", "kind", "payload"}`.
    pub fn vers_json(&self) -> Vec<u8> {
        let valeur = json!({
            "id": self.id.to_string(),
            "tenant_id": self.tenant_id.to_string(),
            "kind": self.kind,
            "payload": self.payload,
        });
        valeur.to_string().into_bytes()
    }

    /// Relit un job depuis son payload JSON et **vérifie le tenant**.
    ///
    /// Un tenant absent, non textuel, vide ou non UUID échoue en
    /// [`JobError::TenantInvalide`] ; un JSON mal formé ou un identifiant
    /// manquant échoue en [`JobError::FormatInvalide`].
    pub fn depuis_json(octets: &[u8]) -> Result<Self, JobError> {
        let brut: Value = serde_json::from_slice(octets).map_err(|_| JobError::FormatInvalide)?;
        let tenant_brut = brut.get("tenant_id").and_then(Value::as_str);
        let tenant_id = scope::job_tenant(tenant_brut).ok_or(JobError::TenantInvalide)?;
        let kind = brut
            .get("kind")
            .and_then(Value::as_str)
            .ok_or(JobError::FormatInvalide)?;
        valider_identifiant(kind, JobError::TypeInvalide)?;
        let id = brut
            .get("id")
            .and_then(Value::as_str)
            .ok_or(JobError::FormatInvalide)?
            .parse::<Uuid>()
            .map_err(|_| JobError::FormatInvalide)?;
        let payload = brut.get("payload").cloned().unwrap_or(Value::Null);
        Ok(Self {
            id,
            tenant_id,
            kind: kind.to_string(),
            payload,
        })
    }
}

fn valider_identifiant(valeur: &str, erreur: JobError) -> Result<(), JobError> {
    let mut octets = valeur.bytes();
    let Some(premier) = octets.next() else {
        return Err(erreur);
    };
    if valeur.len() > TAILLE_IDENTIFIANT_MAX
        || !premier.is_ascii_lowercase()
        || !octets.all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-')
        })
    {
        return Err(erreur);
    }
    Ok(())
}

/// Vérifie que le tenant existe et est actif (`tenants.status = 'active'`).
///
/// Un tenant inconnu, en attente, suspendu, archivé ou en retard de paiement
/// échoue en [`JobError::TenantInvalide`] sans révéler son état.
pub async fn verifier_tenant_actif(db: &TenantDb, tenant_id: TenantId) -> Result<(), JobError> {
    let etat = sqlx::query_scalar::<_, Option<String>>("SELECT iam_etat_tenant($1)")
        .bind(tenant_id.as_uuid())
        .fetch_one(db.pool())
        .await
        .map_err(|err| JobError::Base(err.to_string()))?;
    match etat.as_deref() {
        Some("active") => Ok(()),
        _ => Err(JobError::TenantInvalide),
    }
}

/// Ouvre le contexte d'exécution d'un job sous RLS après avoir vérifié que le
/// tenant transporté est valide et actif.
///
/// La vérification intervient **avant** l'ouverture de la transaction : un job
/// au tenant invalide échoue sans qu'aucune donnée tenantée ne soit lue.
pub async fn ouvrir_contexte_job<'a>(
    db: &'a TenantDb,
    job: &TenantJob,
) -> Result<TenantTx<'a>, JobError> {
    verifier_tenant_actif(db, job.tenant_id).await?;
    db.begin(job.tenant_id, None)
        .await
        .map_err(|err| JobError::Base(err.to_string()))
}

/// File de jobs Redis cloisonnée par tenant et par nom de file.
#[derive(Clone)]
pub struct TenantQueue {
    config: Arc<RedisConfig>,
}

impl TenantQueue {
    pub fn new(config: RedisConfig) -> Self {
        Self {
            config: Arc::new(config),
        }
    }

    pub fn depuis_url(url: &str) -> Result<Self, JobError> {
        Ok(Self::new(RedisConfig::depuis_url(url)?))
    }

    fn cle_file(tenant_id: TenantId, file: &str) -> Result<String, JobError> {
        valider_identifiant(file, JobError::FileInvalide)?;
        scope::cache_key(tenant_id, &format!("jobs:{file}")).ok_or(JobError::FileInvalide)
    }

    /// Publie un job dans la file du tenant (`LPUSH` + `EXPIRE`).
    ///
    /// Refuse un job dont le tenant diffère du tenant de la file
    /// ([`JobError::TenantIncoherent`]) et une durée de vie hors bornes.
    pub async fn publier(
        &self,
        tenant_id: TenantId,
        file: &str,
        job: &TenantJob,
        ttl_secondes: u32,
    ) -> Result<(), JobError> {
        if job.tenant_id != tenant_id {
            return Err(JobError::TenantIncoherent);
        }
        if ttl_secondes == 0 || ttl_secondes > FILE_TTL_MAX_SECONDES {
            return Err(JobError::TtlInvalide {
                max_secondes: FILE_TTL_MAX_SECONDES,
            });
        }
        let cle = Self::cle_file(tenant_id, file)?;
        let charge = job.vers_json();
        let ttl = ttl_secondes.to_string();
        match self
            .config
            .executer(&[b"LPUSH", cle.as_bytes(), &charge])
            .await?
        {
            Reponse::Entier(nombre) if nombre >= 1 => {}
            _ => return Err(JobError::Redis("LPUSH refusé".to_string())),
        }
        match self
            .config
            .executer(&[b"EXPIRE", cle.as_bytes(), ttl.as_bytes()])
            .await?
        {
            Reponse::Entier(1) => Ok(()),
            _ => Err(JobError::Redis("EXPIRE refusé".to_string())),
        }
    }

    /// Tire le prochain job de la file du tenant (`RPOP`) et vérifie son
    /// payload : un tenant invalide échoue en [`JobError::TenantInvalide`], un
    /// tenant différent de celui de la file en [`JobError::TenantIncoherent`].
    pub async fn tirer(
        &self,
        tenant_id: TenantId,
        file: &str,
    ) -> Result<Option<TenantJob>, JobError> {
        let cle = Self::cle_file(tenant_id, file)?;
        let charge = match self.config.executer(&[b"RPOP", cle.as_bytes()]).await? {
            Reponse::Bulk(Some(charge)) => charge,
            Reponse::Bulk(None) => return Ok(None),
            _ => return Err(JobError::Redis("réponse RPOP inattendue".to_string())),
        };
        let job = TenantJob::depuis_json(&charge)?;
        if job.tenant_id != tenant_id {
            return Err(JobError::TenantIncoherent);
        }
        Ok(Some(job))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redis::test_support::FakeRedis;

    #[test]
    fn un_job_se_relit_avec_son_tenant() {
        let tenant = TenantId::new();
        let job = TenantJob::nouveau(
            tenant,
            "notifications.email",
            json!({"document_id": "doc-1", "destinataire": "eleve"}),
        )
        .expect("job valide");
        assert_eq!(job.id.get_version_num(), 7);
        let relu = TenantJob::depuis_json(&job.vers_json()).expect("relecture");
        assert_eq!(relu, job);
        assert_eq!(relu.tenant_id, tenant);
        let brut: Value = serde_json::from_slice(&job.vers_json()).expect("JSON");
        assert_eq!(brut["tenant_id"], tenant.to_string());
    }

    #[test]
    fn un_job_au_tenant_absent_ou_invalide_est_rejete() {
        let tenant = TenantId::new();
        let id = Uuid::now_v7();
        let valide = json!({
            "id": id.to_string(),
            "tenant_id": tenant.to_string(),
            "kind": "notifications.email",
            "payload": {},
        });
        let cas: Vec<(Value, JobError)> = vec![
            (
                json!({"id": id.to_string(), "kind": "notifications.email", "payload": {}}),
                JobError::TenantInvalide,
            ),
            (
                json!({"id": id.to_string(), "tenant_id": "", "kind": "notifications.email", "payload": {}}),
                JobError::TenantInvalide,
            ),
            (
                json!({"id": id.to_string(), "tenant_id": "pas-un-uuid", "kind": "notifications.email", "payload": {}}),
                JobError::TenantInvalide,
            ),
            (
                json!({"id": id.to_string(), "tenant_id": 42, "kind": "notifications.email", "payload": {}}),
                JobError::TenantInvalide,
            ),
            (
                json!({"id": id.to_string(), "tenant_id": tenant.to_string(), "kind": "Type Majuscule", "payload": {}}),
                JobError::TypeInvalide,
            ),
            (
                json!({"tenant_id": tenant.to_string(), "kind": "notifications.email", "payload": {}}),
                JobError::FormatInvalide,
            ),
            (
                json!({"id": "pas-un-uuid", "tenant_id": tenant.to_string(), "kind": "notifications.email", "payload": {}}),
                JobError::FormatInvalide,
            ),
        ];
        for (valeur, attendu) in cas {
            let octets = valeur.to_string();
            assert_eq!(
                TenantJob::depuis_json(octets.as_bytes()),
                Err(attendu),
                "payload mal accepté : {valeur}"
            );
        }
        assert_eq!(
            TenantJob::depuis_json(b"pas du json"),
            Err(JobError::FormatInvalide)
        );
        assert!(TenantJob::depuis_json(valide.to_string().as_bytes()).is_ok());
        for kind in ["", "Majuscule", "1debut", "avec espace", "trop:deux-points"] {
            assert_eq!(
                TenantJob::nouveau(tenant, kind, json!({})),
                Err(JobError::TypeInvalide),
                "type invalide accepté : {kind:?}"
            );
        }
        assert_eq!(
            TenantJob::nouveau(tenant, &"a".repeat(65), json!({})),
            Err(JobError::TypeInvalide)
        );
    }

    #[tokio::test]
    async fn la_file_est_prefixee_expirante_et_cloisonnee_par_tenant() {
        let faux = FakeRedis::demarrer().await;
        let file = TenantQueue::depuis_url(&faux.url()).expect("file");
        let tenant_a = TenantId::new();
        let tenant_b = TenantId::new();
        let job = TenantJob::nouveau(
            tenant_a,
            "notifications.email",
            json!({"document_id": "doc-1"}),
        )
        .expect("job");

        file.publier(tenant_a, "notifications", &job, 300)
            .await
            .expect("publication");
        let cle_a = scope::cache_key(tenant_a, "jobs:notifications").expect("clé");
        assert!(cle_a.starts_with(&format!("t:{tenant_a}:jobs:")));
        let commandes = faux.commandes();
        assert!(commandes.iter().any(|commande| {
            commande
                == &vec![
                    "LPUSH".to_string(),
                    cle_a.clone(),
                    String::from_utf8(job.vers_json()).expect("UTF-8"),
                ]
        }));
        assert!(commandes.iter().any(|commande| {
            commande == &vec!["EXPIRE".to_string(), cle_a.clone(), "300".to_string()]
        }));
        assert_eq!(faux.expiration(&cle_a), Some(300));

        assert_eq!(
            file.tirer(tenant_b, "notifications")
                .await
                .expect("tirage B"),
            None,
            "le tenant B ne doit pas voir les jobs du tenant A"
        );
        assert_eq!(
            file.tirer(tenant_a, "notifications")
                .await
                .expect("tirage A"),
            Some(job)
        );
        assert_eq!(
            file.tirer(tenant_a, "notifications")
                .await
                .expect("file vide"),
            None
        );
    }

    #[tokio::test]
    async fn un_job_au_tenant_forge_ou_invalide_est_rejete() {
        let faux = FakeRedis::demarrer().await;
        let file = TenantQueue::depuis_url(&faux.url()).expect("file");
        let tenant_a = TenantId::new();
        let tenant_b = TenantId::new();

        let job_a = TenantJob::nouveau(tenant_a, "notifications.email", json!({})).expect("job");
        assert_eq!(
            file.publier(tenant_b, "notifications", &job_a, 300).await,
            Err(JobError::TenantIncoherent),
            "publication vers un autre tenant refusée"
        );
        assert_eq!(
            file.publier(tenant_a, "notifications", &job_a, 0).await,
            Err(JobError::TtlInvalide {
                max_secondes: FILE_TTL_MAX_SECONDES
            })
        );
        assert_eq!(
            file.publier(tenant_a, "File/Majuscule", &job_a, 300).await,
            Err(JobError::FileInvalide)
        );
        assert!(
            faux.commandes().is_empty(),
            "aucune commande ne doit partir pour un job refusé"
        );

        let cle_a = scope::cache_key(tenant_a, "jobs:notifications").expect("clé");
        let forge_b = TenantJob::nouveau(tenant_b, "notifications.email", json!({}))
            .expect("job")
            .vers_json();
        faux.pousser_liste_brute(&cle_a, &forge_b);
        assert_eq!(
            file.tirer(tenant_a, "notifications").await,
            Err(JobError::TenantIncoherent)
        );

        let sans_tenant = json!({
            "id": Uuid::now_v7().to_string(),
            "kind": "notifications.email",
            "payload": {},
        })
        .to_string();
        faux.pousser_liste_brute(&cle_a, sans_tenant.as_bytes());
        assert_eq!(
            file.tirer(tenant_a, "notifications").await,
            Err(JobError::TenantInvalide)
        );

        let tenant_invalide = json!({
            "id": Uuid::now_v7().to_string(),
            "tenant_id": "pas-un-uuid",
            "kind": "notifications.email",
            "payload": {},
        })
        .to_string();
        faux.pousser_liste_brute(&cle_a, tenant_invalide.as_bytes());
        assert_eq!(
            file.tirer(tenant_a, "notifications").await,
            Err(JobError::TenantInvalide)
        );
    }

    #[test]
    fn les_erreurs_n_exposent_aucune_donnee_du_payload() {
        let tenant = TenantId::new();
        let valeur = json!({
            "id": Uuid::now_v7().to_string(),
            "tenant_id": "secret-tenant-invalide",
            "kind": "notifications.email",
            "payload": {"secret": "contenu-confidentiel"},
        });
        let erreur =
            TenantJob::depuis_json(valeur.to_string().as_bytes()).expect_err("tenant invalide");
        let message = erreur.to_string();
        assert!(!message.contains("secret"));
        assert!(!message.contains("contenu-confidentiel"));
        let _ = tenant;
    }
}
