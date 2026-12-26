//! Annonces de l'établissement, ciblées par classe ou par rôle
//! (`notification.send`).
//!
//! - rôles seuls : tous les membres actifs portant ces rôles système ;
//! - classes : tuteurs vérifiés et élèves des classes, ou seulement les profils
//!   demandés parmi parents, élèves et enseignants.
//!
//! Un rôle limité à certaines classes n'écrit qu'à celles-ci.

use std::collections::{BTreeSet, HashMap};

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::notifier::Notification;
use socle::{
    Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Pagination, Resultat, page,
};
use uuid::Uuid;

use crate::catalogue::TYPE_ANNONCE;

const PERMISSION: &str = "notification.send";
const PORTEE_IDEMPOTENCE: &str = "notification.announcement";
const ROLES_DE_CLASSE: [&str; 3] = ["PARENT", "ELEVE", "ENSEIGNANT"];
const CLASSES_MAX: usize = 200;

#[derive(Debug, Deserialize, Serialize)]
pub struct Saisie {
    title: String,
    body: String,
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    class_ids: Vec<Uuid>,
    #[serde(default)]
    roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Cible {
    #[serde(default)]
    class_ids: Vec<Uuid>,
    #[serde(default)]
    roles: Vec<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    title: String,
    body: String,
    link: Option<String>,
    class_ids: Vec<Uuid>,
    roles: Vec<String>,
    recipient_count: i32,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

/// Rôles système de l'établissement : `code → nom`.
async fn roles_connus(op: &mut Operation<'_>) -> Result<HashMap<String, String>, ErreurApi> {
    let lignes: Vec<(String, String)> =
        sqlx::query_as("SELECT DISTINCT role_code, role_name FROM iam_lister_roles_systeme()")
            .fetch_all(&mut **op)
            .await?;
    Ok(lignes.into_iter().collect())
}

fn valider_texte(saisie: &mut Saisie) -> Vec<String> {
    let mut erreurs = Vec::new();
    saisie.title = saisie.title.trim().to_string();
    saisie.body = saisie.body.trim().to_string();
    saisie.link = saisie
        .link
        .take()
        .map(|lien| lien.trim().to_string())
        .filter(|lien| !lien.is_empty());
    if !(1..=160).contains(&saisie.title.chars().count())
        || saisie.title.chars().any(char::is_control)
    {
        erreurs.push("title : le titre compte 1 à 160 caractères, sur une ligne.".to_string());
    }
    if !(1..=1000).contains(&saisie.body.chars().count())
        || saisie
            .body
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        erreurs.push("body : le message compte 1 à 1000 caractères.".to_string());
    }
    if let Some(lien) = &saisie.link
        && (!lien.starts_with('/')
            || lien.starts_with("//")
            || lien.len() > 500
            || lien.contains('\\')
            || lien.chars().any(|c| c.is_control() || c.is_whitespace()))
    {
        erreurs.push("link : seule une page de l'application (« /… ») est acceptée.".to_string());
    }
    erreurs
}

/// Comptes destinataires, après contrôle de la cible et du périmètre.
async fn resoudre(op: &mut Operation<'_>, cible: &Cible) -> Result<Vec<Uuid>, ErreurApi> {
    let connus = roles_connus(op).await?;
    let mut erreurs = Vec::new();
    if cible.class_ids.is_empty() && cible.roles.is_empty() {
        erreurs.push("class_ids : choisissez au moins une classe ou un rôle.".to_string());
    }
    if cible.class_ids.len() > CLASSES_MAX {
        erreurs.push(format!("class_ids : {CLASSES_MAX} classes au plus."));
    }
    for role in &cible.roles {
        if !connus.contains_key(role) {
            erreurs.push(format!("roles : le rôle « {role} » n'existe pas."));
        } else if !cible.class_ids.is_empty() && !ROLES_DE_CLASSE.contains(&role.as_str()) {
            erreurs.push(format!(
                "roles : « {} » ne se rattache pas à une classe.",
                connus[role]
            ));
        }
    }
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }

    let tenant_id = op.acteur.tenant_id();
    let perimetre = op.perimetre(PERMISSION).await?;
    if cible.class_ids.is_empty() {
        if !perimetre.complet {
            return Err(ErreurApi::regle(
                "ANNOUNCEMENT_SCOPE",
                "Votre rôle est limité à certaines classes : choisissez les classes destinataires.",
            ));
        }
        return Ok(sqlx::query_scalar(
            "SELECT DISTINCT m.user_id
             FROM tenant_memberships m
             JOIN membership_role_assignments a
               ON a.tenant_id = m.tenant_id AND a.membership_id = m.id
             WHERE m.tenant_id = $1 AND m.status = 'active'
               AND a.role_kind = 'system' AND a.role_code = ANY($2)",
        )
        .bind(tenant_id)
        .bind(&cible.roles)
        .fetch_all(&mut **op)
        .await?);
    }

