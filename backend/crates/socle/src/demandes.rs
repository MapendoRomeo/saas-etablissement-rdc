//! Une école demande elle-même son inscription, la plateforme tranche (FR-SAAS-001 à
//! 003, UC-SAS-001 et 002, UX-PLT-01 à 03).
//!
//! Sans compte :
//! - `POST /api/v1/school-applications` dépose une demande et rend sa référence. La
//!   réponse et son délai sont les mêmes que l'école ou l'adresse soit déjà connue ou
//!   non, et que la demande soit gardée ou non : cinq par heure et par adresse IP, trois
//!   par jour et par adresse e-mail, rien si le champ piège est rempli. L'accusé de
//!   réception ne reprend aucun texte saisi : sinon, il servirait à écrire à des tiers.
//!   Un envoi répété avec la même `Idempotency-Key` rend la même référence et ne garde
//!   rien de plus.
//! - `GET /api/v1/school-applications/{token}` dit où en est la demande. Le jeton ne part
//!   que par e-mail ; seul son hachage est en base.
//! - `POST /api/v1/school-applications/{token}/reply` répond à ce que demande une mise en
//!   attente : la demande revient parmi celles à traiter.
//! - `POST /api/v1/school-applications/resend` renvoie le lien de suivi à qui donne la
//!   référence et l'adresse de la demande : trois fois au plus, à deux minutes d'écart. La
//!   réponse ne dit jamais si elles vont ensemble.
//!
//! Plateforme (`saas.tenant.read`, puis `saas.tenant.approve` et une identité
//! confirmée) :
//! - `GET /api/v1/platform/applications` et `/{application_id}` : les demandes, avec les
//!   écoles et les autres demandes qui leur ressemblent.
//! - `POST /api/v1/platform/applications/{application_id}/accept|refuse|hold` : la
//!   demande est verrouillée d'abord ; une seule décision passe, et une demande acceptée
//!   ou refusée ne change plus. Accepter crée l'école comme à la main
//!   ([`NouvelEtablissement`]), dans la même transaction.
//!
//! La table `school_applications` (migration 0065) n'appartient à aucune école. Une
//! demande à laquelle la plateforme a répondu s'efface après [`CONSERVATION_JOURS`].

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use iam::{DEFAULT_EXPIRATION_HOURS, EmailError, hash_token, hmac_sha256, normalize_email};
use kernel::{TenantId, UserId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use tenant_db::rate_limit::DecisionDebit;
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use crate::audit_matrice::{
    ACTION_APPLICATION_ACCEPTED, ACTION_APPLICATION_HELD, ACTION_APPLICATION_REFUSED,
};
use crate::contient_les_mots;
use crate::email_verification::url_web_publique;
use crate::idempotence::CleIdempotence;
use crate::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use crate::mail::{DELAI_REPONSE, ENVOIS, MessageEmail, expedier};
use crate::mfa::valider_jeton_step_up;
use crate::observability::RequestContext;
use crate::plateforme::{
    NouvelEtablissement, TAILLE_MOTIF_MAX, TAILLE_MOTIF_MIN, exiger_permission_globale,
    normaliser_domaine,
};
use crate::requete::{Acteur, Corps, ErreurApi, Pagination, Resultat, mots_recherche, page};
use crate::state::AppState;

const PERMISSION_LIRE: &str = "saas.tenant.read";
const PERMISSION_TRANCHER: &str = "saas.tenant.approve";

/// Demandes complètes reçues d'une adresse IP en une heure.
const PAR_ADRESSE_IP: u32 = 5;
const FENETRE_SECONDES: u32 = 3_600;
/// Demandes gardées pour une adresse e-mail en vingt-quatre heures.
const PAR_ADRESSE_EMAIL: i32 = 3;
/// Messages portant un lien de suivi, par demande : l'accusé et trois renvois.
const ENVOIS_DU_LIEN: i32 = 4;
const MINUTES_ENTRE_ENVOIS: i32 = 2;
/// Une demande acceptée ou refusée, ou mise en attente et restée sans réponse, s'efface
/// ensuite : elle porte des données personnelles, et l'école créée garde sa trace dans son
/// journal.
pub const CONSERVATION_JOURS: i32 = 90;

/// Texte libre : ce que la personne ajoute à sa demande, ou sa réponse.
const TAILLE_MESSAGE_MAX: usize = 1_000;

const NIVEAUX: [&str; 3] = ["maternelle", "primaire", "secondaire"];
const STATUTS: [&str; 4] = ["received", "on_hold", "accepted", "refused"];
/// Les vingt-six provinces, comme les propose le site.
const PROVINCES: [&str; 26] = [
    "Bas-Uele",
    "Équateur",
    "Haut-Katanga",
    "Haut-Lomami",
    "Haut-Uele",
    "Ituri",
    "Kasaï",
    "Kasaï-Central",
    "Kasaï-Oriental",
    "Kinshasa",
    "Kongo-Central",
    "Kwango",
    "Kwilu",
    "Lomami",
    "Lualaba",
    "Mai-Ndombe",
    "Maniema",
    "Mongala",
    "Nord-Kivu",
    "Nord-Ubangi",
    "Sankuru",
    "Sud-Kivu",
    "Sud-Ubangi",
    "Tanganyika",
    "Tshopo",
    "Tshuapa",
];
/// Sans 0, 1, I, L ni O : une référence se dicte au téléphone.
const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// Référence d'une demande, `K7QM-2XRT`, tirée de la clé de l'envoi. Répété après une
/// coupure, l'envoi garde sa clé, donc sa référence, que la demande ait été gardée ou non.
fn reference_de(cle: &str, email: &str) -> String {
    let hasard = Sha256::digest(format!("{cle}\n{email}"));
    let mut reference: String = hasard[..8]
        .iter()
        .map(|octet| char::from(ALPHABET[usize::from(*octet) % ALPHABET.len()]))
        .collect();
    reference.insert(4, '-');
    reference
}

/// Référence recopiée à la main : ni la casse, ni les espaces, ni les tirets ne comptent.
fn lire_reference(saisie: &str) -> Option<String> {
    let mut reference = saisie
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    if reference.len() != 8 || !reference.bytes().all(|signe| ALPHABET.contains(&signe)) {
        return None;
    }
    reference.insert(4, '-');
    Some(reference)
}

/// Jeton du lien de suivi. Tiré du secret du serveur, il se recalcule au lieu de se
/// garder : chaque message porte le même lien, et la base n'en a que le hachage.
fn jeton_de_suivi(secret: &[u8], reference: &str, email: &str) -> String {
    let demande = format!("demande-ecole\n{reference}\n{email}");
    hex::encode(hmac_sha256(secret, demande.as_bytes()))
}

// ---------------------------------------------------------------- sans compte

#[derive(Debug, Deserialize)]
pub struct SaisieDemande {
    school_name: String,
    /// Un ou plusieurs de `maternelle`, `primaire`, `secondaire`.
    levels: Vec<String>,
    /// Une des vingt-six provinces.
    province: String,
    city: String,
    address: String,
    /// Nombre d'élèves, même approximatif.
    student_estimate: i32,
    contact_name: String,
    /// Fonction de la personne dans l'école.
    contact_role: String,
    contact_email: String,
    contact_phone: String,
    /// Facultatif : ce que la personne veut ajouter, 1 000 caractères au plus.
    #[serde(default)]
    message: String,
    /// La personne accepte que ses réponses servent à étudier sa demande.
    consent: bool,
    /// Champ invisible : une personne le laisse vide, un robot le remplit.
    #[serde(default)]
    website: String,
}

/// Saisie contrôlée, telle qu'elle est gardée.
struct Depot {
    ecole: String,
    niveaux: Vec<&'static str>,
    province: &'static str,
    ville: String,
    adresse: String,
    effectif: i32,
    nom: String,
    fonction: String,
    email: String,
    telephone: String,
    message: Option<String>,
}

/// Retire les signes qui ne se voient pas : ils feraient passer un nom vide pour un nom, ou
/// retourneraient le sens de lecture d'une ligne. Un carnet d'adresses en entoure aussi les
/// numéros qu'on y copie.
fn visible(saisie: &str) -> String {
    saisie
        .chars()
        .filter(|signe| {
            !matches!(
                signe,
                '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{feff}'
            )
        })
        .collect()
}

/// Adresse à qui répondre. [`normalize_email`] laisse passer un caractère nul, que la base
/// refuse, et `<a@b.cd>` ou `a@b.cd;`, à qui aucun message n'arriverait alors que la page
/// en annonce un.
fn lire_adresse(saisie: &str) -> Result<String, EmailError> {
    let adresse = normalize_email(&visible(saisie))?;
    let simple = |signe: char| signe.is_alphanumeric() || "@._+-'".contains(signe);
    if adresse.chars().all(simple) {
        Ok(adresse)
    } else {
        Err(EmailError::Format)
    }
}

/// Texte libre, sur plusieurs lignes ; `None` s'il est vide.
fn texte_libre(saisie: &str) -> Result<Option<String>, String> {
    let texte = visible(saisie).trim().replace("\r\n", "\n");
    if texte.chars().count() > TAILLE_MESSAGE_MAX {
        return Err(format!("{TAILLE_MESSAGE_MAX} caractères au maximum."));
    }
    if texte
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err("Ce texte contient un signe illisible.".to_string());
    }
    Ok(Some(texte).filter(|texte| !texte.is_empty()))
}

