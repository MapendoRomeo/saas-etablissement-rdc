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
use socle::plateforme::{annoncer_acces, motif_en_phrase};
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
        // Un accès qui se ferme ou se rouvre s'annonce une seule fois, et part par
        // e-mail : l'école fermée ne peut plus lire sa boîte.
        if let Some((titre, corps)) = message_acces(evenement) {
            let etablissement = op.etablissement();
            annoncer_acces(op.connexion(), etablissement, titre, &corps).await?;
            continue;
        }
        let se_ferme = type_evenement == "due_soon"
            && sqlx::query_scalar::<_, bool>("SELECT saas_ferme_a_l_echeance($1)")
                .bind(identifiant(&evenement["subscription_id"]))
                .fetch_one(op.connexion())
                .await?;
        if let Some((titre, corps)) = message(type_evenement, evenement, se_ferme) {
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
    let apres = |statut: &str| {
        json!({
            "status": statut,
            "cause": evenement["type"],
            "from_status": evenement["from_status"],
            "reason": evenement["reason"],
            "automatic": evenement["automatic"],
        })
    };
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

/// Pourquoi l'accès de l'école vient de se fermer, ou qu'il est rétabli ; `None` si
/// l'événement n'y change rien.
fn message_acces(evenement: &Value) -> Option<(&'static str, String)> {
    if evenement["tenant_restored"] == true {
        return Some((
            "Accès de l'établissement rétabli",
            "L'abonnement est de nouveau actif : vous pouvez vous reconnecter.".to_string(),
        ));
    }
    if evenement["tenant_suspended"] != true {
        return None;
    }
    let raison = match evenement["type"].as_str().unwrap_or_default() {
        "suspended" if evenement["automatic"] == true => {
            "Une facture d'abonnement est restée impayée après le délai de grâce ; son règlement \
             rétablit l'accès."
                .to_string()
        }
        "expired" if evenement["from_status"] == "trial" => {
            "L'essai est terminé et n'a pas été suivi d'un abonnement.".to_string()
        }
        "expired" => "L'abonnement est arrivé à son terme et n'a pas été renouvelé.".to_string(),
        autre => {
            let debut = if autre == "cancelled" {
                "L'abonnement est résilié."
            } else {
                "La plateforme a suspendu l'abonnement."
            };
            match evenement["reason"].as_str() {
                Some(motif) => format!("{debut} Motif : {}.", motif_en_phrase(motif)),
                None => debut.to_string(),
            }
        }
    };
    Some((
        "Accès de l'établissement suspendu",
        format!(
            "{raison} Vos données sont conservées : le propriétaire peut encore en demander une \
             copie, à la page de connexion du site."
        ),
    ))
}

/// Texte destiné à l'établissement, sans montant : le détail se lit sur l'écran
/// de l'abonnement. `se_ferme` : l'accès s'arrête au bout de la période.
fn message(
    type_evenement: &str,
    evenement: &Value,
    se_ferme: bool,
) -> Option<(&'static str, String)> {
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
            match (se_ferme, evenement["to_status"] == "trial") {
                (true, true) => format!(
                    "L'essai se termine le {}. Sans abonnement, l'accès de l'établissement se \
                     fermera le lendemain ; vos données seront conservées.",
                    jour("period_end")
                ),
                (true, false) => format!(
                    "L'abonnement se termine le {} et ne se renouvelle pas. L'accès de \
                     l'établissement se fermera le lendemain ; vos données seront conservées.",
                    jour("period_end")
                ),
                (false, _) => format!(
                    "La période en cours se termine le {}. L'abonnement se renouvelle ensuite.",
                    jour("period_end")
                ),
            },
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
        let (_, corps) = message("invoice_issued", &facture, false).expect("message");
        assert_eq!(corps, "La facture FS-2026-00001 est disponible.");
        let retard = json!({ "grace_until": "2027-01-09" });
        let (_, corps) = message("past_due", &retard, false).expect("message");
        assert!(corps.contains("09/01/2027"), "{corps}");
        assert!(message("suspended", &json!({}), false).is_none());
    }

    #[test]
    fn le_rappel_dit_si_l_acces_se_ferme_ensuite() {
        let lire = |statut: &str, se_ferme: bool| {
            let rappel = json!({ "period_end": "2027-01-09", "to_status": statut });
            message("due_soon", &rappel, se_ferme).expect("message").1
        };
        assert!(lire("trial", true).starts_with("L'essai se termine le 09/01/2027."));
        assert!(lire("active", true).contains("ne se renouvelle pas"));
        assert!(lire("active", true).contains("se fermera le lendemain"));
        assert!(!lire("active", false).contains("fermera"));
    }

    #[test]
    fn la_fermeture_d_une_ecole_dit_pourquoi_et_jamais_combien() {
        let lire = |evenement: Value| message_acces(&evenement);
        let impaye = lire(json!({
            "type": "suspended", "automatic": true, "tenant_suspended": true,
            "reason": "Impayé à la fin du délai de grâce",
        }));
        let (titre, corps) = impaye.expect("annonce");
        assert_eq!(titre, "Accès de l'établissement suspendu");
        assert!(corps.contains("impayée") && corps.contains("données sont conservées"));
        assert!(corps.contains("demander une copie, à la page de connexion"));
        assert!(!corps.chars().any(|c| c.is_ascii_digit()), "{corps}");
        for (evenement, attendu) in [
            (
                json!({ "type": "expired", "from_status": "trial", "tenant_suspended": true }),
                "L'essai est terminé",
            ),
            (
                json!({ "type": "expired", "from_status": "active", "tenant_suspended": true }),
                "n'a pas été renouvelé",
            ),
            (
                json!({ "type": "cancelled", "reason": "Départ du réseau.", "tenant_suspended": true }),
                "L'abonnement est résilié. Motif : Départ du réseau. Vos données",
            ),
            (
                json!({ "type": "regularized", "tenant_restored": true }),
                "vous reconnecter",
            ),
        ] {
            let (_, corps) = lire(evenement).expect("annonce");
            assert!(corps.contains(attendu), "{corps}");
        }
        // L'école était déjà fermée par ailleurs, ou n'a jamais cessé d'être ouverte.
        assert!(lire(json!({ "type": "suspended", "tenant_suspended": false })).is_none());
        assert!(lire(json!({ "type": "plan_changed" })).is_none());
    }
}
