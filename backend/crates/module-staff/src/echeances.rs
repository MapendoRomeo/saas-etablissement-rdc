//! Ce que le worker fait chaque heure pour le personnel : prévenir ceux qui gèrent les
//! contrats arrivant à leur terme (US-16-02), une seule fois par terme, et mettre les
//! statuts d'affectation d'accord avec leurs dates (FR-TCH-003).

use std::collections::BTreeSet;

use chrono::{Days, NaiveDate};
use kernel::TenantId;
use serde_json::{Value, json};
use socle::echeances;
use socle::notifier::{Notification, comptes_habilites, notifier};
use tenant_db::TenantDb;
use uuid::Uuid;

use crate::commun::jour;

const NOTIFICATION_TERME: &str = "contract.expiring";

/// Délai du rapport du personnel (« Contrats se terminant dans les 60 jours »).
const JOURS_AVANT_TERME: u64 = 60;

#[derive(Debug, Clone, sqlx::FromRow)]
struct Terme {
    contrat: Uuid,
    employe: Uuid,
    fin: NaiveDate,
}

/// Signale les contrats en vigueur qui se terminent bientôt sans contrat
/// suivant, dans chaque établissement actif. Appelée toutes les heures par le
/// worker ; renvoie le nombre de contrats signalés.
pub async fn signaler_contrats(base: &TenantDb) -> Result<usize, sqlx::Error> {
    let mut signales = 0;
    for etablissement in echeances::etablissements(base, "staff").await? {
        match signaler(base, etablissement).await {
            Ok(nombre) => signales += nombre,
            // Un établissement en échec est repris au passage suivant, sans
            // retenir les autres.
            Err(erreur) => {
                tracing::error!(tenant_id = %etablissement, %erreur, "contrats_non_signales");
            }
        }
    }
    Ok(signales)
}

/// Close les affectations arrivées à leur fin et ouvre celles dont le jour est venu.
/// L'accès n'attend pas ce passage, il lit les dates ; les listes, si.
pub async fn accorder_affectations(base: &TenantDb) -> Result<(), sqlx::Error> {
    for etablissement in echeances::etablissements(base, "staff").await? {
        let mut tx = base.begin(TenantId::from_uuid(etablissement), None).await?;
        let aujourdhui = echeances::aujourdhui(&mut tx).await?;
        let accord = sqlx::query("SELECT accorder_affectations($1, $2)")
            .bind(etablissement)
            .bind(aujourdhui)
            .execute(&mut *tx)
            .await;
        match accord {
            Ok(_) => tx.commit().await?,
            Err(erreur) => {
                tracing::error!(tenant_id = %etablissement, %erreur, "affectations_non_accordees");
            }
        }
    }
    Ok(())
}

async fn signaler(base: &TenantDb, tenant_id: Uuid) -> Result<usize, sqlx::Error> {
    let mut tx = base.begin(TenantId::from_uuid(tenant_id), None).await?;
    let aujourdhui = echeances::aujourdhui(&mut tx).await?;
    let mut proches: Vec<Terme> = sqlx::query_as(
        "SELECT c.id AS contrat, c.employee_id AS employe, c.end_date AS fin
         FROM contracts c
         JOIN employees e ON e.tenant_id = c.tenant_id AND e.id = c.employee_id
         WHERE c.tenant_id = $1 AND c.status = 'active'
           AND e.status IN ('active', 'on_leave', 'suspended')
           AND c.start_date <= $2 AND c.end_date BETWEEN $2 AND $3
           AND NOT EXISTS (SELECT 1 FROM contracts s
                            WHERE s.tenant_id = c.tenant_id AND s.employee_id = c.employee_id
                              AND s.status = 'active' AND s.start_date > c.end_date)
         ORDER BY c.end_date, c.id",
    )
    .bind(tenant_id)
    .bind(aujourdhui)
    .bind(aujourdhui + Days::new(JOURS_AVANT_TERME))
    .fetch_all(&mut *tx)
    .await?;
    let cles: Vec<(Uuid, NaiveDate)> = proches.iter().map(|t| (t.contrat, t.fin)).collect();
    let nouveaux: BTreeSet<Uuid> =
        echeances::retenir(&mut tx, tenant_id, NOTIFICATION_TERME, &cles)
            .await?
            .into_iter()
            .map(|(contrat, _)| contrat)
            .collect();
    proches.retain(|terme| nouveaux.contains(&terme.contrat));
    let Some((corps, lien, donnees)) = message(&proches) else {
        return Ok(0);
    };
    let gestionnaires = comptes_habilites(&mut tx, tenant_id, "contract.update", None).await?;
    notifier(
        &mut tx,
        tenant_id,
        &gestionnaires,
        &Notification {
            type_code: NOTIFICATION_TERME,
            titre: "Contrat à échéance",
            corps: &corps,
            lien: Some(&lien),
            donnees,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(proches.len())
}

/// Un seul avis par passage : en fin d'année, les contrats finissent ensemble.
/// Le nom de l'employé reste dans l'application, le message peut partir par
/// e-mail.
fn message(termes: &[Terme]) -> Option<(String, String, Value)> {
    let dernier = termes.iter().map(|terme| terme.fin).max()?;
    Some(match termes {
        [terme] => (
            format!(
                "Un contrat de travail se termine le {}, sans contrat suivant.",
                jour(terme.fin)
            ),
            format!("/personnel/{}", terme.employe),
            json!({ "contract_id": terme.contrat, "employee_id": terme.employe }),
        ),
        _ => (
            format!(
                "{} contrats de travail se terminent d'ici le {}, sans contrat suivant. La liste \
                 est dans le rapport du personnel.",
                termes.len(),
                jour(dernier)
            ),
            "/rapports?rapport=staff".to_string(),
            json!({}),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_message_ouvre_la_fiche_ou_la_liste() {
        let terme = |fin: &str| Terme {
            contrat: Uuid::now_v7(),
            employe: Uuid::now_v7(),
            fin: fin.parse().expect("date"),
        };
        assert!(message(&[]).is_none());
        let seul = terme("2027-07-02");
        let (corps, lien, _) = message(std::slice::from_ref(&seul)).expect("message");
        assert!(corps.contains("02/07/2027"), "{corps}");
        assert_eq!(lien, format!("/personnel/{}", seul.employe));
        let (corps, lien, _) = message(&[terme("2027-06-30"), seul]).expect("message");
        assert!(corps.starts_with("2 contrats de travail se terminent d'ici le 02/07/2027"));
        assert_eq!(lien, "/rapports?rapport=staff");
    }
}