/// Neuf à quinze chiffres, et seulement ce qui s'écrit entre eux.
fn est_un_telephone(texte: &str) -> bool {
    let chiffres = texte.bytes().filter(u8::is_ascii_digit).count();
    (9..=15).contains(&chiffres)
        && texte
            .chars()
            .all(|c| c.is_ascii_digit() || " +-./()".contains(c))
}

impl SaisieDemande {
    /// Tous les défauts à la fois, chacun sur son champ.
    fn controler(&self) -> Result<Depot, ErreurApi> {
        let mut details = Vec::new();
        // Sur une ligne et sans caractère de contrôle : ces textes s'affichent tels quels.
        let mut ligne = |champ: &str, saisie: &str, min: usize, max: usize, defaut: &str| {
            let saisie = visible(saisie);
            let texte = saisie.split_whitespace().collect::<Vec<_>>().join(" ");
            let longueur = texte.chars().count();
            if longueur > max {
                details.push(format!("{champ} : {max} caractères au maximum."));
            } else if longueur < min
                || !texte.chars().any(char::is_alphanumeric)
                || texte.chars().any(char::is_control)
            {
                details.push(format!("{champ} : {defaut}"));
            }
            texte
        };
        let ecole = ligne(
            "school_name",
            &self.school_name,
            2,
            200,
            "Indiquez le nom de l'école.",
        );
        let ville = ligne(
            "city",
            &self.city,
            2,
            100,
            "Indiquez la ville ou le territoire.",
        );
        let adresse = ligne("address", &self.address, 5, 300, "Indiquez l'adresse.");
        let nom = ligne(
            "contact_name",
            &self.contact_name,
            2,
            150,
            "Indiquez votre nom complet.",
        );
        let fonction = ligne(
            "contact_role",
            &self.contact_role,
            2,
            100,
            "Indiquez votre fonction dans l'école.",
        );
        let telephone = ligne(
            "contact_phone",
            &self.contact_phone,
            1,
            30,
            "Indiquez votre numéro de téléphone.",
        );
        if !telephone.is_empty() && !est_un_telephone(&telephone) {
            details.push(
                "contact_phone : Numéro invalide. Exemple : 0812 345 678 ou +243 812 345 678."
                    .to_string(),
            );
        }
        let email = lire_adresse(&self.contact_email)
            .map_err(|erreur| details.push(format!("contact_email : {erreur}")))
            .unwrap_or_default();
        let niveaux: Vec<&'static str> = NIVEAUX
            .into_iter()
            .filter(|niveau| self.levels.iter().any(|choisi| choisi == niveau))
            .collect();
        if niveaux.is_empty() || self.levels.iter().any(|n| !NIVEAUX.contains(&n.as_str())) {
            details.push("levels : Choisissez au moins un niveau.".to_string());
        }
        let province = PROVINCES
            .into_iter()
            .find(|province| *province == self.province.trim())
            .unwrap_or_default();
        if province.is_empty() {
            details.push("province : Choisissez la province.".to_string());
        }
        if !(1..=50_000).contains(&self.student_estimate) {
            details.push(
                "student_estimate : Indiquez un nombre d'élèves, entre 1 et 50 000.".to_string(),
            );
        }
        let message = texte_libre(&self.message)
            .map_err(|defaut| details.push(format!("message : {defaut}")))
            .unwrap_or_default();
        if !self.consent {
            details.push("consent : Votre accord est nécessaire pour étudier la demande.".into());
        }
        if !details.is_empty() {
            return Err(ErreurApi::validation(details));
        }
        Ok(Depot {
            ecole,
            niveaux,
            province,
            ville,
            adresse,
            effectif: self.student_estimate,
            nom,
            fonction,
            email,
            telephone,
            message,
        })
    }
}

