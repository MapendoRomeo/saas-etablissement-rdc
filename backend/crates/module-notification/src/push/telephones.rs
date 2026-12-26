//! Envoi d'une notification à chaque téléphone inscrit de son destinataire.
//!
//! Chaque envoi a sa ligne dans `push_deliveries` : une reprise n'écrit qu'aux
//! téléphones qui n'ont encore rien reçu. L'appel au fournisseur a lieu hors
//! transaction ; si le worker s'arrête entre l'accord du fournisseur et l'écriture
//! du résultat, le message repart avec le même identifiant et le téléphone
//! remplace le premier au lieu d'en montrer deux.

use kernel::TenantId;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{ErreurPush, JetonTelephone, MessagePush, Plateforme, Telephone};
use crate::catalogue;
use crate::envoi::Envois;

#[derive(sqlx::FromRow)]
struct Etat {
    notification_type: String,
    link: Option<String>,
    lue: bool,
    voulu: bool,
    etablissement_actif: bool,
}

/// Message à envoyer, ou `None` si cette notification ne sonne sur aucun téléphone.
fn composer(id: Uuid, etat: Etat) -> Option<MessagePush> {
    let type_connu = catalogue::trouver(&etat.notification_type)?;
    (etat.voulu && !etat.lue && etat.etablissement_actif).then(|| MessagePush {
        notification_id: id,
        titre: type_connu.titre_telephone(),
        categorie: type_connu.categorie,
        lien: etat.link,
    })
}

/// Téléphones servis par une passerelle configurée.
async fn inscrits(
    conn: &mut PgConnection,
    envois: &Envois,
    id: Uuid,
) -> Result<Vec<Telephone>, sqlx::Error> {
    let lignes: Vec<(Uuid, String, bool, String)> =
        sqlx::query_as("SELECT id, platform, sandbox, token FROM notification_telephones($1)")
            .bind(id)
            .fetch_all(conn)
            .await?;
    Ok(lignes
        .into_iter()
        .filter_map(|(id, plateforme, essai, jeton)| {
            let plateforme = Plateforme::depuis_code(&plateforme)?;
            envois.passerelle(plateforme)?;
            Some(Telephone {
                id,
                plateforme,
                essai,
                jeton: JetonTelephone::nouveau(jeton),
            })
        })
        .collect())
}