    let classes: BTreeSet<Uuid> = cible.class_ids.iter().copied().collect();
    let classes: Vec<Uuid> = classes.into_iter().collect();
    let existantes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM classes WHERE tenant_id = $1 AND id = ANY($2)")
            .bind(tenant_id)
            .bind(&classes)
            .fetch_one(&mut **op)
            .await?;
    if usize::try_from(existantes).ok() != Some(classes.len())
        || !classes
            .iter()
            .all(|classe| perimetre.couvre_classe(*classe))
    {
        return Err(ErreurApi::introuvable("Une des classes est introuvable."));
    }
    let vise = |role: &str| {
        cible.roles.iter().any(|demande| demande == role)
            || (cible.roles.is_empty() && role != "ENSEIGNANT")
    };
    Ok(sqlx::query_scalar(
        "SELECT m.user_id
         FROM (
             SELECT p.user_id
             FROM enrollments e
             JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
             JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
             WHERE $4 AND e.tenant_id = $1 AND e.class_id = ANY($2) AND e.status = 'active'
             UNION
             SELECT p.user_id
             FROM enrollments e
             JOIN guardian_students gs
               ON gs.tenant_id = e.tenant_id AND gs.student_id = e.student_id
              AND gs.status = 'active' AND gs.verified_at IS NOT NULL
             JOIN guardians g
               ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id AND g.status = 'active'
             JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
             WHERE $3 AND e.tenant_id = $1 AND e.class_id = ANY($2) AND e.status = 'active'
             UNION
             SELECT p.user_id
             FROM teachers t
             JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
             WHERE $5 AND t.tenant_id = $1 AND t.status = 'active' AND (
                 EXISTS (SELECT 1 FROM homeroom_assignments h
                          WHERE h.tenant_id = t.tenant_id AND h.teacher_id = t.id
                            AND h.status = 'active' AND h.class_id = ANY($2))
                 OR EXISTS (SELECT 1 FROM teaching_assignments ta
                             JOIN class_subjects cs
                               ON cs.tenant_id = ta.tenant_id AND cs.id = ta.class_subject_id
                            WHERE ta.tenant_id = t.tenant_id AND ta.teacher_id = t.id
                              AND ta.status = 'active' AND cs.active AND cs.class_id = ANY($2))
                 OR EXISTS (SELECT 1 FROM tenant_courant() ecole
                             CROSS JOIN LATERAL remplacements_en_vigueur(
                                 $1, (now() AT TIME ZONE ecole.timezone)::date) r
                            WHERE r.substitute_id = t.id AND r.class_id = ANY($2)))
         ) comptes
         JOIN tenant_memberships m
           ON m.tenant_id = $1 AND m.user_id = comptes.user_id AND m.status = 'active'",
    )
    .bind(tenant_id)
    .bind(&classes)
    .bind(vise("PARENT"))
    .bind(vise("ELEVE"))
    .bind(vise("ENSEIGNANT"))
    .fetch_all(&mut **op)
    .await?)
}

/// Présentation d'annonces avec leurs classes, rôles et auteurs.
async fn presenter(op: &mut Operation<'_>, lignes: Vec<Ligne>) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let classes: Vec<Uuid> = lignes.iter().flat_map(|l| l.class_ids.clone()).collect();
    let auteurs: Vec<Uuid> = lignes.iter().map(|l| l.created_by).collect();
    let noms: HashMap<Uuid, String> = sqlx::query_as(
        "SELECT id, display_name FROM classes WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(&classes)
    .fetch_all(&mut **op)
    .await?
    .into_iter()
    .collect();
    let libelles: HashMap<Uuid, String> =
        sqlx::query_as("SELECT user_id, label FROM libelles_comptes($1)")
            .bind(&auteurs)
            .fetch_all(&mut **op)
            .await?
            .into_iter()
            .collect();
    let roles = roles_connus(op).await?;
    Ok(lignes
        .into_iter()
        .map(|ligne| {
            json!({
                "id": ligne.id,
                "title": ligne.title,
                "body": ligne.body,
                "link": ligne.link,
                "classes": ligne.class_ids.iter()
                    .filter_map(|id| noms.get(id).map(|nom| json!({ "id": id, "display_name": nom })))
                    .collect::<Vec<_>>(),
                "roles": ligne.roles.iter()
                    .map(|code| json!({ "code": code, "name": roles.get(code).unwrap_or(code) }))
                    .collect::<Vec<_>>(),
                "recipient_count": ligne.recipient_count,
                "author": {
                    "user_id": ligne.created_by,
                    "label": libelles.get(&ligne.created_by),
                },
                "created_at": ligne.created_at,
            })
        })
        .collect())
}

/// `Idempotency-Key` est facultatif ici : présent, il évite qu'un double envoi
/// dépose deux fois la même annonce.
fn cle_idempotence(entetes: &HeaderMap) -> Result<Option<CleIdempotence>, ErreurApi> {
    let Some(valeur) = entetes.get("idempotency-key") else {
        return Ok(None);
    };
    valeur
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|cle| (8..=128).contains(&cle.len()) && cle.bytes().all(|b| b.is_ascii_graphic()))
        .map(|cle| Some(CleIdempotence(cle.to_string())))
        .ok_or_else(|| {
            ErreurApi::validation(vec![
                "Idempotency-Key : 8 à 128 caractères visibles.".to_string(),
            ])
        })
}

