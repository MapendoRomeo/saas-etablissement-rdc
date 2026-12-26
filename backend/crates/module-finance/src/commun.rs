//! Lectures partagées par les ressources du module : année scolaire, date de
//! l'établissement, auteurs, fragments JSON des contrats.

use std::collections::HashMap;
use std::str::FromStr;

use chrono::NaiveDate;
use kernel::Devise;
use serde::Serialize;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation, Perimetre};
use uuid::Uuid;

/// « Nom Post-nom Prénom » d'une personne aliasée `p`.
macro_rules! nom_personne {
    () => {
        "concat_ws(' ', p.last_name, nullif(btrim(p.middle_name), ''), p.first_name)"
    };
}
pub(crate) use nom_personne;

/// Facture aliasée `i` qui consomme encore ses remises : ni annulée, ni soldée
/// tout entière par avoir. Sinon, la remise redevient disponible.
macro_rules! consomme_ses_remises {
    () => {
        "i.status <> 'void' AND (i.credited_minor = 0 OR i.credited_minor < i.total_minor)"
    };
}
pub(crate) use consomme_ses_remises;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Annee {
    pub id: Uuid,
    pub nom: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub statut: String,
}

impl Annee {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.nom, "status": self.statut })
    }

    /// Une année clôturée ne reçoit plus ni frais, ni remise, ni facture, et ses
    /// factures ne changent plus (BR-FIN-11). Encaisser un arriéré reste possible.
    pub fn exiger_ouverte(&self) -> Result<(), ErreurApi> {
        if matches!(self.statut.as_str(), "closed" | "archived") {
            return Err(ErreurApi::conflit(
                "YEAR_CLOSED",
                "Cette année scolaire est clôturée : elle n'accepte plus de modification.",
            ));
        }
        Ok(())
    }
}

/// Refuse de changer une écriture d'une année clôturée.
pub async fn exiger_annee_ouverte(op: &mut Operation<'_>, id: Uuid) -> Result<(), ErreurApi> {
    annee(op, Some(id)).await?.exiger_ouverte()
}

/// Année demandée, à défaut l'année active.
pub async fn annee(op: &mut Operation<'_>, demandee: Option<Uuid>) -> Result<Annee, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annee: Option<Annee> = sqlx::query_as(
        "SELECT id, name AS nom, start_date AS debut, end_date AS fin, status AS statut
         FROM academic_years
         WHERE tenant_id = $1 AND CASE WHEN $2::uuid IS NULL THEN status = 'active' ELSE id = $2 END",
    )
    .bind(tenant_id)
    .bind(demandee)
    .fetch_optional(&mut **op)
    .await?;
    annee.ok_or_else(|| match demandee {
        Some(_) => ErreurApi::introuvable("Année scolaire introuvable."),
        None => ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active."),
    })
}

/// Date du jour dans le fuseau de l'établissement : elle date les factures et
/// fait courir les retards.
pub async fn aujourdhui(op: &mut Operation<'_>) -> Result<NaiveDate, ErreurApi> {
    Ok(
        sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenant_courant()")
            .fetch_one(&mut **op)
            .await?,
    )
}

/// Accès réservé à ses propres enfants (ou à soi-même) : les données internes
/// de l'école (brouillons, auteurs, demandes en cours) ne s'affichent pas.
pub fn vue_familiale(perimetre: &Perimetre) -> bool {
    !perimetre.complet && perimetre.classes_visibles().is_empty()
}

pub fn devise(code: &str) -> Result<Devise, ErreurApi> {
    Devise::from_str(code).map_err(|err| ErreurApi::interne(&err))
}

/// `{ id, name }`, ou `null`.
pub fn reference(id: Option<Uuid>, nom: Option<&str>) -> Value {
    match id {
        Some(id) => json!({ "id": id, "name": nom }),
        None => Value::Null,
    }
}

/// Auteurs d'écritures, chargés en une requête pour toute une liste.
pub struct Auteurs(HashMap<Uuid, String>);

impl Auteurs {
    pub async fn charger(
        op: &mut Operation<'_>,
        comptes: impl IntoIterator<Item = Option<Uuid>>,
    ) -> Result<Self, ErreurApi> {
        let mut comptes: Vec<Uuid> = comptes.into_iter().flatten().collect();
        comptes.sort_unstable();
        comptes.dedup();
        if comptes.is_empty() {
            return Ok(Self(HashMap::new()));
        }
        let lignes: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT user_id, label FROM libelles_comptes($1)")
                .bind(&comptes)
                .fetch_all(&mut **op)
                .await?;
        Ok(Self(lignes.into_iter().collect()))
    }

    /// Aucun auteur : vue réduite des familles.
    pub fn masques() -> Self {
        Self(HashMap::new())
    }

    pub fn json(&self, compte: Option<Uuid>) -> Value {
        match compte {
            Some(id) if self.0.contains_key(&id) => json!({ "user_id": id, "label": self.0[&id] }),
            _ => Value::Null,
        }
    }
}

/// Totaux d'une seule devise. USD et CDF ne s'additionnent jamais.
#[derive(Debug, Clone, Default, Serialize, sqlx::FromRow)]
pub struct TotauxDevise {
    pub currency: String,
    pub invoiced_minor: i64,
    pub paid_minor: i64,
    pub balance_minor: i64,
    pub overdue_minor: i64,
}

/// Texte saisi, nettoyé ; signale un champ trop court ou trop long.
pub fn texte(
    champ: &str,
    valeur: &str,
    min: usize,
    max: usize,
    erreurs: &mut Vec<String>,
) -> String {
    let propre = valeur.split_whitespace().collect::<Vec<_>>().join(" ");
    let longueur = propre.chars().count();
    if longueur < min {
        erreurs.push(if min <= 1 {
            format!("{champ} : ce champ est obligatoire.")
        } else {
            format!("{champ} : indiquez au moins {min} caractères.")
        });
    } else if longueur > max {
        erreurs.push(format!("{champ} : {max} caractères au plus."));
    }
    propre
}