/// Compte ce geste pour l'adresse IP du visiteur ; refus `429` au-delà de la limite.
async fn admettre(
    etat: &AppState,
    contexte: &RequestContext,
    geste: &str,
) -> Result<(), ErreurApi> {
    let ip = contexte.ip.as_deref().unwrap_or("inconnue");
    let cle = format!("rl:ip:{}:{geste}", hash_token(ip));
    let decision = etat
        .garde_fous
        .limiteur
        .verifier(&cle, PAR_ADRESSE_IP, FENETRE_SECONDES)
        .await;
    match decision {
        Ok(DecisionDebit::Autorise { .. }) => Ok(()),
        Ok(DecisionDebit::Refuse {
            retry_after_secondes,
        }) => {
            let mut refus = ErreurApi::nouvelle(
                StatusCode::TOO_MANY_REQUESTS,
                "TOO_MANY_REQUESTS",
                "Trop de demandes sont parties de cette connexion. Réessayez dans une heure.",
            )
            .into_response();
            refus.headers_mut().insert(
                header::RETRY_AFTER,
                HeaderValue::from(retry_after_secondes.max(1)),
            );
            Err(refus.into())
        }
        // Redis n'est pas autoritaire (ADR-005) : une panne ne ferme pas l'inscription.
        Err(erreur) => {
            tracing::warn!(
                request_id = %contexte.request_id,
                error = %erreur,
                "demande_ecole_limite_indisponible"
            );
            Ok(())
        }
    }
}

/// `POST /api/v1/school-applications` — dépose une demande d'inscription, sans compte.
/// Même réponse, dans le même délai, que l'école ou l'adresse soit déjà connue ou non ;
/// l'accusé de réception, avec le lien de suivi, part après elle. `Idempotency-Key`,
/// facultative, protège d'un envoi répété.
pub async fn deposer(
    State(etat): State<AppState>,
    Extension(contexte): Extension<RequestContext>,
    cle: Result<CleIdempotence, ErreurApi>,
    Corps(saisie): Corps<SaisieDemande>,
) -> Resultat {
    let debut = Instant::now();
    let depot = saisie.controler()?;
    admettre(&etat, &contexte, "demandes-ecole").await?;

    let cle = cle.map_or_else(|_| Uuid::new_v4().to_string(), |CleIdempotence(cle)| cle);
    let reference = reference_de(&cle, &depot.email);
    if saisie.website.trim().is_empty() {
        garder(&etat, &contexte, &depot, &reference).await?;
    } else {
        tracing::info!(request_id = %contexte.request_id, "demande_ecole_champ_piege");
    }
    sleep_until(debut + DELAI_REPONSE).await;
    Ok((StatusCode::CREATED, Json(json!({ "reference": reference }))).into_response())
}

/// Garde la demande et confie l'envoi de son accusé, sauf si elle l'est déjà ou si
/// l'adresse e-mail en a trop déposé.
async fn garder(
    etat: &AppState,
    contexte: &RequestContext,
    depot: &Depot,
    reference: &str,
) -> Result<(), ErreurApi> {
    let jeton = jeton_de_suivi(etat.auth.secret(), reference, &depot.email);
    let issue: String = sqlx::query_scalar(
        "SELECT saas_deposer_demande($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                                     $14, $15)",
    )
    .bind(Uuid::now_v7())
    .bind(reference)
    .bind(hash_token(&jeton))
    .bind(&depot.ecole)
    .bind(&depot.niveaux)
    .bind(depot.province)
    .bind(&depot.ville)
    .bind(&depot.adresse)
    .bind(depot.effectif)
    .bind(&depot.nom)
    .bind(&depot.fonction)
    .bind(&depot.email)
    .bind(&depot.telephone)
    .bind(&depot.message)
    .bind(PAR_ADRESSE_EMAIL)
    .fetch_one(etat.pool())
    .await?;
    if issue == "gardee" {
        poster(
            etat,
            contexte,
            message_accuse(&depot.email, reference, &jeton),
        );
    } else {
        tracing::info!(request_id = %contexte.request_id, %issue, "demande_ecole_non_gardee");
    }
    Ok(())
}

/// Confie un message sans attendre qu'il parte.
fn poster(etat: &AppState, contexte: &RequestContext, message: MessageEmail) {
    let (transport, request_id) = (etat.mailer.clone(), contexte.request_id.clone());
    let confie = ENVOIS.confier(async move {
        if let Err(erreur) = expedier(&transport, message).await {
            tracing::warn!(%request_id, error = %erreur, "demande_ecole_lien_non_envoye");
        }
    });
    if !confie {
        tracing::error!(request_id = %contexte.request_id, "demande_ecole_envois_satures");
    }
}

fn message(destinataire: &str, sujet: &str, corps_texte: String) -> MessageEmail {
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: sujet.to_string(),
        corps_texte,
    }
}

fn lien_de_suivi(jeton: &str) -> String {
    format!(
        "{}/inscription-ecole/suivi?token={jeton}",
        url_web_publique()
    )
}

/// Rien de ce que le visiteur a saisi n'y figure, pas même le nom de l'école : l'adresse
/// peut être celle de quelqu'un d'autre.
fn message_accuse(destinataire: &str, reference: &str, jeton: &str) -> MessageEmail {
    let lien = lien_de_suivi(jeton);
    message(
        destinataire,
        "Votre demande d'inscription est reçue",
        format!(
            "Bonjour,\n\n\
             Une demande d'inscription d'école a été déposée avec cette adresse.\n\
             Référence : {reference}\n\n\
             Pour savoir où elle en est, ouvrez ce lien :\n\
             {lien}\n\n\
             Gardez ce message : ce lien n'est envoyé qu'à vous. La réponse arrivera à cette \
             même adresse.\n\
             Si vous n'avez rien demandé, ignorez ce message : aucun compte n'a été créé.\n"
        ),
    )
}

