//! Échéances (US-05-04) : fin d'essai, renouvellement et facture, retard, fin
//! du délai de grâce, rappel. Le calcul est dans `saas_appliquer_echeance`
//! (migration 0029) ; ce module l'exécute, audite et prévient l'établissement.
//!
//! Le worker appelle [`traiter_echeances`] toutes les heures : chaque
//! abonnement est traité une fois par jour, dans sa propre transaction. La
//! plateforme peut lancer le même traitement par
//! `POST /platform/subscriptions/run-due`.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Serialize;
use serde_json::{Value, json};
use socle::notifier::Notification;
use socle::observability::RequestContext;
use socle::{Acteur, AppState, ErreurApi, Resultat};
use tenant_db::TenantDb;
use uuid::Uuid;

use crate::acces::{OperationPlateforme, traduire};

const PERMISSIONS: &[&str] = &["saas.subscription.manage", "saas.billing.manage"];

/// Ce qu'un passage a changé.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Bilan {
    pub processed: u32,
    pub renewed: u32,
    pub invoices_issued: u32,
    pub past_due: u32,
    pub suspended: u32,
    pub regularized: u32,
    pub ended: u32,
    pub reminded: u32,
    /// Abonnements dont le traitement a échoué ; repris au passage suivant.
    pub failed: u32,
}

impl Bilan {
    fn compter(&mut self, evenements: &Value) {
        for evenement in evenements.as_array().into_iter().flatten() {
            match evenement["type"].as_str().unwrap_or_default() {
                "renewed" => self.renewed += 1,
                "invoice_issued" => self.invoices_issued += 1,
                "past_due" => self.past_due += 1,
                "suspended" => self.suspended += 1,
                "regularized" => self.regularized += 1,
                "cancelled" | "expired" => self.ended += 1,
                "due_soon" => self.reminded += 1,
                _ => {}
            }
        }
    }
}

/// Traite les abonnements pas encore vus aujourd'hui. Rejouable sans effet.
pub async fn traiter_echeances(base: &TenantDb) -> Result<Bilan, sqlx::Error> {
    let contexte = RequestContext {
        request_id: format!("echeances_{}", Uuid::now_v7().simple()),
        trace_id: String::new(),
        ip: None,
        appareil: None,
    };
    traiter(base, false, None, &contexte).await
}

/// `POST /platform/subscriptions/run-due` : tous les abonnements en cours.
pub async fn traiter_a_la_demande(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    // Ouverte pour contrôler la permission ; rien n'y est écrit.
    OperationPlateforme::ouvrir(&etat, &acteur, PERMISSIONS)
        .await?
        .valider()
        .await?;
    let bilan = traiter(
        &etat.tenant_db,
        true,
        Some(acteur.user_id()),
        &acteur.contexte,
    )
    .await?;
    Ok(Json(bilan).into_response())
}

async fn traiter(
    base: &TenantDb,
    tous: bool,
    auteur: Option<Uuid>,
    contexte: &RequestContext,
) -> Result<Bilan, sqlx::Error> {
    let dus: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT subscription_id, tenant_id FROM saas_abonnements_a_traiter($1)")
            .bind(tous)
            .fetch_all(base.pool())
            .await?;
    let mut bilan = Bilan::default();
    for (abonnement, etablissement) in dus {
        match traiter_un(base, abonnement, etablissement, auteur, contexte).await {
            Ok(evenements) => {
                bilan.processed += 1;
                bilan.compter(&evenements);
            }
            // L'échec d'un établissement ne bloque pas les autres.
            Err(erreur) => {
                bilan.failed += 1;
                tracing::error!(
                    request_id = %contexte.request_id,
                    subscription_id = %abonnement,
                    code = erreur.code(),
                    "echeance_abonnement_en_echec"
                );
            }
        }
    }
    Ok(bilan)
}

async fn traiter_un(
    base: &TenantDb,
    abonnement: Uuid,
    etablissement: Uuid,
    auteur: Option<Uuid>,
    contexte: &RequestContext,
) -> Result<Value, ErreurApi> {
    let mut op =
        OperationPlateforme::commencer(base, etablissement, auteur, contexte.clone()).await?;
    let evenements: Value = sqlx::query_scalar("SELECT saas_appliquer_echeance($1)")
        .bind(abonnement)
        .fetch_one(op.connexion())
        .await
        .map_err(traduire)?;
    consigner(&mut op, &evenements).await?;
    op.valider().await?;
    Ok(evenements)
}

