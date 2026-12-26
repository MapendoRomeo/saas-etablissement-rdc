//! `GET /api/v1/me` : identité, droits et contexte scolaire de la session.
//!
//! Les clients (web, Android, iOS) s'en servent pour n'afficher que les
//! sections utiles. C'est un confort d'affichage : chaque endpoint revérifie
//! la permission et le périmètre.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use iam::octroi_sensible;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::perimetre;
use crate::requete::{Acteur, Resultat};
use crate::state::AppState;

type Profils = (
    Uuid,
    String,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
);

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let (tenant_id, user_id) = (acteur.tenant_id(), acteur.user_id());
    let mut op = acteur.ouvrir_membre(&etat).await?;

    let (nom, statut, devise, fuseau): (String, String, String, String) =
        // Le nom choisi par l'établissement l'emporte sur celui du compte client.
        sqlx::query_as(
            "SELECT coalesce(s.name, t.name), t.status, t.base_currency, t.timezone
               FROM tenant_courant() t LEFT JOIN schools s ON s.tenant_id = t.id",
        )
        .fetch_one(&mut *op)
        .await?;
    let proprietaire: bool = sqlx::query_scalar(
        "SELECT is_owner FROM tenant_memberships WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_one(&mut *op)
    .await?;
    let roles: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT a.role_kind, coalesce(a.role_code, r.code), coalesce(s.role_name, r.name)
         FROM membership_role_assignments a
         LEFT JOIN custom_roles r ON r.tenant_id = a.tenant_id AND r.id = a.custom_role_id
         LEFT JOIN iam_lister_roles_systeme() s ON s.role_code = a.role_code
         WHERE a.tenant_id = $1 AND a.membership_id = $2
           AND (a.role_kind = 'system' OR r.active)
         GROUP BY 1, 2, 3 ORDER BY 1 DESC, 2",
    )
    .bind(tenant_id)
    .bind(acteur.session.membership_id)
    .fetch_all(&mut *op)
    .await?;
    let profils: Option<Profils> = sqlx::query_as(
        "SELECT p.id, concat_ws(' ', p.first_name, p.last_name), t.id, s.id, g.id, e.id
         FROM persons p
         LEFT JOIN teachers t ON t.tenant_id = p.tenant_id AND t.person_id = p.id
              AND t.status = 'active'
         LEFT JOIN students s ON s.tenant_id = p.tenant_id AND s.person_id = p.id
              AND s.status = 'active'
         LEFT JOIN guardians g ON g.tenant_id = p.tenant_id AND g.person_id = p.id
              AND g.status = 'active'
         LEFT JOIN employees e ON e.tenant_id = p.tenant_id AND e.person_id = p.id
              AND e.status IN ('active', 'on_leave')
         WHERE p.tenant_id = $1 AND p.user_id = $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut *op)
    .await?;
    let annee: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, status FROM academic_years
         WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(tenant_id)
    .fetch_optional(&mut *op)
    .await?;
    let periodes: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, name, status, parent_period_id FROM academic_periods
         WHERE tenant_id = $1 AND academic_year_id = $2 ORDER BY start_date, sequence",
    )
    .bind(tenant_id)
    .bind(annee.as_ref().map(|(id, _, _)| *id))
    .fetch_all(&mut *op)
    .await?;
    let globales: Vec<String> =
        sqlx::query_scalar("SELECT * FROM iam_permissions_globales_utilisateur($1)")
            .bind(user_id)
            .fetch_all(&mut *op)
            .await?;

    let adresse_verifiee: bool = sqlx::query_scalar("SELECT iam_adresse_verifiee($1)")
        .bind(user_id)
        .fetch_one(&mut *op)
        .await?;

    let modules: Value = sqlx::query_scalar("SELECT saas_modules_etablissement() -> 'modules'")
        .fetch_one(&mut *op)
        .await?;

    let limitees = if proprietaire {
        BTreeSet::new()
    } else {
        perimetre::permissions_limitees(&mut op, tenant_id, acteur.session.membership_id).await?
    };

    let permissions: Vec<&String> = op.droits().permissions.iter().collect();
    // Un écran laissé ouvert se couvre chez qui touche à l'argent, aux comptes, aux droits
    // ou à la plateforme (UX § 15.2).
    let codes: Vec<String> = permissions.iter().map(|code| (*code).clone()).collect();
    let sensible = octroi_sensible(&codes) || !globales.is_empty();
    let (personne, profils) = match &profils {
        Some((id, nom, enseignant, eleve, tuteur, employe)) => (
            json!({ "id": id, "display_name": nom }),
            json!({
                "teacher_id": enseignant, "student_id": eleve,
                "guardian_id": tuteur, "employee_id": employe,
            }),
        ),
        None => (
            Value::Null,
            json!({
                "teacher_id": null, "student_id": null, "guardian_id": null, "employee_id": null,
            }),
        ),
    };
    let corps = json!({
        "user": {
            "id": user_id, "email": acteur.session.email, "email_verified": adresse_verifiee,
        },
        "idle_lock": sensible,
        "tenant": {
            "id": tenant_id, "name": nom, "status": statut,
            "base_currency": devise, "timezone": fuseau,
        },
        "membership_id": acteur.session.membership_id,
        "is_owner": proprietaire,
        "roles": roles.iter().map(|(kind, code, name)| json!({
            "kind": kind, "code": code, "name": name,
        })).collect::<Vec<_>>(),
        "permissions": permissions,
        "limited_permissions": limitees,
        "platform_permissions": globales,
        "modules": modules,
        "person": personne,
        "profiles": profils,
        "current_year": annee.as_ref().map(|(id, name, status)| json!({
            "id": id, "name": name, "status": status,
        })),
        "periods": periodes.iter().map(|(id, name, status, parent)| json!({
            "id": id, "name": name, "status": status, "parent_period_id": parent,
        })).collect::<Vec<_>>(),
    });
    op.valider().await?;
    Ok(Json(corps).into_response())
}