/// Même réserve que [`message_accuse`].
fn message_lien(destinataire: &str, reference: &str, jeton: &str) -> MessageEmail {
    let lien = lien_de_suivi(jeton);
    message(
        destinataire,
        "Votre lien de suivi",
        format!(
            "Bonjour,\n\n\
             Voici le lien pour suivre la demande d'inscription d'école déposée avec cette \
             adresse.\n\
             Référence : {reference}\n\n\
             {lien}\n\n\
             Si vous n'avez rien demandé, ignorez ce message : aucun compte n'a été créé.\n"
        ),
    )
}

#[derive(Debug, Deserialize)]
pub struct DemandeLien {
    /// Celle de l'accusé de réception ; ni la casse ni le tiret ne comptent.
    reference: String,
    /// L'adresse donnée en déposant la demande.
    email: String,
}

/// `POST /api/v1/school-applications/resend` — renvoie son lien de suivi à l'adresse d'une
/// demande, sans compte. Même réponse, dans le même délai, que la référence et l'adresse
/// aillent ensemble ou non ; le message part après elle.
pub async fn renvoyer_lien(
    State(etat): State<AppState>,
    Extension(contexte): Extension<RequestContext>,
    Corps(saisie): Corps<DemandeLien>,
) -> Resultat {
    let debut = Instant::now();
    let mut details = Vec::new();
    let reference = lire_reference(&saisie.reference);
    if reference.is_none() {
        details.push("reference : Référence invalide. Exemple : K7QM-2XRT.".to_string());
    }
    let email = lire_adresse(&saisie.email)
        .map_err(|erreur| details.push(format!("email : {erreur}")))
        .ok();
    let (Some(reference), Some(email)) = (reference, email) else {
        return Err(ErreurApi::validation(details));
    };
    admettre(&etat, &contexte, "suivi-ecole").await?;

    let jeton = jeton_de_suivi(etat.auth.secret(), &reference, &email);
    let renvoye: bool = sqlx::query_scalar("SELECT saas_renvoyer_suivi($1, $2, $3, $4, $5)")
        .bind(&reference)
        .bind(&email)
        .bind(hash_token(&jeton))
        .bind(ENVOIS_DU_LIEN)
        .bind(MINUTES_ENTRE_ENVOIS)
        .fetch_one(etat.pool())
        .await?;
    if renvoye {
        poster(&etat, &contexte, message_lien(&email, &reference, &jeton));
    } else {
        tracing::info!(request_id = %contexte.request_id, "demande_ecole_lien_non_renvoye");
    }
    sleep_until(debut + DELAI_REPONSE).await;
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "message": "Si une demande porte cette référence et cette adresse, son lien de suivi y \
                        est renvoyé."
        })),
    )
        .into_response())
}

#[derive(Debug, sqlx::FromRow)]
struct Suivi {
    reference: String,
    status: String,
    submitted_at: DateTime<Utc>,
    decided_at: Option<DateTime<Utc>>,
    reason: Option<String>,
}

/// Jour où la demande s'efface ; `None` tant qu'elle est à traiter. Répondre à une mise en
/// attente la remet à traiter, donc la garde.
fn effacee_le(repondue_le: Option<DateTime<Utc>>) -> Option<NaiveDate> {
    repondue_le.map(|date| (date + TimeDelta::days(CONSERVATION_JOURS.into())).date_naive())
}

/// `GET /api/v1/school-applications/{token}` — où en est la demande que désigne le lien
/// reçu par e-mail : son état, ses dates et le motif d'un refus ou d'une attente. Rien de
/// ce qui a été saisi n'est rendu.
pub async fn suivre(State(etat): State<AppState>, Path(token): Path<String>) -> Resultat {
    presenter_suivi(etat.pool(), &hash_token(token.trim())).await
}

fn lien_perdu() -> ErreurApi {
    ErreurApi::nouvelle(
        StatusCode::NOT_FOUND,
        "APPLICATION_NOT_FOUND",
        "Ce lien de suivi n'est plus valable.",
    )
}

async fn presenter_suivi(pool: &PgPool, jeton_hache: &str) -> Resultat {
    let suivi: Option<Suivi> = sqlx::query_as("SELECT * FROM saas_suivre_demande($1)")
        .bind(jeton_hache)
        .fetch_optional(pool)
        .await?;
    let suivi = suivi.ok_or_else(lien_perdu)?;
    Ok(Json(json!({
        "reference": suivi.reference,
        "status": suivi.status,
        "submitted_at": suivi.submitted_at,
        "decided_at": suivi.decided_at,
        "reason": suivi.reason,
        "erased_on": effacee_le(suivi.decided_at),
    }))
    .into_response())
}

#[derive(Debug, Deserialize)]
pub struct Reponse {
    /// Ce que demandait la mise en attente, 1 000 caractères au plus.
    message: String,
}

/// `POST /api/v1/school-applications/{token}/reply` — répond, par le lien reçu par e-mail, à
/// ce que demande une mise en attente. La demande revient parmi celles à traiter ; rend son
/// suivi, comme `GET /api/v1/school-applications/{token}`.
pub async fn repondre(
    State(etat): State<AppState>,
    Path(token): Path<String>,
    Corps(saisie): Corps<Reponse>,
) -> Resultat {
    let refus = |defaut: &str| ErreurApi::validation(vec![format!("message : {defaut}")]);
    let message = texte_libre(&saisie.message)
        .map_err(|defaut| refus(&defaut))?
        .ok_or_else(|| refus("Écrivez votre réponse."))?;
    let jeton_hache = hash_token(token.trim());
    let issue: String = sqlx::query_scalar("SELECT saas_repondre_demande($1, $2)")
        .bind(&jeton_hache)
        .bind(&message)
        .fetch_one(etat.pool())
        .await?;
    match issue.as_str() {
        "ok" => presenter_suivi(etat.pool(), &jeton_hache).await,
        "introuvable" => Err(lien_perdu()),
        _ => Err(ErreurApi::conflit(
            "APPLICATION_NOT_ON_HOLD",
            "Cette demande n'attend pas de réponse.",
        )),
    }
}

