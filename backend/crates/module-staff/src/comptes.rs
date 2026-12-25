//! Rattachement d'un employé à un compte existant de l'établissement
//! (`persons.user_id`). Ce lien ouvre le périmètre d'un enseignant : il exige
//! aussi `user.read`, et un compte ne sert qu'à une personne.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{
    Acteur, AppState, Corps, ErreurApi, Operation, Pagination, PaginationLarge, Resultat,
    contient_les_mots, mots_recherche, page,
};
use uuid::Uuid;

use crate::commun::{Filtres, Identifiant, exiger_partout, exiger_version, partout};
use crate::employes::fiche;

#[derive(Debug, Deserialize)]
pub struct FiltresComptes {
    q: Option<String>,
    /// `true` : seulement les comptes qui n'appartiennent à personne.
    available: Option<bool>,
}

#[derive(sqlx::FromRow)]
struct LigneCompte {
    user_id: Uuid,
    email: String,
    roles: Vec<String>,
    person_id: Option<Uuid>,
    person_name: Option<String>,
}

macro_rules! comptes_actifs {
    () => {
        concat!(
            " FROM iam_lister_membres_tenant($1) m
              LEFT JOIN persons p ON p.tenant_id = $1 AND p.user_id = m.user_id
              WHERE m.statut = 'active' AND (NOT $2 OR p.id IS NULL) AND ",
            contient_les_mots!("m.email || ' ' || coalesce(p.search_name, '')", "$3")
        )
    };
}

/// `GET /staff/accounts` : comptes actifs de l'établissement, les libres
/// d'abord. Ceux déjà rattachés sont montrés avec leur personne.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresComptes>,
    Filtres(pagination): Filtres<PaginationLarge>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "user.read").await?;
    if !partout(&mut op, "employee.update").await? {
        exiger_partout(&mut op, "employee.create").await?;
    }
    let pagination = Pagination::from(pagination);
    let libres = filtres.available.unwrap_or(false);
    let mots = mots_recherche(filtres.q.as_deref());
    let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", comptes_actifs!()))
        .bind(acteur.tenant_id())
        .bind(libres)
        .bind(&mots)
        .fetch_one(&mut *op)
        .await?;
    let comptes: Vec<LigneCompte> = sqlx::query_as(concat!(
        "SELECT m.user_id, m.email, p.id AS person_id,
                concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name) AS person_name,
                ARRAY(SELECT coalesce(s.role_name, r.name)
                        FROM membership_role_assignments a
                        LEFT JOIN iam_lister_roles_systeme() s ON s.role_code = a.role_code
                        LEFT JOIN custom_roles r
                          ON r.tenant_id = a.tenant_id AND r.id = a.custom_role_id
                       WHERE a.tenant_id = $1 AND a.membership_id = m.membership_id
                         AND coalesce(s.role_name, r.name) IS NOT NULL
                       GROUP BY 1 ORDER BY 1) AS roles",
        comptes_actifs!(),
        " ORDER BY p.id IS NOT NULL, m.email, m.user_id LIMIT $4 OFFSET $5"
    ))
    .bind(acteur.tenant_id())
    .bind(libres)
    .bind(&mots)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = comptes
        .iter()
        .map(|compte| {
            json!({
                "user_id": compte.user_id,
                "email": compte.email,
                "roles": compte.roles,
                "linkable": compte.person_id.is_none(),
                "linked_person": compte.person_id.map(|id| json!({
                    "id": id, "display_name": compte.person_name,
                })),
            })
        })
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

#[derive(sqlx::FromRow)]
struct Dossier {
    person_id: Uuid,
    user_id: Option<Uuid>,
    status: String,
    version: i64,
}

async fn verrouiller(op: &mut Operation<'_>, employe: Uuid) -> Result<Dossier, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(
        "SELECT p.id AS person_id, p.user_id, e.status, e.version + p.version AS version
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE e.tenant_id = $1 AND e.id = $2
         FOR UPDATE OF e, p",
    )
    .bind(tenant_id)
    .bind(employe)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Employé introuvable."))
}

