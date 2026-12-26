//! Préférences de réception par type et par canal (US-16-03, FR-NTF-007).

use std::collections::{BTreeSet, HashMap};

use axum::extract::State;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::catalogue::{self, CATEGORIES, Canaux, Public, TYPES, TypeNotification};

#[derive(Debug, Deserialize)]
pub struct Saisie {
    items: Vec<SaisieType>,
}

/// Un canal absent garde son réglage courant.
#[derive(Debug, Deserialize)]
struct SaisieType {
    notification_type: String,
    in_app: Option<bool>,
    email: Option<bool>,
    push: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reglage {
    in_app: bool,
    email: bool,
    push: bool,
}

impl Reglage {
    fn par_defaut(type_connu: &TypeNotification) -> Self {
        Self {
            in_app: true,
            email: type_connu.email_par_defaut,
            push: true,
        }
    }

    /// Un canal imposé reste actif quoi que dise la base.
    fn imposer(mut self, type_connu: &TypeNotification) -> Self {
        self.in_app |= type_connu.boite_imposee();
        self.email |= type_connu.email_impose();
        self
    }
}

async fn enregistres(op: &mut Operation<'_>) -> Result<HashMap<String, Reglage>, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let lignes: Vec<(String, bool, bool, bool)> = sqlx::query_as(
        "SELECT notification_type, in_app, email, push FROM notification_preferences
         WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_all(&mut **op)
    .await?;
    Ok(lignes
        .into_iter()
        .map(|(code, in_app, email, push)| {
            (
                code,
                Reglage {
                    in_app,
                    email,
                    push,
                },
            )
        })
        .collect())
}

/// Publics du compte : `(famille, personnel)`. Un parent également employé voit
/// les deux groupes de réglages.
async fn publics(op: &mut Operation<'_>) -> Result<(bool, bool), ErreurApi> {
    let (tenant_id, membre) = (op.acteur.tenant_id(), op.acteur.session.membership_id);
    Ok(sqlx::query_as(
        "SELECT coalesce(bool_or(a.role_code IN ('PARENT', 'ELEVE')), false),
                bool_or(m.is_owner)
                OR coalesce(bool_or(a.role_code IS NULL AND a.role_kind = 'custom'), false)
                OR coalesce(bool_or(a.role_code NOT IN ('PARENT', 'ELEVE')), false)
         FROM tenant_memberships m
         LEFT JOIN membership_role_assignments a
           ON a.tenant_id = m.tenant_id AND a.membership_id = m.id
         WHERE m.tenant_id = $1 AND m.id = $2",
    )
    .bind(tenant_id)
    .bind(membre)
    .fetch_one(&mut **op)
    .await?)
}

async fn vue(op: &mut Operation<'_>, canaux: &Canaux) -> Result<Value, ErreurApi> {
    let reglages = enregistres(op).await?;
    let (famille, personnel) = publics(op).await?;
    let items: Vec<Value> = TYPES
        .iter()
        .filter(|type_connu| match type_connu.public {
            Public::Tous => true,
            Public::Familles => famille,
            Public::Personnel => personnel,
        })
        .map(|type_connu| {
            let reglage = reglages
                .get(type_connu.code)
                .copied()
                .unwrap_or_else(|| Reglage::par_defaut(type_connu))
                .imposer(type_connu);
            let mut imposes = Vec::new();
            if type_connu.boite_imposee() {
                imposes.push("in_app");
            }
            if type_connu.email_impose() {
                imposes.push("email");
            }
            json!({
                "notification_type": type_connu.code,
                "label": type_connu.libelle,
                "description": type_connu.description,
                "category": type_connu.categorie,
                "mandatory": type_connu.boite_imposee() && type_connu.email_impose(),
                "locked_channels": imposes,
                "in_app": reglage.in_app,
                "email": reglage.email,
                "push": reglage.push,
            })
        })
        .collect();
    Ok(json!({
        "items": items,
        "categories": CATEGORIES.iter()
            .map(|(code, label)| json!({ "code": code, "label": label }))
            .collect::<Vec<_>>(),
        "channels": {
            "in_app": true,
            "email": canaux.email(),
            "push": !canaux.telephones().is_empty(),
        },
        // Un iPhone ne promet rien si seul Android est servi, et inversement.
        "push_platforms": canaux.telephones(),
    }))
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(canaux): Extension<Canaux>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let corps = vue(&mut op, &canaux).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(canaux): Extension<Canaux>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut erreurs = Vec::new();
    let mut vus = BTreeSet::new();
    let mut demandes: Vec<(&'static TypeNotification, &SaisieType)> = Vec::new();
    if saisie.items.is_empty() || saisie.items.len() > TYPES.len() {
        erreurs.push("items : indiquez au moins un type, sans répétition.".to_string());
    }
    for demande in &saisie.items {
        let code = demande.notification_type.as_str();
        let Some(type_connu) = catalogue::trouver(code) else {
            erreurs.push(format!("items : le type « {code} » n'existe pas."));
            continue;
        };
        if !vus.insert(type_connu.code) {
            erreurs.push(format!("items : le type « {code} » est répété."));
        }
        demandes.push((type_connu, demande));
    }
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    let imposes: Vec<String> = demandes
        .iter()
        .filter(|(type_connu, demande)| {
            (type_connu.boite_imposee() && demande.in_app == Some(false))
                || (type_connu.email_impose() && demande.email == Some(false))
        })
        .map(|(type_connu, _)| {
            format!(
                "{} : « {} » est obligatoire.",
                type_connu.code, type_connu.libelle
            )
        })
        .collect();
    if !imposes.is_empty() {
        return Err(ErreurApi::regle(
            "NOTIFICATION_MANDATORY",
            "Certaines notifications sont obligatoires et ne peuvent pas être désactivées.",
        )
        .avec_details(imposes));
    }

    let mut op = acteur.ouvrir_membre(&etat).await?;
    let avant = enregistres(&mut op).await?;
    let (mut anciens, mut nouveaux) = (serde_json::Map::new(), serde_json::Map::new());
    for (type_connu, demande) in demandes {
        let ancien = avant
            .get(type_connu.code)
            .copied()
            .unwrap_or_else(|| Reglage::par_defaut(type_connu));
        let nouveau = Reglage {
            in_app: demande.in_app.unwrap_or(ancien.in_app),
            email: demande.email.unwrap_or(ancien.email),
            push: demande.push.unwrap_or(ancien.push),
        }
        .imposer(type_connu);
        if nouveau == ancien {
            continue;
        }
        sqlx::query(
            "INSERT INTO notification_preferences
                 (id, tenant_id, user_id, notification_type, in_app, email, push)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (tenant_id, user_id, notification_type)
             DO UPDATE SET in_app = excluded.in_app, email = excluded.email,
                           push = excluded.push, updated_at = now()",
        )
        .bind(Uuid::now_v7())
        .bind(acteur.tenant_id())
        .bind(acteur.user_id())
        .bind(type_connu.code)
        .bind(nouveau.in_app)
        .bind(nouveau.email)
        .bind(nouveau.push)
        .execute(&mut *op)
        .await?;
        let decrire = |r: Reglage| json!({ "in_app": r.in_app, "email": r.email, "push": r.push });
        anciens.insert(type_connu.code.to_string(), decrire(ancien));
        nouveaux.insert(type_connu.code.to_string(), decrire(nouveau));
    }
    if !nouveaux.is_empty() {
        op.auditer(
            "notification.preferences_updated",
            "notification_preferences",
            Some(acteur.user_id()),
            Some(&Value::Object(anciens)),
            Some(&Value::Object(nouveaux)),
        )
        .await?;
    }
    let corps = vue(&mut op, &canaux).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