// ----------------------------------------------------------------- plateforme

#[derive(Debug, Serialize, sqlx::FromRow)]
struct Demande {
    id: Uuid,
    reference: String,
    school_name: String,
    levels: Vec<String>,
    province: String,
    city: String,
    address: String,
    student_estimate: i32,
    contact_name: String,
    contact_role: String,
    contact_email: String,
    contact_phone: String,
    /// Ce que la personne a ajouté en déposant sa demande.
    message: Option<String>,
    /// `[{question, answer, answered_at}]` : les mises en attente auxquelles elle a répondu.
    exchanges: Value,
    status: String,
    decision_reason: Option<String>,
    /// `{user_id, label}` de qui a pris la dernière décision.
    decided_by: Option<Value>,
    decided_at: Option<DateTime<Utc>>,
    tenant_id: Option<Uuid>,
    submitted_at: DateTime<Utc>,
    version: i64,
}

/// École ou autre demande qui porte le même nom ou la même adresse e-mail.
#[derive(Debug, Serialize, sqlx::FromRow)]
struct Doublon {
    #[serde(skip)]
    application_id: Uuid,
    /// `school` ou `application`.
    kind: String,
    id: Uuid,
    name: String,
    status: String,
    same_name: bool,
    same_email: bool,
}

fn introuvable() -> ErreurApi {
    ErreurApi::nouvelle(
        StatusCode::NOT_FOUND,
        "APPLICATION_NOT_FOUND",
        "Cette demande est introuvable ou a été effacée.",
    )
}

async fn lire_demande(
    conn: &mut PgConnection,
    acteur: &Acteur,
    id: Uuid,
) -> Result<Demande, ErreurApi> {
    sqlx::query_as("SELECT * FROM saas_demandes($1) d WHERE d.id = $2")
        .bind(acteur.user_id())
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(introuvable)
}

/// Demandes telles que l'écran les attend, avec leurs doublons probables.
async fn presenter(
    conn: &mut PgConnection,
    acteur: &Acteur,
    demandes: Vec<Demande>,
) -> Result<Vec<Value>, ErreurApi> {
    let ids: Vec<Uuid> = demandes.iter().map(|demande| demande.id).collect();
    let doublons: Vec<Doublon> = sqlx::query_as(
        "SELECT * FROM saas_doublons_demandes($1, $2) d ORDER BY d.kind DESC, d.name, d.id",
    )
    .bind(acteur.user_id())
    .bind(&ids)
    .fetch_all(conn)
    .await?;
    Ok(demandes
        .into_iter()
        .map(|demande| {
            let siens: Vec<&Doublon> = doublons
                .iter()
                .filter(|doublon| doublon.application_id == demande.id)
                .collect();
            let mut corps = json!(demande);
            corps["possible_duplicates"] = json!(siens);
            corps["erased_on"] = json!(effacee_le(demande.decided_at));
            corps
        })
        .collect())
}

async fn presenter_une(
    conn: &mut PgConnection,
    acteur: &Acteur,
    id: Uuid,
) -> Result<Value, ErreurApi> {
    let demande = lire_demande(conn, acteur, id).await?;
    let mut presentees = presenter(conn, acteur, vec![demande]).await?;
    presentees.pop().ok_or_else(introuvable)
}

const MESSAGE_LECTURE: &str =
    "Vous n'avez pas la permission de plateforme requise pour lire les demandes d'inscription.";
const MESSAGE_DECISION: &str =
    "Vous n'avez pas la permission de plateforme requise pour décider d'une demande d'inscription.";

#[derive(Debug, Deserialize)]
pub struct FiltresDemandes {
    /// Mots de la référence, de l'école, de la ville ou du responsable.
    q: Option<String>,
    status: Option<String>,
    /// `school_name`, `city`, `student_estimate`, `submitted_at` ou `status`, précédé de
    /// `-` pour l'ordre inverse.
    sort: Option<String>,
}

macro_rules! demandes_filtrees {
    () => {
        concat!(
            " FROM saas_demandes($1) d WHERE ($2::text IS NULL OR d.status = $2) AND ",
            contient_les_mots!(
                "d.reference || ' ' || d.school_name || ' ' || d.city || ' ' || d.contact_name
                 || ' ' || d.contact_email",
                "$3"
            )
        )
    };
}

/// `GET /api/v1/platform/applications` — demandes d'inscription (`saas.tenant.read`) :
/// celles à traiter d'abord, puis de la plus récente à la plus ancienne.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<FiltresDemandes>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let (contexte, auteur) = (&acteur.contexte, acteur.user_id());
    exiger_permission_globale(&etat, contexte, auteur, PERMISSION_LIRE, MESSAGE_LECTURE).await?;
    let statut = filtres.status.filter(|statut| !statut.is_empty());
    if statut
        .as_deref()
        .is_some_and(|statut| !STATUTS.contains(&statut))
    {
        return Err(ErreurApi::validation(vec![
            "status : statut inconnu.".into(),
        ]));
    }
    let mots = mots_recherche(filtres.q.as_deref());
    let mut conn = etat.pool().acquire().await?;
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", demandes_filtrees!()))
        .bind(auteur)
        .bind(&statut)
        .bind(&mots)
        .fetch_one(&mut *conn)
        .await?;
    let demandes: Vec<Demande> = sqlx::query_as(concat!(
        "SELECT d.*",
        demandes_filtrees!(),
        " ORDER BY
              CASE $4 WHEN 'school_name' THEN d.school_key WHEN 'city' THEN lower(d.city)
                      WHEN 'status' THEN d.status END ASC,
              CASE $4 WHEN '-school_name' THEN d.school_key WHEN '-city' THEN lower(d.city)
                      WHEN '-status' THEN d.status END DESC,
              CASE $4 WHEN 'student_estimate' THEN d.student_estimate END ASC,
              CASE $4 WHEN '-student_estimate' THEN d.student_estimate END DESC,
              CASE $4 WHEN 'submitted_at' THEN d.submitted_at END ASC,
              CASE $4 WHEN '-submitted_at' THEN d.submitted_at END DESC,
              d.status <> 'received', d.submitted_at DESC, d.id
          LIMIT $5 OFFSET $6"
    ))
    .bind(auteur)
    .bind(&statut)
    .bind(&mots)
    .bind(filtres.sort.unwrap_or_default())
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *conn)
    .await?;
    let demandes = presenter(&mut conn, &acteur, demandes).await?;
    Ok(Json(page(demandes, total, &pagination)).into_response())
}

