//! Lectures et contrôles partagés par les ressources du module.

use std::str::FromStr;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use kernel::{Devise, Taux};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation, Perimetre};
use uuid::Uuid;

/// Plafond technique en unité mineure : très au-delà des besoins d'une école,
/// il écarte une faute de frappe et tout débordement de calcul.
pub const MONTANT_MAX: i64 = 1_000_000_000_000;

/// Permissions qui donnent accès aux moyens d'encaissement et à la trésorerie.
/// `payment.read` n'en fait pas partie : les parents la détiennent.
pub const LECTURE_TRESORERIE: &[&str] = &["payment.create", "expense.read", "fee.manage"];

/// « Nom Post-nom Prénom » d'une personne aliasée `pe`.
macro_rules! nom_personne {
    () => {
        "concat_ws(' ', pe.last_name, nullif(btrim(pe.middle_name), ''), pe.first_name)"
    };
}
pub(crate) use nom_personne;

pub fn devise(code: &str) -> Result<Devise, ErreurApi> {
    Devise::from_str(code).map_err(|err| ErreurApi::interne(&err))
}

/// Établissement courant : devise de référence, fuseau et date locale.
pub struct Etablissement {
    pub nom: String,
    pub devise: Devise,
    pub fuseau: String,
    pub jour: NaiveDate,
}

impl Etablissement {
    pub async fn lire(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let (nom, code, fuseau, jour): (String, String, String, NaiveDate) = sqlx::query_as(
            "SELECT name, base_currency, timezone, (now() AT TIME ZONE timezone)::date
             FROM tenant_courant()",
        )
        .fetch_one(&mut **op)
        .await?;
        Ok(Self {
            nom,
            devise: devise(&code)?,
            fuseau,
            jour,
        })
    }

    /// Année calendaire portée par les numéros de pièces.
    pub fn annee_civile(&self) -> i32 {
        self.jour.year()
    }
}

/// Année scolaire à laquelle rattacher une écriture : l'année active, à défaut
/// celle proposée (facture réglée pendant l'intersession).
pub async fn annee_scolaire(
    op: &mut Operation<'_>,
    a_defaut: Option<Uuid>,
) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let active: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM academic_years WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(tenant_id)
    .fetch_optional(&mut **op)
    .await?;
    active
        .or(a_defaut)
        .ok_or_else(|| ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active."))
}

/// Une écriture appartient à l'année qu'elle porte : celle d'une année clôturée
/// ne change plus (BR-FIN-11). L'année se rouvre, avec un motif, dans les réglages.
pub async fn annee_close(op: &mut Operation<'_>, annee: Uuid) -> Result<bool, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT status IN ('closed', 'archived') FROM academic_years
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(annee)
    .fetch_one(&mut **op)
    .await?)
}

#[derive(Debug, Clone)]
pub struct TauxEnVigueur {
    pub id: Uuid,
    pub taux: Taux,
    pub effective_at: DateTime<Utc>,
}

impl TauxEnVigueur {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "from_currency": self.taux.de,
            "to_currency": self.taux.vers,
            "rate": self.taux.valeur.to_string(),
            "effective_at": self.effective_at,
        })
    }
}

/// Dernier taux validé dont la date d'effet est passée, USD vers CDF de
/// préférence (sens affiché par le module Factures). `au` : taux en vigueur à la
/// fin de ce jour, pour de l'argent reçu avant sa saisie.
pub async fn taux_en_vigueur(
    op: &mut Operation<'_>,
    au: Option<NaiveDate>,
) -> Result<Option<TauxEnVigueur>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ligne: Option<(Uuid, String, String, Decimal, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, from_currency, to_currency, rate, effective_at FROM exchange_rates
         WHERE tenant_id = $1 AND status IN ('validated', 'locked') AND effective_at <= now()
           -- Avant minuit : un taux qui commence le lendemain à 0 h ne vaut pas ce jour-là.
           AND ($2::date IS NULL OR effective_at < ($2::date + 1)::timestamp
                AT TIME ZONE (SELECT timezone FROM tenant_courant()))
         ORDER BY (from_currency = 'USD') DESC, effective_at DESC LIMIT 1",
    )
    .bind(tenant_id)
    .bind(au)
    .fetch_optional(&mut **op)
    .await?;
    ligne
        .map(|(id, de, vers, valeur, effective_at)| {
            Ok(TauxEnVigueur {
                id,
                taux: Taux {
                    de: devise(&de)?,
                    vers: devise(&vers)?,
                    valeur,
                },
                effective_at,
            })
        })
        .transpose()
}

