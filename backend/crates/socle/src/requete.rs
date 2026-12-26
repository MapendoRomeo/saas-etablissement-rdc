//! Outils communs des handlers métier : acteur authentifié, transaction
//! cloisonnée, erreurs d'API, corps JSON et pagination.
//!
//! Un handler type :
//!
//! ```ignore
//! pub async fn lister(
//!     acteur: Acteur,
//!     State(etat): State<AppState>,
//!     Query(p): Query<Pagination>,
//! ) -> Resultat {
//!     let mut op = acteur.ouvrir(&etat, "academic.class.read").await?;
//!     let classes = sqlx::query_as::<_, Classe>("SELECT …")
//!         .bind(acteur.tenant_id())
//!         .fetch_all(&mut *op)
//!         .await?;
//!     op.valider().await?;
//!     Ok(Json(page(classes, total, &p)).into_response())
//! }
//! ```
//!
//! Un retour anticipé par `?` abandonne la transaction : PostgreSQL l'annule
//! et réinitialise le contexte du tenant (voir [`tenant_db::TenantTx`]).

use std::borrow::Cow;
use std::future::Future;
use std::ops::{Deref, DerefMut};

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use iam::DroitsActeur;
use kernel::texte::normaliser;
use kernel::{TenantId, UserId};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use tenant_db::TenantTx;
use uuid::Uuid;

use crate::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use crate::notifier::Notification;
use crate::observability::{RequestContext, generate_request_id};
use crate::perimetre::Perimetre;
use crate::session::{ContexteSession, valider_bearer};
use crate::state::AppState;

tokio::task_local! {
    static CONTEXTE: RequestContext;
}

/// Exécute la requête en rendant son contexte accessible aux erreurs d'API
/// (appelé par le middleware d'observabilité).
pub async fn avec_contexte<F: Future>(contexte: RequestContext, futur: F) -> F::Output {
    CONTEXTE.scope(contexte, futur).await
}

pub(crate) fn contexte_courant() -> RequestContext {
    CONTEXTE
        .try_with(Clone::clone)
        .unwrap_or_else(|_| RequestContext {
            request_id: generate_request_id(),
            trace_id: String::new(),
            ip: None,
            appareil: None,
        })
}

pub type Resultat<T = Response> = Result<T, ErreurApi>;

/// Erreur renvoyée au client dans l'enveloppe stable `{ code, message,
/// details, request_id, trace_id }` (architecture § 9.2). Ne contient jamais
/// de détail technique.
#[derive(Debug)]
pub struct ErreurApi(Box<Contenu>);

#[derive(Debug)]
enum Contenu {
    Metier {
        statut: StatusCode,
        code: Cow<'static, str>,
        message: Cow<'static, str>,
        details: Vec<String>,
        donnees: Option<Value>,
    },
    Interne,
    Reponse(Response),
}

impl ErreurApi {
    pub fn nouvelle(
        statut: StatusCode,
        code: impl Into<Cow<'static, str>>,
        message: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self(Box::new(Contenu::Metier {
            statut,
            code: code.into(),
            message: message.into(),
            details: Vec::new(),
            donnees: None,
        }))
    }