/// `GET /api/v1/platform/applications/{application_id}` — une demande d'inscription
/// (`saas.tenant.read`), avec les écoles et les autres demandes qui lui ressemblent.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(application_id): Path<Uuid>,
) -> Resultat {
    let (contexte, auteur) = (&acteur.contexte, acteur.user_id());
    exiger_permission_globale(&etat, contexte, auteur, PERMISSION_LIRE, MESSAGE_LECTURE).await?;
    let mut conn = etat.pool().acquire().await?;
    let demande = presenter_une(&mut conn, &acteur, application_id).await?;
    Ok(Json(demande).into_response())
}

/// Inscrit la décision sur la demande, verrouillée d'abord. Une demande acceptée ou
/// refusée ne change plus.
async fn decider(
    conn: &mut PgConnection,
    acteur: &Acteur,
    (id, version): (Uuid, i64),
    statut: &str,
    motif: Option<&str>,
    ecole: Option<TenantId>,
) -> Result<(), ErreurApi> {
    let issue: String = sqlx::query_scalar("SELECT saas_trancher_demande($1, $2, $3, $4, $5, $6)")
        .bind(acteur.user_id())
        .bind(id)
        .bind(version)
        .bind(statut)
        .bind(motif)
        .bind(ecole.map(|ecole| ecole.as_uuid()))
        .fetch_one(conn)
        .await?;
    match issue.as_str() {
        "ok" => Ok(()),
        "permission_refusee" => Err(ErreurApi::interdit()),
        "introuvable" => Err(introuvable()),
        "deja_tranchee" => Err(ErreurApi::conflit(
            "APPLICATION_ALREADY_DECIDED",
            "Cette demande est déjà acceptée ou refusée : sa décision ne change plus.",
        )),
        "version_perimee" => Err(ErreurApi::version_perimee()),
        autre => Err(ErreurApi::interne(&format!(
            "décision inattendue : {autre}"
        ))),
    }
}

/// Envoie la décision au demandeur, une fois validée : un échec ne l'annule pas, la
/// réponse le dit et la page de suivi la montre.
async fn prevenir(etat: &AppState, contexte: &RequestContext, message: MessageEmail) -> bool {
    match expedier(&etat.mailer, message).await {
        Ok(()) => true,
        Err(erreur) => {
            tracing::warn!(
                request_id = %contexte.request_id,
                error = %erreur,
                "demande_ecole_decision_non_envoyee"
            );
            false
        }
    }
}

/// Décision motivée qui ne crée aucune école.
#[derive(Clone, Copy)]
enum Suite {
    Refus,
    Attente,
}

impl Suite {
    const fn statut(self) -> &'static str {
        match self {
            Self::Refus => "refused",
            Self::Attente => "on_hold",
        }
    }

    const fn action(self) -> &'static str {
        match self {
            Self::Refus => ACTION_APPLICATION_REFUSED,
            Self::Attente => ACTION_APPLICATION_HELD,
        }
    }

    fn message(self, secret: &[u8], demande: &Demande, motif: &str) -> MessageEmail {
        let (reference, adresse) = (&demande.reference, &demande.contact_email);
        let formulaire = format!("{}/inscription-ecole", url_web_publique());
        let lien = lien_de_suivi(&jeton_de_suivi(secret, reference, adresse));
        let (sujet, corps) = match self {
            Self::Refus => (
                "Votre demande d'inscription est refusée",
                format!(
                    "Bonjour,\n\n\
                     Votre demande d'inscription {reference} est refusée.\n\
                     Motif : {motif}\n\n\
                     Si votre situation change, déposez une nouvelle demande :\n{formulaire}\n\n\
                     Vos informations s'effacent dans {CONSERVATION_JOURS} jours.\n"
                ),
            ),
            Self::Attente => (
                "Votre demande d'inscription est en attente",
                format!(
                    "Bonjour,\n\n\
                     Votre demande d'inscription {reference} est en attente.\n\
                     Motif : {motif}\n\n\
                     Répondez ici, et nous reprendrons l'étude de votre demande :\n{lien}\n\n\
                     Sans réponse de votre part, elle s'efface dans {CONSERVATION_JOURS} jours.\n"
                ),
            ),
        };
        message(adresse, sujet, corps)
    }
}

#[derive(Debug, Deserialize)]
pub struct Decision {
    /// Celle de la demande affichée : une décision prise entre-temps fait échouer
    /// celle-ci.
    version: i64,
    /// Lu par le demandeur, dans son e-mail et sur sa page de suivi.
    reason: String,
}

async fn motiver(
    etat: &AppState,
    acteur: &Acteur,
    entetes: &HeaderMap,
    id: Uuid,
    saisie: &Decision,
    suite: Suite,
) -> Resultat {
    let (contexte, auteur) = (&acteur.contexte, acteur.user_id());
    exiger_permission_globale(
        etat,
        contexte,
        auteur,
        PERMISSION_TRANCHER,
        MESSAGE_DECISION,
    )
    .await?;
    let motif = saisie.reason.trim();
    if !(TAILLE_MOTIF_MIN..=TAILLE_MOTIF_MAX).contains(&motif.chars().count()) {
        return Err(ErreurApi::validation(vec![format!(
            "reason : Le motif doit contenir entre {TAILLE_MOTIF_MIN} et {TAILLE_MOTIF_MAX} \
             caractères."
        )]));
    }
    valider_jeton_step_up(etat, contexte, entetes, &acteur.session)?;

    // Aucune école n'est concernée : la trace va au journal de l'établissement par
    // lequel passe la session, comme les autres actes de la plateforme.
    let mut tx = etat
        .tenant_db
        .begin(
            TenantId::from_uuid(acteur.tenant_id()),
            Some(UserId::from_uuid(auteur)),
        )
        .await?;
    let demande = lire_demande(&mut tx, acteur, id).await?;
    let cible = (id, saisie.version);
    decider(&mut tx, acteur, cible, suite.statut(), Some(motif), None).await?;
    ecrire_evenement(
        &mut tx,
        &ContexteAudit::depuis_requete(acteur.tenant_id(), Some(auteur), contexte),
        EntreeAudit {
            action: suite.action(),
            ressource_type: "school_application",
            ressource_id: Some(id),
            avant: Some(&json!({ "status": demande.status })),
            apres: Some(&json!({ "status": suite.statut() })),
            metadata: &json!({ "reference": demande.reference, "reason": motif }),
        },
    )
    .await?;
    let tranchee = presenter_une(&mut tx, acteur, id).await?;
    tx.commit().await?;

    let annonce = suite.message(etat.auth.secret(), &demande, motif);
    let envoye = prevenir(etat, contexte, annonce).await;
    Ok(Json(json!({ "application": tranchee, "email_sent": envoye })).into_response())
}

