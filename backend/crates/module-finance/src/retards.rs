//! Échéances qui approchent (FR-NTF-003) et échéances dépassées (US-16-02) : le
//! worker prévient les parents, une seule fois par échéance dans chaque cas.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Days, NaiveDate};
use kernel::TenantId;
use serde_json::{Value, json};
use socle::echeances;
use socle::notifier::{Notification, comptes_des_tuteurs, notifier};
use sqlx::PgConnection;
use tenant_db::TenantDb;
use uuid::Uuid;

const NOTIFICATION_RETARD: &str = "invoice.overdue";
const NOTIFICATION_RAPPEL: &str = "invoice.due_soon";
/// Assez tôt pour réunir la somme, assez tard pour ne pas l'oublier.
const JOURS_AVANT: u64 = 3;

#[derive(Debug, sqlx::FromRow)]
pub struct Echeance {
    pub facture: Uuid,
    pub numero: String,
    pub eleve: Uuid,
    pub jour: NaiveDate,
}

/// Prévient les parents des échéances proches ou passées sans être réglées, dans
/// chaque établissement actif. Appelée toutes les heures par le worker ; renvoie
/// le nombre d'échéances signalées.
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
    let mut signalees = 0;
    for avis in [Avis::Retard, Avis::Rappel] {
        let mut tx = base.begin(TenantId::from_uuid(tenant_id), None).await?;
        let nouvelles = avis.deposer(&mut tx, tenant_id).await?;
        if nouvelles > 0 {
            tx.commit().await?;
        }
        signalees += nouvelles;
    }
    Ok(signalees)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Avis {
    Rappel,
    Retard,
}

impl Avis {
    const fn type_code(self) -> &'static str {
        match self {
            Self::Rappel => NOTIFICATION_RAPPEL,
            Self::Retard => NOTIFICATION_RETARD,
        }
    }

    /// Échéances concernées aujourd'hui. Une facture du jour n'est pas rappelée :
    /// la famille vient d'en recevoir l'avis.
    async fn echeances(
        self,
        conn: &mut PgConnection,
        tenant_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Echeance>, sqlx::Error> {
        let (du, au) = match self {
            Self::Rappel => (Some(jour), jour + Days::new(JOURS_AVANT)),
            Self::Retard => (None, jour - Days::new(1)),
        };
        sqlx::query_as(
            "SELECT DISTINCT i.id AS facture, i.number AS numero, i.student_id AS eleve,
                    x.due_date AS jour
             FROM invoices i
             JOIN echeances_en_vigueur x ON x.tenant_id = i.tenant_id AND x.invoice_id = i.id
             WHERE i.tenant_id = $1 AND i.status IN ('issued', 'partially_paid')
               AND x.paid_minor < x.amount_minor AND x.due_date <= $3
               AND ($2::date IS NULL OR (x.due_date >= $2 AND i.issue_date < $2))
             ORDER BY i.id, x.due_date",
        )
        .bind(tenant_id)
        .bind(du)
        .bind(au)
        .fetch_all(conn)
        .await
    }

    async fn deposer(self, tx: &mut PgConnection, tenant_id: Uuid) -> Result<usize, sqlx::Error> {
        let jour = echeances::aujourdhui(tx).await?;
        let mut concernees = self.echeances(tx, tenant_id, jour).await?;
        let cles: Vec<(Uuid, NaiveDate)> = concernees.iter().map(|e| (e.facture, e.jour)).collect();
        let nouvelles: BTreeSet<(Uuid, NaiveDate)> =
            echeances::retenir(tx, tenant_id, self.type_code(), &cles)
                .await?
                .into_iter()
                .collect();
        concernees.retain(|e| nouvelles.contains(&(e.facture, e.jour)));
        for (compte, echeances) in par_compte(tx, tenant_id, &concernees).await? {
            let (titre, (corps, lien, donnees)) = match self {
                Self::Rappel => ("Une échéance approche", rappel(&echeances)),
                Self::Retard => ("Échéance dépassée", message(&echeances)),
            };
            notifier(
                tx,
                tenant_id,
                &[compte],
                &Notification {
                    type_code: self.type_code(),
                    titre,
                    corps: &corps,
                    lien: Some(&lien),
                    donnees,
                },
            )
            .await?;
        }
        Ok(concernees.len())
    }
}

/// Un seul avis par compte, même pour une fratrie ou plusieurs tranches.
async fn par_compte<'a>(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    concernees: &'a [Echeance],
) -> Result<BTreeMap<Uuid, Vec<&'a Echeance>>, sqlx::Error> {
    let mut par_eleve: BTreeMap<Uuid, Vec<&Echeance>> = BTreeMap::new();
    for echeance in concernees {
        par_eleve.entry(echeance.eleve).or_default().push(echeance);
    }
    let eleves: Vec<Uuid> = par_eleve.keys().copied().collect();
    let mut par_compte: BTreeMap<Uuid, Vec<&Echeance>> = BTreeMap::new();
    for (compte, eleve) in comptes_des_tuteurs(conn, tenant_id, &eleves).await? {
        par_compte
            .entry(compte)
            .or_default()
            .extend(&par_eleve[&eleve]);
    }
    Ok(par_compte)
}

type Message = (String, String, Value);

/// Une seule facture se nomme et s'ouvre ; plusieurs se comptent.
fn composer(
    echeances: &[&Echeance],
    seule: impl FnOnce(&Echeance) -> String,
    plusieurs: impl FnOnce(usize) -> String,
) -> Message {
    let factures: BTreeSet<Uuid> = echeances.iter().map(|e| e.facture).collect();
    match echeances.iter().min_by_key(|e| e.jour) {
        Some(premiere) if factures.len() == 1 => (
            seule(premiere),
            format!("/famille/{}?onglet=paiements", premiere.eleve),
            json!({ "invoice_id": premiere.facture, "student_id": premiere.eleve }),
        ),
        _ => (plusieurs(factures.len()), "/famille".to_string(), json!({})),
    }
}

/// Texte sans montant : il se lit dans l'application, après contrôle des droits.
pub fn message(echeances: &[&Echeance]) -> Message {
    const POLITESSE: &str = "Si vous venez de payer, ne tenez pas compte de ce message.";
    composer(
        echeances,
        |facture| {
            format!(
                "La facture {} n'est pas réglée à son échéance du {}. {POLITESSE}",
                facture.numero,
                facture.jour.format("%d/%m/%Y")
            )
        },
        |nombre| {
            format!(
                "{nombre} factures de frais scolaires ne sont pas réglées à leur échéance. \
                 {POLITESSE}"
            )
        },
    )
}

fn rappel(echeances: &[&Echeance]) -> Message {
    composer(
        echeances,
        |facture| {
            format!(
                "La facture {} est à régler au plus tard le {}. Ouvrez l'application pour voir le \
                 montant.",
                facture.numero,
                facture.jour.format("%d/%m/%Y")
            )
        },
        |nombre| {
            format!(
                "{nombre} factures de frais scolaires arrivent à échéance dans les {JOURS_AVANT} \
                 jours. Ouvrez l'application pour voir les montants."
            )
        },
    )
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

        let (corps, _, _) = rappel(&[&tranches[1]]);
        assert!(
            corps.starts_with("La facture FAC-2026-00012 est à régler au plus tard le 15/11/2026."),
            "{corps}"
        );
        assert!(
            rappel(&[&tranches[0], &seconde])
                .0
                .starts_with("2 factures")
        );
    }
}