    /// `404`, aussi pour une ressource d'un autre établissement ou hors du
    /// périmètre de l'acteur : son existence n'est pas révélée.
    pub fn introuvable(message: impl Into<Cow<'static, str>>) -> Self {
        Self::nouvelle(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }

    pub fn interdit() -> Self {
        Self::nouvelle(
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            "Vous n'avez pas la permission requise pour cette action.",
        )
    }

    pub fn conflit(
        code: impl Into<Cow<'static, str>>,
        message: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::nouvelle(StatusCode::CONFLICT, code, message)
    }

    /// Concurrence optimiste : la ressource a changé depuis sa lecture.
    pub fn version_perimee() -> Self {
        Self::conflit(
            "VERSION_CONFLICT",
            "Cet élément a été modifié entre-temps. Rechargez-le avant de réessayer.",
        )
    }

    /// Règle métier non respectée (`422`), avec un code stable.
    pub fn regle(
        code: impl Into<Cow<'static, str>>,
        message: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::nouvelle(StatusCode::UNPROCESSABLE_ENTITY, code, message)
    }

    /// Saisie invalide (`422 VALIDATION_ERROR`). Chaque détail suit le format
    /// `champ : message`, que les clients rattachent au champ.
    pub fn validation(details: Vec<String>) -> Self {
        Self::regle("VALIDATION_ERROR", "Certaines informations sont invalides.")
            .avec_details(details)
    }

    pub fn avec_details(mut self, nouveaux: Vec<String>) -> Self {
        if let Contenu::Metier { details, .. } = &mut *self.0 {
            *details = nouveaux;
        }
        self
    }

    /// Ajoute un objet `data` à la réponse (ex. valeur serveur d'un conflit).
    pub fn avec_donnees(mut self, valeur: Value) -> Self {
        if let Contenu::Metier { donnees, .. } = &mut *self.0 {
            *donnees = Some(valeur);
        }
        self
    }

    /// `500` générique ; la cause n'est écrite que dans les journaux.
    pub fn interne(cause: &dyn std::fmt::Display) -> Self {
        let contexte = contexte_courant();
        tracing::error!(
            request_id = %contexte.request_id,
            trace_id = %contexte.trace_id,
            error = %cause,
            "module_internal_error"
        );
        Self(Box::new(Contenu::Interne))
    }

    /// Traduit la violation d'une contrainte nommée en erreur métier ; toute
    /// autre erreur suit la conversion générique.
    pub fn contrainte(erreur: sqlx::Error, regles: &[(&str, &'static str, &'static str)]) -> Self {
        let nom = erreur
            .as_database_error()
            .and_then(|bd| bd.constraint())
            .unwrap_or_default();
        match regles.iter().find(|(contrainte, _, _)| *contrainte == nom) {
            Some((_, code, message)) => Self::conflit(*code, *message),
            None => erreur.into(),
        }
    }

    /// Code stable de l'erreur (tests et décisions des handlers).
    pub fn code(&self) -> &str {
        match &*self.0 {
            Contenu::Metier { code, .. } => code,
            Contenu::Interne => "INTERNAL_ERROR",
            Contenu::Reponse(_) => "",
        }
    }
}

impl From<sqlx::Error> for ErreurApi {
    fn from(erreur: sqlx::Error) -> Self {
        if matches!(erreur, sqlx::Error::RowNotFound) {
            return Self::introuvable("Élément introuvable.");
        }
        let code = erreur
            .as_database_error()
            .and_then(|bd| bd.code())
            .map(|code| code.into_owned());
        match code.as_deref() {
            Some("23505") => Self::conflit("ALREADY_EXISTS", "Cet élément existe déjà."),
            Some("23503") => Self::conflit(
                "REFERENCE_CONFLICT",
                "Cet élément est lié à d'autres données, ou une référence n'existe pas.",
            ),
            Some("23514" | "23502" | "22001" | "22003" | "22P02") => {
                tracing::warn!(error = %erreur, "contrainte_non_traduite");
                Self::regle(
                    "RULE_VIOLATION",
                    "Ces informations ne respectent pas une règle de l'établissement.",
                )
            }
            Some("23P01") => Self::conflit(
                "OVERLAP",
                "Cette période ou ce créneau en chevauche un autre.",
            ),
            Some("40001" | "40P01" | "55P03") => Self::conflit(
                "CONCURRENT_UPDATE",
                "Une autre opération est en cours sur ces données. Réessayez.",
            ),
            _ => Self::interne(&erreur),
        }
    }
}

impl From<Response> for ErreurApi {
    fn from(reponse: Response) -> Self {
        Self(Box::new(Contenu::Reponse(reponse)))
    }
}

impl IntoResponse for ErreurApi {
    fn into_response(self) -> Response {
        let contexte = contexte_courant();
        match *self.0 {
            Contenu::Reponse(reponse) => reponse,
            Contenu::Interne => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(crate::observability::internal_error_body(&contexte)),
            )
                .into_response(),
            Contenu::Metier {
                statut,
                code,
                message,
                details,
                donnees,
            } => {
                let mut corps = json!({
                    "code": code,
                    "message": message,
                    "details": details,
                    "request_id": contexte.request_id,
                    "trace_id": contexte.trace_id,
                });
                if let Some(donnees) = donnees {
                    corps["data"] = donnees;
                }
                (statut, Json(corps)).into_response()
            }
        }
    }
}

/// Un paramètre d'URL ou un corps illisible est refusé par axum en texte brut et
/// en anglais, avant tout handler : il prend ici l'enveloppe d'erreur commune.
pub async fn envelopper_refus(reponse: Response) -> Response {
    let texte_brut = reponse
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|valeur| valeur.to_str().ok())
        .is_some_and(|type_mime| type_mime.starts_with("text/plain"));
    if !texte_brut {
        return reponse;
    }
    let statut = reponse.status();
    let (code, message) = match statut {
        StatusCode::BAD_REQUEST => (
            "INVALID_PARAMETERS",
            "Un paramètre de la demande est manquant ou invalide.",
        ),
        StatusCode::UNSUPPORTED_MEDIA_TYPE => (
            "UNSUPPORTED_MEDIA_TYPE",
            "Le corps de la demande doit être au format JSON.",
        ),
        StatusCode::UNPROCESSABLE_ENTITY => (
            "VALIDATION_ERROR",
            "Le corps de la demande est incomplet ou invalide.",
        ),
        _ => return reponse,
    };
    ErreurApi::nouvelle(statut, code, message).into_response()
}