/// Envoie la notification `id`. Une erreur rendue est reprise par la file, avec un
/// délai croissant.
pub async fn traiter(envois: &Envois, tenant_id: Uuid, id: Uuid) -> Result<(), String> {
    if envois.telephones.is_empty() {
        return Ok(());
    }
    let interne = |erreur: sqlx::Error| format!("base de données : {erreur}");
    let tenant = TenantId::from_uuid(tenant_id);
    let mut tx = envois.db.begin(tenant, None).await.map_err(interne)?;
    let etat: Option<Etat> = sqlx::query_as(
        "SELECT n.notification_type, n.link, n.read_at IS NOT NULL AS lue,
                coalesce(p.push, true) AS voulu, t.status = 'active' AS etablissement_actif
         FROM notifications n
         CROSS JOIN tenant_courant() t
         LEFT JOIN notification_preferences p
           ON p.tenant_id = n.tenant_id AND p.user_id = n.recipient_user_id
          AND p.notification_type = n.notification_type
         WHERE n.tenant_id = $1 AND n.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(interne)?;
    let Some(message) = etat.and_then(|etat| composer(id, etat)) else {
        return Ok(());
    };
    let telephones = inscrits(&mut tx, envois, id).await.map_err(interne)?;
    let reserves: Vec<Uuid> = telephones.iter().map(|telephone| telephone.id).collect();
    // Un jeton renouvelé entre deux essais est une autre ligne, mais le même téléphone :
    // s'il a déjà ce message, on ne le lui renvoie pas.
    let reserves: Vec<Uuid> = sqlx::query_scalar(
        "INSERT INTO push_deliveries (id, tenant_id, notification_id, device_id, attempts)
         SELECT gen_random_uuid(), $1, $2, d.id, 1 FROM device_tokens d
          WHERE d.tenant_id = $1 AND d.id = ANY($3) AND NOT EXISTS (
                SELECT 1 FROM push_deliveries l
                  JOIN device_tokens ancien
                    ON ancien.tenant_id = l.tenant_id AND ancien.id = l.device_id
                 WHERE l.tenant_id = $1 AND l.notification_id = $2 AND l.status = 'sent'
                   AND ancien.session_id = d.session_id AND ancien.id <> d.id)
         ON CONFLICT (tenant_id, notification_id, device_id)
         DO UPDATE SET attempts = push_deliveries.attempts + 1, updated_at = now()
          WHERE push_deliveries.status = 'pending'
         RETURNING device_id",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(&reserves)
    .fetch_all(&mut *tx)
    .await
    .map_err(interne)?;
    tx.commit().await.map_err(interne)?;

    let mut en_panne: Vec<Plateforme> = Vec::new();
    let mut a_reprendre = Ok(());
    for telephone in telephones.iter().filter(|t| reserves.contains(&t.id)) {
        // Un fournisseur en panne l'est pour tous ses téléphones.
        if en_panne.contains(&telephone.plateforme) {
            continue;
        }
        let Some(passerelle) = envois.passerelle(telephone.plateforme) else {
            continue;
        };
        let issue = passerelle.envoyer(telephone, &message).await;
        let mut tx = envois.db.begin(tenant, None).await.map_err(interne)?;
        clore(&mut tx, tenant_id, id, telephone, &issue)
            .await
            .map_err(interne)?;
        tx.commit().await.map_err(interne)?;
        match issue {
            Err(ErreurPush::Sature(motif)) => a_reprendre = Err(motif),
            Err(ErreurPush::Temporaire(motif)) => {
                en_panne.push(telephone.plateforme);
                a_reprendre = Err(motif);
            }
            _ => {}
        }
    }
    a_reprendre
}

/// Écrit l'issue d'un envoi ; un jeton refusé retire ce téléphone, et lui seul.
async fn clore(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    notification_id: Uuid,
    telephone: &Telephone,
    issue: &Result<(), ErreurPush>,
) -> Result<(), sqlx::Error> {
    let (statut, motif) = match issue {
        Ok(()) => ("sent", None),
        Err(ErreurPush::Sature(motif) | ErreurPush::Temporaire(motif)) => {
            ("pending", Some(motif.clone()))
        }
        Err(erreur) => ("failed", Some(erreur.to_string())),
    };
    sqlx::query(
        "UPDATE push_deliveries
            SET status = $4, last_error = $5, updated_at = now(),
                sent_at = CASE WHEN $4 = 'sent' THEN now() END
          WHERE tenant_id = $1 AND notification_id = $2 AND device_id = $3
            AND status = 'pending'",
    )
    .bind(tenant_id)
    .bind(notification_id)
    .bind(telephone.id)
    .bind(statut)
    .bind(&motif)
    .execute(&mut *conn)
    .await?;
    let plateforme = telephone.plateforme.code();
    match issue {
        Ok(()) => tracing::info!(%notification_id, plateforme, "telephone_prevenu"),
        Err(ErreurPush::JetonInvalide) => {
            sqlx::query(
                "UPDATE device_tokens
                    SET token = NULL, disabled_at = now(), disabled_reason = 'rejected'
                  WHERE tenant_id = $1 AND id = $2 AND disabled_at IS NULL",
            )
            .bind(tenant_id)
            .bind(telephone.id)
            .execute(&mut *conn)
            .await?;
            tracing::info!(device_id = %telephone.id, plateforme, "telephone_desactive");
        }
        Err(erreur) => {
            tracing::warn!(%notification_id, plateforme, motif = %erreur, "telephone_non_prevenu");
        }
    }
    Ok(())
}

/// Plus rien ne reprendra cette notification : ses envois en attente sont clos.
pub async fn abandonner(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    notification_id: Uuid,
    motif: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE push_deliveries SET status = 'failed', last_error = $3, updated_at = now()
          WHERE tenant_id = $1 AND notification_id = $2 AND status = 'pending'",
    )
    .bind(tenant_id)
    .bind(notification_id)
    .bind(motif)
    .execute(conn)
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn etat(notification_type: &str) -> Etat {
        Etat {
            notification_type: notification_type.to_string(),
            link: Some("/famille".to_string()),
            lue: false,
            voulu: true,
            etablissement_actif: true,
        }
    }

    #[test]
    fn un_message_lu_refuse_ou_d_une_ecole_fermee_ne_sonne_pas() {
        assert!(composer(Uuid::nil(), etat("reportcard.published")).is_some());
        for modifier in [
            (|e: &mut Etat| e.lue = true) as fn(&mut Etat),
            |e| e.voulu = false,
            |e| e.etablissement_actif = false,
            |e| e.notification_type = "type.inconnu".to_string(),
        ] {
            let mut cas = etat("reportcard.published");
            modifier(&mut cas);
            assert!(composer(Uuid::nil(), cas).is_none());
        }
    }
}