pub async fn envoyer(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Corps(mut saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, PERMISSION).await?;
    let cle = cle_idempotence(&entetes)?;
    let erreurs = valider_texte(&mut saisie);
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    if let Some(cle) = &cle
        && let Some(reponse) = op.reprendre(PORTEE_IDEMPOTENCE, cle, &saisie).await?
    {
        return Ok(reponse);
    }
    let cible = Cible {
        class_ids: saisie.class_ids.clone(),
        roles: saisie.roles.clone(),
    };
    let destinataires = resoudre(&mut op, &cible).await?;
    if destinataires.is_empty() {
        return Err(ErreurApi::regle(
            "NO_RECIPIENT",
            "Aucun compte actif ne correspond à ces destinataires. Rien n'a été envoyé.",
        ));
    }
    let id = Uuid::now_v7();
    let deposees = op
        .notifier(
            &destinataires,
            &Notification {
                type_code: TYPE_ANNONCE,
                titre: &saisie.title,
                corps: &saisie.body,
                lien: saisie.link.as_deref(),
                donnees: json!({ "announcement_id": id }),
            },
        )
        .await?;
    let ligne: Ligne = sqlx::query_as(
        "INSERT INTO announcements
             (id, tenant_id, title, body, link, class_ids, roles, recipient_count, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING id, title, body, link, class_ids, roles, recipient_count, created_by,
                   created_at",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&saisie.title)
    .bind(&saisie.body)
    .bind(&saisie.link)
    .bind(&saisie.class_ids)
    .bind(&saisie.roles)
    .bind(i32::try_from(deposees).unwrap_or(i32::MAX))
    .bind(acteur.user_id())
    .fetch_one(&mut *op)
    .await?;
    op.auditer(
        "notification.sent",
        "announcement",
        Some(id),
        None,
        Some(&json!({
            "title": saisie.title,
            "class_ids": saisie.class_ids,
            "roles": saisie.roles,
            "recipient_count": deposees,
        })),
    )
    .await?;
    let corps = presenter(&mut op, vec![ligne])
        .await?
        .pop()
        .unwrap_or(Value::Null);
    let reponse = match &cle {
        Some(cle) => {
            op.memoriser(PORTEE_IDEMPOTENCE, cle, StatusCode::CREATED, corps)
                .await?
        }
        None => (StatusCode::CREATED, Json(corps)).into_response(),
    };
    op.valider().await?;
    Ok(reponse)
}

/// Nombre de comptes qu'une cible atteindrait, sans rien envoyer.
pub async fn previsualiser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(cible): Corps<Cible>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, PERMISSION).await?;
    let destinataires = resoudre(&mut op, &cible).await?;
    op.valider().await?;
    Ok(Json(json!({ "recipient_count": destinataires.len() })).into_response())
}

/// Classes et rôles que l'acteur peut viser.
pub async fn cibles(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, PERMISSION).await?;
    let perimetre = op.perimetre(PERMISSION).await?;
    let classes: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT c.id, c.display_name
         FROM classes c
         JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
         WHERE c.tenant_id = $1 AND c.status = 'active' AND y.status = 'active'
           AND ($2 OR c.id = ANY($3))
         ORDER BY c.display_name",
    )
    .bind(acteur.tenant_id())
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .fetch_all(&mut *op)
    .await?;
    let mut roles: Vec<(String, String)> = roles_connus(&mut op).await?.into_iter().collect();
    roles.sort_by(|a, b| a.1.cmp(&b.1));
    op.valider().await?;
    let en_json = |(code, name): &(String, String)| {
        json!({
            "code": code,
            "name": name,
            "with_classes": ROLES_DE_CLASSE.contains(&code.as_str()),
        })
    };
    Ok(Json(json!({
        "classes": classes.iter()
            .map(|(id, nom)| json!({ "id": id, "display_name": nom }))
            .collect::<Vec<_>>(),
        "roles": roles.iter().map(en_json).collect::<Vec<_>>(),
        "whole_school": perimetre.complet,
    }))
    .into_response())
}

/// Historique : toutes les annonces, ou les siennes pour un rôle limité à
/// certaines classes.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, PERMISSION).await?;
    let complet = op.perimetre(PERMISSION).await?.complet;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM announcements WHERE tenant_id = $1 AND ($2 OR created_by = $3)",
    )
    .bind(acteur.tenant_id())
    .bind(complet)
    .bind(acteur.user_id())
    .fetch_one(&mut *op)
    .await?;
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT id, title, body, link, class_ids, roles, recipient_count, created_by, created_at
         FROM announcements WHERE tenant_id = $1 AND ($2 OR created_by = $3)
         ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5",
    )
    .bind(acteur.tenant_id())
    .bind(complet)
    .bind(acteur.user_id())
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let items = presenter(&mut op, lignes).await?;
    op.valider().await?;
    Ok(Json(page(items, total, &pagination)).into_response())
}
