//! Information des familles sur l'inscription de leur enfant (US-16-02) : le
//! compte de l'élève et ceux de ses parents dont le lien est vérifié. Aucun
//! motif de départ ou de changement ne figure dans le message.

use chrono::NaiveDate;
use kernel::texte::nom_affiche;
use serde_json::json;
use socle::notifier::{Notification, comptes_des_eleves};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::classes::Classe;

const NOTIFICATION_INSCRIPTION: &str = "enrollment.created";
const NOTIFICATION_CLASSE: &str = "enrollment.class_changed";

pub async fn inscription(
    op: &mut Operation<'_>,
    eleve: Uuid,
    classe: &Classe,
) -> Result<(), ErreurApi> {
    let suite = format!(
        "inscription enregistrée en {} pour l'année {}.",
        classe.display_name, classe.year_name
    );
    prevenir(
        op,
        eleve,
        NOTIFICATION_INSCRIPTION,
        "Inscription enregistrée",
        &suite,
    )
    .await
}

pub async fn changement(
    op: &mut Operation<'_>,
    eleve: Uuid,
    classe: &str,
    date: NaiveDate,
) -> Result<(), ErreurApi> {
    let suite = format!(
        "passage en classe de {classe} le {}.",
        date.format("%d/%m/%Y")
    );
    prevenir(
        op,
        eleve,
        NOTIFICATION_CLASSE,
        "Changement de classe",
        &suite,
    )
    .await
}

pub async fn depart(
    op: &mut Operation<'_>,
    eleve: Uuid,
    classe: &str,
    date: NaiveDate,
) -> Result<(), ErreurApi> {
    let suite = format!(
        "l'inscription en {classe} a pris fin le {}.",
        date.format("%d/%m/%Y")
    );
    prevenir(
        op,
        eleve,
        NOTIFICATION_CLASSE,
        "Départ de l'établissement",
        &suite,
    )
    .await
}

async fn prevenir(
    op: &mut Operation<'_>,
    eleve: Uuid,
    type_code: &str,
    titre: &str,
    suite: &str,
) -> Result<(), ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let comptes = comptes_des_eleves(&mut *op, tenant, &[eleve]).await?;
    if comptes.is_empty() {
        return Ok(());
    }
    let (nom, post_nom, prenom): (String, Option<String>, String) = sqlx::query_as(
        "SELECT p.last_name, p.middle_name, p.first_name
         FROM students s JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.tenant_id = $1 AND s.id = $2",
    )
    .bind(tenant)
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?;
    op.notifier(
        &comptes,
        &Notification {
            type_code,
            titre,
            corps: &format!(
                "{} : {suite}",
                nom_affiche(&nom, post_nom.as_deref(), &prenom)
            ),
            lien: Some(&format!("/famille/{eleve}")),
            donnees: json!({ "student_id": eleve }),
        },
    )
    .await?;
    Ok(())
}
