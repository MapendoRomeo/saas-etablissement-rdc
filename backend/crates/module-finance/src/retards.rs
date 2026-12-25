//! Échéances dépassées (US-16-02) : le worker prévient les parents, une seule
//! fois par échéance.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use kernel::TenantId;
use serde_json::{Value, json};
use socle::echeances;
use socle::notifier::{Notification, comptes_des_tuteurs, notifier};
use tenant_db::TenantDb;
use uuid::Uuid;

const NOTIFICATION_RETARD: &str = "invoice.overdue";

#[derive(Debug, sqlx::FromRow)]
struct Echeance {
    facture: Uuid,
    numero: String,
    eleve: Uuid,
    jour: NaiveDate,
}

/// Prévient les parents des échéances passées sans être réglées, dans chaque
/// établissement actif. Appelée toutes les heures par le worker ; renvoie le
/// nombre d'échéances signalées.
pub async fn signaler_retards(base: &TenantDb) -> Result<usize, sqlx::Error> {
    let mut signalees = 0;
    for etablissement in echeances::etablissements(base, "finance").await? {
        match signaler(base, etablissement).await {
            Ok(nombre) => signalees += nombre,
            // Un établissement en échec est repris au passage suivant, sans
            // retenir les autres.
            Err(erreur) => {
                tracing::error!(tenant_id = %etablissement, %erreur, "retards_non_signales");
            }
        }
    }
    Ok(signalees)
}

async fn signaler(base: &TenantDb, tenant_id: Uuid) -> Result<usize, sqlx::Error> {
    let mut tx = base.begin(TenantId::from_uuid(tenant_id), None).await?;
    let aujourdhui = echeances::aujourdhui(&mut tx).await?;
    let mut depassees: Vec<Echeance> = sqlx::query_as(
        "SELECT DISTINCT i.id AS facture, i.number AS numero, i.student_id AS eleve,
                x.due_date AS jour
         FROM invoices i
         JOIN invoice_installments x ON x.tenant_id = i.tenant_id AND x.invoice_id = i.id
         WHERE i.tenant_id = $1 AND i.status IN ('issued', 'partially_paid')
           AND x.paid_minor < x.amount_minor AND x.due_date < $2
         ORDER BY i.id, x.due_date",
    )
    .bind(tenant_id)
    .bind(aujourdhui)
    .fetch_all(&mut *tx)
    .await?;
    let cles: Vec<(Uuid, NaiveDate)> = depassees.iter().map(|e| (e.facture, e.jour)).collect();
    let nouvelles: BTreeSet<(Uuid, NaiveDate)> =
        echeances::retenir(&mut tx, tenant_id, NOTIFICATION_RETARD, &cles)
            .await?
            .into_iter()
            .collect();
    if nouvelles.is_empty() {
        return Ok(0);
    }
    depassees.retain(|e| nouvelles.contains(&(e.facture, e.jour)));

    let mut par_eleve: BTreeMap<Uuid, Vec<&Echeance>> = BTreeMap::new();
    for echeance in &depassees {
        par_eleve.entry(echeance.eleve).or_default().push(echeance);
    }
    let eleves: Vec<Uuid> = par_eleve.keys().copied().collect();
    // Un seul avis par compte, même pour une fratrie ou plusieurs tranches.
    let mut par_compte: BTreeMap<Uuid, Vec<&Echeance>> = BTreeMap::new();
    for (compte, eleve) in comptes_des_tuteurs(&mut tx, tenant_id, &eleves).await? {
        par_compte
            .entry(compte)
            .or_default()
            .extend(&par_eleve[&eleve]);
    }
    for (compte, echeances) in par_compte {
        let (corps, lien, donnees) = message(&echeances);
        notifier(
            &mut tx,
            tenant_id,
            &[compte],
            &Notification {
                type_code: NOTIFICATION_RETARD,
                titre: "Échéance dépassée",
                corps: &corps,
                lien: Some(&lien),
                donnees,
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(depassees.len())
}

/// Texte sans montant : il se lit dans l'application, après contrôle des droits.
fn message(echeances: &[&Echeance]) -> (String, String, Value) {
    const POLITESSE: &str = "Si vous venez de payer, ne tenez pas compte de ce message.";
    let factures: BTreeSet<Uuid> = echeances.iter().map(|e| e.facture).collect();
    match echeances.iter().min_by_key(|e| e.jour) {
        Some(plus_ancienne) if factures.len() == 1 => (
            format!(
                "La facture {} n'est pas réglée à son échéance du {}. {POLITESSE}",
                plus_ancienne.numero,
                plus_ancienne.jour.format("%d/%m/%Y")
            ),
            format!("/famille/{}?onglet=paiements", plus_ancienne.eleve),
            json!({ "invoice_id": plus_ancienne.facture, "student_id": plus_ancienne.eleve }),
        ),
        _ => (
            format!(
                "{} factures de frais scolaires ne sont pas réglées à leur échéance. {POLITESSE}",
                factures.len()
            ),
            "/famille".to_string(),
            json!({}),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echeance(facture: Uuid, jour: &str) -> Echeance {
        Echeance {
            facture,
            numero: "FAC-2026-00012".to_string(),
            eleve: Uuid::now_v7(),
            jour: jour.parse().expect("date"),
        }
    }

    #[test]
    fn le_message_nomme_la_facture_seule_ou_compte_les_factures() {
        let (une, autre) = (Uuid::now_v7(), Uuid::now_v7());
        let tranches = [echeance(une, "2026-12-15"), echeance(une, "2026-11-15")];
        let (corps, lien, donnees) = message(&[&tranches[0], &tranches[1]]);
        assert!(
            corps.starts_with(
                "La facture FAC-2026-00012 n'est pas réglée à son échéance du 15/11/2026."
            ),
            "{corps}"
        );
        assert_eq!(
            lien,
            format!("/famille/{}?onglet=paiements", tranches[1].eleve)
        );
        assert_eq!(donnees["invoice_id"], json!(une));

        let seconde = echeance(autre, "2026-12-15");
        let (corps, lien, _) = message(&[&tranches[0], &seconde]);
        assert!(
            corps.starts_with("2 factures de frais scolaires"),
            "{corps}"
        );
        assert_eq!(lien, "/famille");
    }
}