/// Taux à appliquer maintenant. Un taux annoncé par le client mais remplacé
/// depuis est refusé : l'utilisateur doit revoir l'équivalent avant de confirmer.
pub async fn exiger_taux(
    op: &mut Operation<'_>,
    annonce: Option<Uuid>,
    au: Option<NaiveDate>,
) -> Result<TauxEnVigueur, ErreurApi> {
    let taux = taux_en_vigueur(op, au).await?.ok_or_else(|| {
        ErreurApi::regle(
            "EXCHANGE_RATE_REQUIRED",
            "Aucun taux de change validé n'est en vigueur. Faites valider un taux avant cette opération.",
        )
    })?;
    if annonce.is_some_and(|id| id != taux.id) {
        return Err(ErreurApi::conflit(
            "EXCHANGE_RATE_OUTDATED",
            "Le taux de change a changé depuis l'affichage. Vérifiez le nouvel équivalent avant de confirmer.",
        )
        .avec_donnees(json!({ "exchange_rate": taux.json() })));
    }
    Ok(taux)
}

/// Verrouille le taux au premier usage (DM-INV-016).
pub async fn verrouiller_taux(op: &mut Operation<'_>, taux: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let _: Decimal = sqlx::query_scalar("SELECT finance_utiliser_taux($1, $2)")
        .bind(tenant_id)
        .bind(taux)
        .fetch_one(&mut **op)
        .await?;
    Ok(())
}

/// Séparation des tâches : l'auteur d'une demande ne la décide pas.
pub fn exiger_autre_personne(auteur: Uuid, decideur: Uuid) -> Result<(), ErreurApi> {
    if auteur == decideur {
        return Err(ErreurApi::conflit(
            "SEPARATION_OF_DUTIES",
            "Vous êtes l'auteur de cette demande : une autre personne autorisée doit la décider.",
        ));
    }
    Ok(())
}

/// Élève hors périmètre : `404`, comme s'il n'existait pas. L'existence se
/// vérifie aussi : un périmètre complet accepte n'importe quel identifiant.
pub async fn exiger_eleve(
    op: &mut Operation<'_>,
    permission: &str,
    eleve: Uuid,
    message: &'static str,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM students WHERE tenant_id = $1 AND id = $2)",
    )
    .bind(tenant_id)
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?;
    let perimetre = op.perimetre(permission).await?;
    if existe && perimetre.couvre_eleve(&mut *op, tenant_id, eleve).await? {
        Ok(())
    } else {
        Err(ErreurApi::introuvable(message))
    }
}

/// Accès limité à ses enfants (ou à soi-même) : les données internes de l'école
/// ne s'affichent pas. Même définition que le module Factures.
pub fn vue_familiale(perimetre: &Perimetre) -> bool {
    !perimetre.complet && perimetre.classes_visibles().is_empty()
}

/// Rassemble les erreurs de saisie pour les renvoyer en une fois.
#[derive(Debug, Default)]
pub struct Controle(Vec<String>);

impl Controle {
    pub fn refuser(&mut self, champ: &str, message: &str) {
        self.0.push(format!("{champ} : {message}"));
    }

