//! Contrôles communs à tout mouvement d'argent : mode actif, référence quand le
//! mode l'exige, session de caisse ouverte dans la bonne devise pour des espèces.

use kernel::Devise;
use serde_json::json;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::commun::Controle;
use crate::sessions::solde_attendu;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sens {
    /// Encaissement.
    Entree,
    /// Remboursement ou dépense.
    Sortie,
}

#[derive(Debug, sqlx::FromRow)]
pub struct Mode {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    requires_reference: bool,
    active: bool,
}

impl Mode {
    pub fn especes(&self) -> bool {
        self.kind == "cash"
    }
}

#[derive(Debug)]
pub struct CaisseOuverte {
    pub id: Uuid,
    pub session: Uuid,
}

#[derive(Debug)]
pub struct Versement {
    pub mode: Mode,
    pub reference: Option<String>,
    pub caisse: Option<CaisseOuverte>,
}

pub struct Moyen<'a> {
    pub mode: Uuid,
    pub caisse: Option<Uuid>,
    pub reference: Option<&'a str>,
}

/// Contrôle le moyen de paiement et réserve la session de caisse jusqu'à la fin
/// de la transaction : une clôture simultanée attend, ou l'emporte.
pub async fn controler(
    op: &mut Operation<'_>,
    sens: Sens,
    montant: i64,
    devise: Devise,
    moyen: Moyen<'_>,
) -> Result<Versement, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mode: Mode = sqlx::query_as(
        "SELECT id, name, kind, requires_reference, active FROM payment_methods
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(moyen.mode)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Mode de paiement introuvable."))?;
    if !mode.active {
        return Err(ErreurApi::regle(
            "PAYMENT_METHOD_INACTIVE",
            format!("Le mode de paiement « {} » est désactivé.", mode.name),
        ));
    }
    let mut controle = Controle::default();
    let reference = controle.facultatif("reference", moyen.reference, 100);
    if mode.requires_reference && reference.is_none() {
        controle.refuser("reference", "indiquez la référence de l'opération.");
    }
    if mode.especes() && moyen.caisse.is_none() {
        controle.refuser(
            "cash_register_id",
            "choisissez la caisse qui tient ces espèces.",
        );
    }
    if sens == Sens::Sortie && !mode.especes() && moyen.caisse.is_some() {
        controle.refuser(
            "cash_register_id",
            "une caisse n'intervient que pour des espèces.",
        );
    }
    controle.conclure()?;
    let caisse = match moyen.caisse {
        Some(caisse) => Some(reserver_caisse(op, sens, montant, devise, caisse).await?),
        None => None,
    };
    Ok(Versement {
        mode,
        reference,
        caisse,
    })
}

async fn reserver_caisse(
    op: &mut Operation<'_>,
    sens: Sens,
    montant: i64,
    devise: Devise,
    caisse: Uuid,
) -> Result<CaisseOuverte, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (nom, devise_caisse, active): (String, String, bool) = sqlx::query_as(
        "SELECT name, currency, active FROM cash_registers WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(caisse)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Caisse introuvable."))?;
    if !active {
        return Err(ErreurApi::regle(
            "CASH_REGISTER_INACTIVE",
            format!("La caisse « {nom} » est désactivée."),
        ));
    }
    if devise_caisse != devise.code() {
        return Err(ErreurApi::regle(
            "CASH_CURRENCY_MISMATCH",
            format!("La caisse « {nom} » tient des {devise_caisse}, pas des {devise}."),
        ));
    }
    // Des encaissements simultanés partagent la session ; une sortie la prend
    // seule, sinon deux sorties pourraient dépasser le même solde.
    let verrou = match sens {
        Sens::Entree => {
            "SELECT id FROM cash_sessions
              WHERE tenant_id = $1 AND cash_register_id = $2 AND status = 'open' FOR SHARE"
        }
        Sens::Sortie => {
            "SELECT id FROM cash_sessions
              WHERE tenant_id = $1 AND cash_register_id = $2 AND status = 'open' FOR UPDATE"
        }
    };
    let session: Uuid = sqlx::query_scalar(verrou)
        .bind(tenant_id)
        .bind(caisse)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| {
            ErreurApi::conflit(
                "CASH_SESSION_REQUIRED",
                format!("La caisse « {nom} » n'est pas ouverte. Ouvrez-la avant cette opération."),
            )
        })?;
    if sens == Sens::Sortie {
        let disponible = solde_attendu(op, session).await?;
        if disponible < montant {
            return Err(ErreurApi::regle(
                "CASH_BALANCE_INSUFFICIENT",
                format!("La caisse « {nom} » ne contient pas assez d'espèces pour cette sortie."),
            )
            .avec_donnees(json!({ "available_minor": disponible, "currency": devise })));
        }
    }
    Ok(CaisseOuverte {
        id: caisse,
        session,
    })
}

/// Session ouverte qui reçoit des espèces rendues à l'école.
pub async fn reserver_retour(
    op: &mut Operation<'_>,
    montant: i64,
    devise: Devise,
    caisse: Uuid,
) -> Result<Uuid, ErreurApi> {
    let caisse = reserver_caisse(op, Sens::Entree, montant, devise, caisse).await?;
    Ok(caisse.session)
}