/// Écrit dans le journal de l'établissement chaque événement renvoyé par une
/// fonction de la migration 0029, et le prévient quand cela le concerne.
pub async fn consigner(
    op: &mut OperationPlateforme<'_>,
    evenements: &Value,
) -> Result<(), ErreurApi> {
    for evenement in evenements.as_array().into_iter().flatten() {
        let type_evenement = evenement["type"].as_str().unwrap_or_default();
        if type_evenement == "invoice_issued" {
            let facture = &evenement["invoice"];
            op.auditer(
                "saas_invoice.issued",
                "saas_invoice",
                identifiant(&facture["id"]),
                None,
                Some(facture),
            )
            .await?;
        } else if type_evenement != "due_soon" {
            let action = match type_evenement {
                "created" => "subscription.created",
                "suspended" => "subscription.suspended",
                "reactivated" | "regularized" => "subscription.reactivated",
                _ => "subscription.changed",
            };
            let avant = evenement["from_status"]
                .as_str()
                .map(|statut| json!({ "status": statut }));
            op.auditer(
                action,
                "saas_subscription",
                identifiant(&evenement["subscription_id"]),
                avant.as_ref(),
                Some(evenement),
            )
            .await?;
            tracer_etablissement(op, evenement).await?;
        }
        if let Some((titre, corps)) = message(type_evenement, evenement) {
            op.notifier(&Notification {
                type_code: "subscription.changed",
                titre,
                corps: &corps,
                lien: Some("/configuration/abonnement"),
                donnees: json!({ "event": type_evenement }),
            })
            .await?;
        }
    }
    Ok(())
}

/// Le changement de statut de l'établissement porte aussi l'action d'audit du
/// cycle de vie (US-05-02) : une recherche sur celle-ci n'en manque aucun.
async fn tracer_etablissement(
    op: &mut OperationPlateforme<'_>,
    evenement: &Value,
) -> Result<(), ErreurApi> {
    let etablissement = op.etablissement();
    let apres = |statut: &str| json!({ "status": statut, "cause": evenement["type"] });
    if evenement["tenant_suspended"] == true {
        op.auditer(
            "tenant.suspended",
            "tenant",
            Some(etablissement),
            None,
            Some(&apres("suspended")),
        )
        .await?;
    }
    if evenement["tenant_restored"] == true {
        op.auditer(
            "tenant.reactivated",
            "tenant",
            Some(etablissement),
            None,
            Some(&apres("active")),
        )
        .await?;
    }
    Ok(())
}

fn identifiant(valeur: &Value) -> Option<Uuid> {
    valeur.as_str().and_then(|texte| texte.parse().ok())
}

/// Texte destiné à l'établissement, sans montant : le détail se lit sur l'écran
/// de l'abonnement. Une suspension n'est pas notifiée : elle ferme l'accès.
fn message(type_evenement: &str, evenement: &Value) -> Option<(&'static str, String)> {
    let jour = |champ: &str| date_francaise(evenement[champ].as_str().unwrap_or_default());
    Some(match type_evenement {
        "invoice_issued" => (
            "Nouvelle facture d'abonnement",
            format!(
                "La facture {} est disponible.",
                evenement["invoice"]["number"].as_str().unwrap_or_default()
            ),
        ),
        "due_soon" => (
            "Échéance de l'abonnement proche",
            format!("La période en cours se termine le {}.", jour("period_end")),
        ),
        "past_due" => (
            "Abonnement en retard de paiement",
            format!(
                "Sans règlement au {}, l'accès de l'établissement sera suspendu.",
                jour("grace_until")
            ),
        ),
        "regularized" | "reactivated" => (
            "Abonnement rétabli",
            "L'abonnement de l'établissement est de nouveau actif.".to_string(),
        ),
        "plan_changed" => (
            "Changement d'offre",
            format!(
                "L'établissement passe à l'offre {}.",
                evenement["to_plan"].as_str().unwrap_or_default()
            ),
        ),
        "modules_changed" => (
            "Modules de l'abonnement modifiés",
            "La liste des modules ouverts a changé.".to_string(),
        ),
        "cancellation_requested" => (
            "Résiliation programmée",
            format!("L'abonnement prendra fin le {}.", jour("period_end")),
        ),
        _ => return None,
    })
}

/// `2026-12-24` → `24/12/2026`.
fn date_francaise(iso: &str) -> String {
    match iso.split('-').collect::<Vec<_>>()[..] {
        [annee, mois, jour] => format!("{jour}/{mois}/{annee}"),
        _ => iso.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_bilan_compte_chaque_type_d_evenement() {
        let mut bilan = Bilan::default();
        bilan.compter(&json!([
            { "type": "renewed" },
            { "type": "invoice_issued" },
            { "type": "past_due" },
            { "type": "expired" },
            { "type": "plan_changed" },
        ]));
        assert_eq!(
            bilan,
            Bilan {
                renewed: 1,
                invoices_issued: 1,
                past_due: 1,
                ended: 1,
                ..Bilan::default()
            }
        );
    }

    #[test]
    fn un_message_ne_porte_jamais_de_montant() {
        let facture = json!({
            "type": "invoice_issued",
            "invoice": { "number": "FS-2026-00001", "amount_minor": 12_345, "currency": "USD" },
        });
        let (_, corps) = message("invoice_issued", &facture).expect("message");
        assert_eq!(corps, "La facture FS-2026-00001 est disponible.");
        let retard = json!({ "grace_until": "2027-01-09" });
        let (_, corps) = message("past_due", &retard).expect("message");
        assert!(corps.contains("09/01/2027"), "{corps}");
        assert!(message("suspended", &json!({})).is_none());
    }
}