    pub fn texte(&mut self, champ: &str, valeur: &str, min: usize, max: usize) -> String {
        let propre = valeur.split_whitespace().collect::<Vec<_>>().join(" ");
        let longueur = propre.chars().count();
        if longueur == 0 && min > 0 {
            self.refuser(champ, "ce champ est obligatoire.");
        } else if longueur < min {
            self.refuser(champ, &format!("indiquez au moins {min} caractères."));
        } else if longueur > max {
            self.refuser(champ, &format!("{max} caractères au plus."));
        }
        propre
    }

    pub fn facultatif(&mut self, champ: &str, valeur: Option<&str>, max: usize) -> Option<String> {
        let propre = self.texte(champ, valeur.unwrap_or_default(), 0, max);
        (!propre.is_empty()).then_some(propre)
    }

    pub fn montant(&mut self, champ: &str, valeur: i64, min: i64) {
        if valeur < min {
            self.refuser(
                champ,
                if min > 0 {
                    "le montant doit être supérieur à zéro."
                } else {
                    "le montant ne peut pas être négatif."
                },
            );
        } else if valeur > MONTANT_MAX {
            self.refuser(champ, "ce montant est trop élevé.");
        }
    }

    pub fn devise(&mut self, champ: &str, valeur: &str) -> Devise {
        Devise::from_str(valeur).unwrap_or_else(|_| {
            self.refuser(champ, "choisissez USD ou CDF.");
            Devise::Usd
        })
    }

    /// Code court saisi, ou déduit du nom : « Mobile money » → `MOBILE_MONEY`.
    pub fn code(&mut self, saisi: Option<&str>, nom: &str) -> String {
        let code: String = kernel::texte::normaliser(saisi.unwrap_or(nom))
            .to_uppercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(20)
            .collect();
        let code = code.trim_matches('_').to_string();
        if code.is_empty() {
            self.refuser("code", "indiquez un code de lettres ou de chiffres.");
        }
        code
    }

    pub fn conclure(self) -> Result<(), ErreurApi> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(self.0))
        }
    }
}

/// Copie d'une ressource pour le journal d'audit, sans les champs calculés ni
/// les libellés de comptes.
pub fn pour_audit(ressource: &Value, exclus: &[&str]) -> Value {
    let mut copie = ressource.clone();
    if let Some(objet) = copie.as_object_mut() {
        for champ in exclus {
            objet.remove(*champ);
        }
    }
    copie
}

/// Recherche `ILIKE`/`LIKE` : les jokers saisis restent des caractères.
pub fn motif(recherche: &str) -> String {
    let echappe = recherche
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{echappe}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_controle_rassemble_les_erreurs_et_nettoie_les_textes() {
        let mut controle = Controle::default();
        assert_eq!(
            controle.texte("payer_name", "  Irène   Kabila ", 2, 40),
            "Irène Kabila"
        );
        assert_eq!(controle.facultatif("reference", Some("  "), 10), None);
        controle.montant("amount_minor", 0, 1);
        controle.montant("opening_balance_minor", 0, 0);
        controle.devise("currency", "EUR");
        controle.texte("reason", "non", 5, 40);
        assert_eq!(
            controle.0,
            [
                "amount_minor : le montant doit être supérieur à zéro.",
                "currency : choisissez USD ou CDF.",
                "reason : indiquez au moins 5 caractères.",
            ]
        );
    }

    #[test]
    fn un_code_se_deduit_du_nom() {
        let mut controle = Controle::default();
        assert_eq!(
            controle.code(None, "Espèces à l'école"),
            "ESPECES_A_L_ECOLE"
        );
        assert_eq!(controle.code(Some("mm-01"), "Mobile money"), "MM_01");
        assert!(controle.conclure().is_ok());
        let mut vide = Controle::default();
        vide.code(None, "…");
        assert!(vide.conclure().is_err());
    }

    #[test]
    fn un_joker_saisi_reste_un_caractere() {
        assert_eq!(motif("50%_a"), "%50\\%\\_a%");
    }
}