/// `POST /api/v1/platform/applications/{application_id}/refuse` — refuse une demande
/// (`saas.tenant.approve`, identité confirmée). Le demandeur en reçoit le motif.
pub async fn refuser(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Path(application_id): Path<Uuid>,
    Corps(saisie): Corps<Decision>,
) -> Resultat {
    motiver(
        &etat,
        &acteur,
        &entetes,
        application_id,
        &saisie,
        Suite::Refus,
    )
    .await
}

/// `POST /api/v1/platform/applications/{application_id}/hold` — met une demande en
/// attente (`saas.tenant.approve`, identité confirmée) et dit au demandeur pourquoi. Elle
/// peut encore être acceptée ou refusée.
pub async fn mettre_en_attente(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Path(application_id): Path<Uuid>,
    Corps(saisie): Corps<Decision>,
) -> Resultat {
    motiver(
        &etat,
        &acteur,
        &entetes,
        application_id,
        &saisie,
        Suite::Attente,
    )
    .await
}

#[derive(Debug, Deserialize)]
pub struct Acceptation {
    /// Celle de la demande affichée : une décision prise entre-temps fait échouer
    /// celle-ci.
    version: i64,
    /// Nom de domaine de la nouvelle école, que la demande ne donne pas.
    domain: String,
    /// Code court de l'école ; sans lui, il est tiré de son nom.
    code: Option<String>,
}

/// Lettres sans accent, chiffres et tirets, de 2 à 63 (contrainte de `tenants`).
fn est_un_code(code: &str) -> bool {
    let octets = code.as_bytes();
    (2..=63).contains(&octets.len())
        && octets
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && octets[0] != b'-'
        && octets[octets.len() - 1] != b'-'
}

/// Un seul niveau donne son nom au type d'établissement ; plusieurs, un établissement
/// mixte.
fn type_etablissement(niveaux: &[String]) -> &str {
    match niveaux {
        [seul] => seul,
        _ => "mixte",
    }
}