/// Rattache un compte libre à une personne sans compte, avec son audit.
pub async fn rattacher_compte(
    op: &mut Operation<'_>,
    personne: Uuid,
    compte: Uuid,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let actif: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tenant_memberships
          WHERE tenant_id = $1 AND user_id = $2 AND status = 'active')",
    )
    .bind(tenant_id)
    .bind(compte)
    .fetch_one(&mut **op)
    .await?;
    if !actif {
        return Err(ErreurApi::introuvable(
            "Ce compte est introuvable ou désactivé dans cet établissement.",
        ));
    }
    let titulaire: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, concat_ws(' ', last_name, nullif(middle_name, ''), first_name)
         FROM persons WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(tenant_id)
    .bind(compte)
    .fetch_optional(&mut **op)
    .await?;
    if let Some((id, nom)) = titulaire {
        return Err(ErreurApi::conflit(
            "ACCOUNT_ALREADY_LINKED",
            if id == personne {
                "Ce compte est déjà rattaché à cette personne.".to_string()
            } else {
                format!("Ce compte est déjà rattaché à {nom}.")
            },
        )
        .avec_donnees(json!({ "person": { "id": id, "display_name": nom } })));
    }
    let rattache = sqlx::query(
        "UPDATE persons SET user_id = $3, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2 AND user_id IS NULL",
    )
    .bind(tenant_id)
    .bind(personne)
    .bind(compte)
    .execute(&mut **op)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[(
                "persons_user_unique",
                "ACCOUNT_ALREADY_LINKED",
                "Ce compte vient d'être rattaché à une autre personne.",
            )],
        )
    })?
    .rows_affected()
        == 1;
    if !rattache {
        return Err(ErreurApi::conflit(
            "PERSON_HAS_ACCOUNT",
            "Cette personne a déjà un compte. Détachez-le d'abord.",
        ));
    }
    op.auditer(
        "person.account_linked",
        "person",
        Some(personne),
        Some(&json!({ "user_id": null })),
        Some(&json!({ "user_id": compte })),
    )
    .await
}

#[derive(Debug, Deserialize)]
pub struct Rattachement {
    user_id: Uuid,
}

/// `POST /staff/employees/{id}/account`
pub async fn rattacher(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Rattachement>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "employee.update")
        .await?;
    exiger_partout(&mut op, "user.read").await?;
    let dossier = verrouiller(&mut op, id).await?;
    if !matches!(dossier.status.as_str(), "active" | "on_leave") {
        return Err(ErreurApi::conflit(
            "EMPLOYEE_NOT_ACTIVE",
            "Un compte ne se rattache qu'à un employé en activité.",
        ));
    }
    rattacher_compte(&mut op, dossier.person_id, saisie.user_id).await?;
    let fiche = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(fiche).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Detachement {
    version: i64,
}

/// `DELETE /staff/employees/{id}/account?version=` : corrige un rattachement
/// erroné. Le compte reste ouvert ; il perd le périmètre de la personne.
pub async fn detacher(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(saisie): Filtres<Detachement>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "employee.update")
        .await?;
    exiger_partout(&mut op, "user.read").await?;
    let dossier = verrouiller(&mut op, id).await?;
    let Some(compte) = dossier.user_id else {
        return Err(ErreurApi::conflit(
            "NO_ACCOUNT",
            "Cet employé n'a pas de compte rattaché.",
        ));
    };
    exiger_version(saisie.version, dossier.version)?;
    sqlx::query(
        "UPDATE persons SET user_id = NULL, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(dossier.person_id)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "employee.updated",
        "employee",
        Some(id),
        Some(&json!({ "account_user_id": compte })),
        Some(&json!({ "account_user_id": null })),
    )
    .await?;
    let fiche = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(fiche).into_response())
}