/// Utilisateur authentifié dans son établissement courant. L'extracteur
/// revalide la session en base à chaque requête.
pub struct Acteur {
    pub session: ContexteSession,
    pub contexte: RequestContext,
}

impl FromRequestParts<AppState> for Acteur {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        etat: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let contexte = parts
            .extensions
            .get::<RequestContext>()
            .cloned()
            .unwrap_or_else(contexte_courant);
        let session = valider_bearer(etat, &contexte, &parts.headers).await?;
        Ok(Self { session, contexte })
    }
}

impl Acteur {
    pub fn tenant_id(&self) -> Uuid {
        self.session.tenant_id
    }

    pub fn user_id(&self) -> Uuid {
        self.session.user_id
    }

    /// Ouvre la transaction cloisonnée et exige `permission`.
    pub async fn ouvrir<'a>(
        &'a self,
        etat: &'a AppState,
        permission: &str,
    ) -> Result<Operation<'a>, ErreurApi> {
        self.ouvrir_avec_une(etat, &[permission]).await
    }

    /// Ouvre la transaction et exige au moins une des permissions.
    pub async fn ouvrir_avec_une<'a>(
        &'a self,
        etat: &'a AppState,
        permissions: &[&str],
    ) -> Result<Operation<'a>, ErreurApi> {
        let op = self.ouvrir_membre(etat).await?;
        if permissions.iter().any(|permission| op.peut(permission)) {
            Ok(op)
        } else {
            Err(ErreurApi::interdit())
        }
    }

    /// Ouvre une opération sur une donnée commune à tout l'établissement (paie,
    /// taux de change…) : un rôle limité à certaines classes n'y accède pas,
    /// même avec la permission (US-03-03, FR-IAM-014).
    pub async fn ouvrir_etablissement<'a>(
        &'a self,
        etat: &'a AppState,
        permission: &str,
    ) -> Result<Operation<'a>, ErreurApi> {
        let mut op = self.ouvrir(etat, permission).await?;
        if op.perimetre(permission).await?.complet {
            Ok(op)
        } else {
            Err(ErreurApi::interdit())
        }
    }

    /// Ouvre la transaction pour tout membre actif, sans permission exigée :
    /// réservé aux données propres à l'utilisateur (ses notifications…).
    pub async fn ouvrir_membre<'a>(
        &'a self,
        etat: &'a AppState,
    ) -> Result<Operation<'a>, ErreurApi> {
        let mut tx = etat
            .tenant_db
            .begin(
                TenantId::from_uuid(self.session.tenant_id),
                Some(UserId::from_uuid(self.session.user_id)),
            )
            .await?;
        let droits = crate::attributions_roles::charger_droits_acteur(
            &mut tx,
            self.session.tenant_id,
            self.session.user_id,
        )
        .await?;
        Ok(Operation {
            tx,
            acteur: self,
            droits,
        })
    }
}

/// Transaction cloisonnée d'un acteur dont les droits ont été relus en base.
/// S'utilise comme une connexion (`&mut *op`) ; sans [`Operation::valider`],
/// rien n'est écrit.
pub struct Operation<'a> {
    tx: TenantTx<'a>,
    pub acteur: &'a Acteur,
    droits: DroitsActeur,
}