/// `POST /api/v1/platform/applications/{application_id}/accept` — accepte une demande
/// (`saas.tenant.approve`, identité confirmée) : l'école est créée « en configuration » et
/// son responsable invité, comme par `POST /api/v1/platform/tenants`, dans la même
/// transaction que la décision.
pub async fn accepter(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Path(application_id): Path<Uuid>,
    Corps(saisie): Corps<Acceptation>,
) -> Resultat {
    let (contexte, auteur) = (&acteur.contexte, acteur.user_id());
    exiger_permission_globale(
        &etat,
        contexte,
        auteur,
        PERMISSION_TRANCHER,
        MESSAGE_DECISION,
    )
    .await?;
    let mut details = Vec::<String>::new();
    let domaine = normaliser_domaine(&saisie.domain).unwrap_or_else(|| {
        details.push("domain : Indiquez un nom de domaine, par exemple ecole-exemple.cd.".into());
        String::new()
    });
    let code = saisie
        .code
        .map(|code| code.trim().to_ascii_lowercase())
        .filter(|code| !code.is_empty());
    if code.as_deref().is_some_and(|code| !est_un_code(code)) {
        details.push(
            "code : Lettres sans accent, chiffres et tirets seulement, 2 à 63 caractères."
                .to_string(),
        );
    }
    if !details.is_empty() {
        return Err(ErreurApi::validation(details));
    }
    valider_jeton_step_up(&etat, contexte, &entetes, &acteur.session)?;

    let ecole = TenantId::new();
    let mut tx = etat
        .tenant_db
        .begin(ecole, Some(UserId::from_uuid(auteur)))
        .await?;
    let demande = lire_demande(&mut tx, &acteur, application_id).await?;
    // La demande d'abord : de deux acceptations simultanées, la seconde attend ici puis
    // échoue, sans avoir créé d'école.
    let cible = (application_id, saisie.version);
    decider(&mut tx, &acteur, cible, "accepted", None, Some(ecole)).await?;
    let creee = NouvelEtablissement {
        nom: demande.school_name.clone(),
        code,
        type_etablissement: type_etablissement(&demande.levels).to_string(),
        pays: "CD".to_string(),
        domaine,
        email_admin: demande.contact_email.clone(),
        heures: DEFAULT_EXPIRATION_HOURS,
    }
    .creer(&mut tx, contexte, auteur, ecole)
    .await?;
    ecrire_evenement(
        &mut tx,
        &ContexteAudit::depuis_requete(ecole.as_uuid(), Some(auteur), contexte),
        EntreeAudit {
            action: ACTION_APPLICATION_ACCEPTED,
            ressource_type: "school_application",
            ressource_id: Some(application_id),
            avant: Some(&json!({ "status": demande.status })),
            apres: Some(&json!({ "status": "accepted" })),
            metadata: &json!({ "reference": demande.reference }),
        },
    )
    .await?;
    let acceptee = presenter_une(&mut tx, &acteur, application_id).await?;
    tx.commit().await?;

    let annonce = message(
        &demande.contact_email,
        "Votre demande d'inscription est acceptée",
        format!(
            "Bonjour,\n\n\
             Votre demande d'inscription {} est acceptée : votre école est créée.\n\n\
             Un second message vous invite à choisir votre mot de passe. Vous pourrez vous \
             connecter dès que votre école sera ouverte.\n",
            demande.reference
        ),
    );
    let envoye = prevenir(&etat, contexte, annonce).await;
    let mut corps = creee.annoncer(&etat, contexte).await;
    corps["application"] = acceptee;
    corps["email_sent"] = envoye.into();
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// Efface les demandes acceptées, refusées ou en attente depuis plus de
/// [`CONSERVATION_JOURS`]. Appelée par le worker ; rejouable.
pub async fn effacer_echues(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT saas_effacer_demandes($1)")
        .bind(CONSERVATION_JOURS)
        .fetch_one(pool)
        .await
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn une_reference_se_dicte_et_ne_se_suit_pas() {
        let tirees: HashSet<String> = (0..200)
            .map(|rang| reference_de(&format!("envoi-{rang}"), "aline@ecole.example"))
            .collect();
        assert_eq!(tirees.len(), 200);
        for reference in &tirees {
            let (debut, fin) = reference.split_once('-').expect("deux groupes");
            assert_eq!((debut.len(), fin.len()), (4, 4), "{reference}");
            assert!(
                (debut.bytes().chain(fin.bytes())).all(|lettre| ALPHABET.contains(&lettre)),
                "{reference}"
            );
        }
    }

    #[test]
    fn un_envoi_repete_retrouve_sa_reference() {
        let premiere = reference_de("cle-de-l-envoi", "aline@ecole.example");
        assert_eq!(
            premiere,
            reference_de("cle-de-l-envoi", "aline@ecole.example")
        );
        assert_ne!(
            premiere,
            reference_de("cle-de-l-envoi", "jean@ecole.example")
        );
    }

    #[test]
    fn une_reference_se_recopie_sans_facon() {
        for saisie in ["K7QM-2XRT", " k7qm 2xrt ", "k7qm2xrt", "K7QM\u{2013}2XRT."] {
            assert_eq!(
                lire_reference(saisie).as_deref(),
                Some("K7QM-2XRT"),
                "{saisie}"
            );
        }
        for saisie in ["", "K7QM-2XR", "K7QM-2XRTA", "K7QM-2XR0", "KÉQM-2XRT"] {
            assert_eq!(lire_reference(saisie), None, "{saisie}");
        }
    }

    #[test]
    fn le_lien_de_suivi_se_recalcule_et_ne_se_devine_pas() {
        let jeton = jeton_de_suivi(b"secret", "K7QM-2XRT", "aline@ecole.example");
        assert_eq!(jeton.len(), 64);
        assert_eq!(
            jeton,
            jeton_de_suivi(b"secret", "K7QM-2XRT", "aline@ecole.example")
        );
        for autre in [
            jeton_de_suivi(b"autre secret", "K7QM-2XRT", "aline@ecole.example"),
            jeton_de_suivi(b"secret", "K7QM-2XRU", "aline@ecole.example"),
            jeton_de_suivi(b"secret", "K7QM-2XRT", "jean@ecole.example"),
        ] {
            assert_ne!(autre, jeton);
        }
    }

    #[test]
    fn un_texte_libre_garde_ses_lignes() {
        assert_eq!(
            texte_libre(" Agrément 114.\r\n\tOuverture en mai. "),
            Ok(Some("Agrément 114.\n\tOuverture en mai.".to_string()))
        );
        assert_eq!(texte_libre(" \n "), Ok(None));
        assert!(texte_libre(&"é".repeat(TAILLE_MESSAGE_MAX)).is_ok());
        assert!(texte_libre(&"é".repeat(TAILLE_MESSAGE_MAX + 1)).is_err());
        assert!(texte_libre("Lac\u{0}Kivu").is_err());
    }

    #[test]
    fn les_signes_invisibles_ne_comptent_pas() {
        assert_eq!(visible("\u{200b}\u{feff}\u{2060}"), "");
        assert_eq!(visible("Lac\u{202e} uviK"), "Lac uviK");
        assert!(est_un_telephone(&visible(
            "\u{202d}+243 812 345 678\u{202c}"
        )));
        assert_eq!(visible("Institut N'Goma-Est"), "Institut N'Goma-Est");
    }

    #[test]
    fn une_adresse_ne_porte_que_des_signes_simples() {
        for (saisie, lue) in [
            (
                " Aline.Mapendo@Ecole.example ",
                "aline.mapendo@ecole.example",
            ),
            (
                "aline+ecole_2@ecole-du-lac.cd",
                "aline+ecole_2@ecole-du-lac.cd",
            ),
            ("d'arc@ecole.example\u{200b}", "d'arc@ecole.example"),
        ] {
            assert_eq!(lire_adresse(saisie).as_deref(), Ok(lue), "{saisie}");
        }
        for refusee in [
            "ali\u{0}ne@ecole.example",
            "<aline@ecole.example>",
            "aline@ecole.example;jean.example",
            "\"aline\"@ecole.example",
            "aline@ecole.example?cc=jean",
        ] {
            assert_eq!(lire_adresse(refusee), Err(EmailError::Format), "{refusee}");
        }
    }

    #[test]
    fn un_telephone_se_compose() {
        for admis in ["0812 345 678", "+243 812 345 678", "(081) 234-56-78"] {
            assert!(est_un_telephone(admis), "{admis}");
        }
        for refuse in [
            "12345678",
            "0812 345 67a",
            "+243 812 345 678 901 2",
            "néant",
        ] {
            assert!(!est_un_telephone(refuse), "{refuse}");
        }
    }

    #[test]
    fn le_type_d_une_ecole_vient_de_ses_niveaux() {
        let niveaux = |liste: &[&str]| liste.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(type_etablissement(&niveaux(&["primaire"])), "primaire");
        assert_eq!(
            type_etablissement(&niveaux(&["maternelle", "primaire"])),
            "mixte"
        );
    }

    #[test]
    fn un_code_suit_la_regle_de_la_base() {
        for admis in ["ep", "lycee-kivu-2", "4e"] {
            assert!(est_un_code(admis), "{admis}");
        }
        for refuse in [
            "",
            "a",
            "-lac",
            "lac-",
            "École",
            "lac kivu",
            &"a".repeat(64),
        ] {
            assert!(!est_un_code(refuse), "{refuse}");
        }
    }

    #[test]
    fn une_demande_ne_s_efface_qu_une_fois_repondue() {
        let jour = DateTime::parse_from_rfc3339("2026-12-25T10:00:00Z")
            .expect("date")
            .to_utc();
        assert_eq!(effacee_le(None), None);
        assert_eq!(effacee_le(Some(jour)), NaiveDate::from_ymd_opt(2027, 3, 25));
    }
}