impl Operation<'_> {
    pub fn droits(&self) -> &DroitsActeur {
        &self.droits
    }

    pub fn peut(&self, permission: &str) -> bool {
        self.droits.permissions.contains(permission)
    }

    pub fn exiger(&self, permission: &str) -> Result<(), ErreurApi> {
        if self.peut(permission) {
            Ok(())
        } else {
            Err(ErreurApi::interdit())
        }
    }

    /// Périmètre de données accordé par `permission` : tout l'établissement,
    /// ou seulement certaines classes, certains cours ou certains élèves.
    pub async fn perimetre(&mut self, permission: &str) -> Result<Perimetre, ErreurApi> {
        let (tenant_id, user_id) = (self.acteur.tenant_id(), self.acteur.user_id());
        Ok(crate::perimetre::charger(&mut self.tx, tenant_id, user_id, permission).await?)
    }

    /// Écrit une entrée d'audit dans la transaction. L'action doit être
    /// déclarée dans `audit_matrice`.
    pub async fn auditer(
        &mut self,
        action: &str,
        ressource_type: &str,
        ressource_id: Option<Uuid>,
        avant: Option<&Value>,
        apres: Option<&Value>,
    ) -> Result<(), ErreurApi> {
        let contexte = ContexteAudit::depuis_requete(
            self.acteur.tenant_id(),
            Some(self.acteur.user_id()),
            &self.acteur.contexte,
        );
        ecrire_evenement(
            &mut self.tx,
            &contexte,
            EntreeAudit {
                action,
                ressource_type,
                ressource_id,
                avant,
                apres,
                metadata: &json!({}),
            },
        )
        .await?;
        Ok(())
    }

    /// Numéro suivant de la séquence, sans trou en cas d'annulation. `annee`
    /// est l'année calendaire portée par le numéro.
    pub async fn numero(&mut self, type_document: &str, annee: i32) -> Result<String, ErreurApi> {
        let tenant_id = self.acteur.tenant_id();
        Ok(sqlx::query_scalar("SELECT prochain_numero($1, $2, $3)")
            .bind(tenant_id)
            .bind(type_document)
            .bind(annee)
            .fetch_one(&mut *self.tx)
            .await?)
    }

    /// Dépose une notification dans la boîte des destinataires, dans la même
    /// transaction que l'événement métier.
    pub async fn notifier(
        &mut self,
        destinataires: &[Uuid],
        notification: &Notification<'_>,
    ) -> Result<u64, ErreurApi> {
        let tenant_id = self.acteur.tenant_id();
        Ok(crate::notifier::notifier(&mut self.tx, tenant_id, destinataires, notification).await?)
    }

    pub async fn valider(self) -> Result<(), ErreurApi> {
        Ok(self.tx.commit().await?)
    }
}

impl Deref for Operation<'_> {
    type Target = PgConnection;

    fn deref(&self) -> &Self::Target {
        &self.tx
    }
}

impl DerefMut for Operation<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.tx
    }
}

/// Corps JSON typé, avec des refus en français dans l'enveloppe d'erreur.
pub struct Corps<T>(pub T);

impl<T, S> FromRequest<S> for Corps<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ErreurApi;

    async fn from_request(requete: Request, etat: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(requete, etat).await {
            Ok(Json(valeur)) => Ok(Self(valeur)),
            Err(rejet) => Err(refus_json(&rejet)),
        }
    }
}

fn refus_json(rejet: &JsonRejection) -> ErreurApi {
    match rejet {
        JsonRejection::JsonDataError(erreur) => {
            // serde cite le champ fautif entre accents graves.
            let texte = erreur.body_text();
            let champ = texte.split('`').nth(1).unwrap_or("requête").to_string();
            ErreurApi::validation(vec![format!("{champ} : valeur manquante ou invalide.")])
        }
        JsonRejection::MissingJsonContentType(_) => ErreurApi::nouvelle(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "UNSUPPORTED_MEDIA_TYPE",
            "La requête doit être au format JSON.",
        ),
        autre if autre.status() == StatusCode::PAYLOAD_TOO_LARGE => ErreurApi::nouvelle(
            StatusCode::PAYLOAD_TOO_LARGE,
            "PAYLOAD_TOO_LARGE",
            "La requête est trop volumineuse.",
        ),
        _ => ErreurApi::nouvelle(
            StatusCode::BAD_REQUEST,
            "INVALID_JSON",
            "La requête n'est pas un document JSON valide.",
        ),
    }
}

/// Pagination par page (`?page=1&page_size=25`, 100 au plus). À extraire avec
/// son propre `Query<Pagination>`, à côté du `Query` des filtres : `flatten`
/// casse la lecture des nombres dans une chaîne de requête.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Pagination {
    #[serde(default = "premiere_page")]
    pub page: i64,
    #[serde(default = "taille_par_defaut")]
    pub page_size: i64,
}

const fn premiere_page() -> i64 {
    1
}

const fn taille_par_defaut() -> i64 {
    25
}

/// Éléments d'une page, au plus (US-25-01).
const TAILLE_MAX: i64 = 100;

/// Pagination des listes qui ont d'abord rendu tout : sans `page_size`, elles
/// rendent cent éléments et non vingt-cinq, car des téléphones déjà installés
/// les lisent sans rien demander.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PaginationLarge {
    #[serde(default = "premiere_page")]
    page: i64,
    #[serde(default = "taille_maximale")]
    page_size: i64,
}

const fn taille_maximale() -> i64 {
    TAILLE_MAX
}

impl From<PaginationLarge> for Pagination {
    fn from(PaginationLarge { page, page_size }: PaginationLarge) -> Self {
        Self { page, page_size }
    }
}

impl Pagination {
    pub fn limite(&self) -> i64 {
        self.page_size.clamp(1, TAILLE_MAX)
    }

    pub fn decalage(&self) -> i64 {
        (self.page.clamp(1, 1_000_000) - 1) * self.limite()
    }
}

/// Enveloppe des listes paginées : `{ items, page, page_size, total }`.
pub fn page<T: Serialize>(items: Vec<T>, total: i64, pagination: &Pagination) -> Value {
    json!({
        "items": items,
        "page": pagination.page.clamp(1, 1_000_000),
        "page_size": pagination.limite(),
        "total": total,
    })
}

/// Mots d'une recherche, sans casse ni accents, pour [`contient_les_mots!`].
/// Vide : pas de filtre.
pub fn mots_recherche(saisie: Option<&str>) -> Vec<String> {
    normaliser(saisie.unwrap_or_default())
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Condition SQL : le texte contient chaque mot du paramètre `text[]`, dans
/// n'importe quel ordre, sans casse ni accents. Elle lit chaque ligne : pour une
/// liste d'une école ou de la plateforme, pas pour une table qui grossit.
/// Les capitales accentuées sont nommées : `lower` les laisse telles quelles
/// dans une base de locale `C`.
#[macro_export]
macro_rules! contient_les_mots {
    ($texte:literal, $mots:literal) => {
        concat!(
            "NOT EXISTS (SELECT 1 FROM unnest(",
            $mots,
            "::text[]) mot WHERE strpos(replace(replace(translate(lower(",
            $texte,
            "), 'ÀÁÂÃÄÅÇÈÉÊËÌÍÎÏÑÒÓÔÕÖÙÚÛÜÝŸŒÆàáâãäåçèéêëìíîïñòóôõöùúûüýÿ',
                 'aaaaaaceeeeiiiinooooouuuuyyœæaaaaaaceeeeiiiinooooouuuuyy'),
                 'œ', 'oe'), 'æ', 'ae'), mot) = 0)"
        )
    };
}

#[cfg(test)]
mod tests {
    use axum::extract::Query;

    use super::*;

    #[test]
    fn la_pagination_est_bornee() {
        let excessive = Pagination {
            page: 3,
            page_size: 5_000,
        };
        assert_eq!((excessive.limite(), excessive.decalage()), (100, 200));
        let nulle = Pagination {
            page: -4,
            page_size: 0,
        };
        assert_eq!((nulle.limite(), nulle.decalage()), (1, 0));
    }

    #[test]
    fn une_liste_autrefois_complete_rend_cent_elements_sans_page_size() {
        let lire = |requete: &str| {
            let uri = format!("/liste?{requete}").parse().expect("adresse");
            let Query(large) = Query::<PaginationLarge>::try_from_uri(&uri).expect("lecture");
            let pagination = Pagination::from(large);
            (pagination.limite(), pagination.decalage())
        };
        assert_eq!(lire(""), (100, 0));
        assert_eq!(lire("page=2"), (100, 100));
        assert_eq!(lire("page=3&page_size=20"), (20, 40));
        assert_eq!(lire("page_size=1000"), (100, 0));
    }

    #[test]
    fn une_recherche_se_decoupe_en_mots_sans_accents() {
        assert_eq!(
            mots_recherche(Some("  Élodie  N'Goma ")),
            ["elodie", "n", "goma"]
        );
        assert!(mots_recherche(Some(" - ")).is_empty());
        assert!(mots_recherche(None).is_empty());
    }

    #[tokio::test]
    async fn une_erreur_porte_l_identifiant_de_la_requete_sans_detail_technique() {
        let contexte = RequestContext {
            request_id: "req_test".into(),
            trace_id: "trace".into(),
            ip: None,
            appareil: None,
        };
        let reponse = avec_contexte(contexte, async {
            ErreurApi::from(sqlx::Error::PoolTimedOut).into_response()
        })
        .await;
        assert_eq!(reponse.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX)
            .await
            .expect("corps");
        let corps: Value = serde_json::from_slice(&octets).expect("JSON");
        assert_eq!(corps["code"], "INTERNAL_ERROR");
        assert_eq!(corps["request_id"], "req_test");
        assert!(!corps.to_string().contains("pool"));
    }
}
