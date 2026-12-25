//! Outils partagés par les ressources de la paie.

use std::collections::HashMap;
use std::str::FromStr;

use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::HeaderMap;
use axum::http::request::Parts;
use chrono::NaiveDate;
use kernel::Devise;
use rust_decimal::Decimal;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use socle::mfa::valider_jeton_step_up;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation};
use uuid::Uuid;

/// Plafond technique en unité mineure : très au-delà d'un salaire, il écarte
/// une faute de frappe et tout débordement de calcul.
pub const MONTANT_MAX: i64 = 1_000_000_000_000;

/// Identifiant de chemin. Mal formé, il ne désigne rien : `404`.
pub struct Identifiant(pub Uuid);

impl<S: Send + Sync> FromRequestParts<S> for Identifiant {
    type Rejection = ErreurApi;

    async fn from_request_parts(parts: &mut Parts, etat: &S) -> Result<Self, Self::Rejection> {
        Path::<Uuid>::from_request_parts(parts, etat)
            .await
            .map(|Path(id)| Self(id))
            .map_err(|_| introuvable())
    }
}

/// Deux identifiants de chemin : contrat puis rattachement.
pub struct Identifiants(pub Uuid, pub Uuid);

impl<S: Send + Sync> FromRequestParts<S> for Identifiants {
    type Rejection = ErreurApi;

    async fn from_request_parts(parts: &mut Parts, etat: &S) -> Result<Self, Self::Rejection> {
        Path::<(Uuid, Uuid)>::from_request_parts(parts, etat)
            .await
            .map(|Path((premier, second))| Self(premier, second))
            .map_err(|_| introuvable())
    }
}

/// Filtres d'une liste, refusés dans l'enveloppe d'erreur commune.
pub struct Filtres<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Filtres<T> {
    type Rejection = ErreurApi;

    async fn from_request_parts(parts: &mut Parts, etat: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, etat)
            .await
            .map(|Query(filtres)| Self(filtres))
            .map_err(|_| ErreurApi::validation(vec!["filtres : valeur invalide.".into()]))
    }
}

/// Corps facultatif d'une action : absent, il vaut la valeur par défaut.
pub struct CorpsFacultatif<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Default> FromRequest<S> for CorpsFacultatif<T> {
    type Rejection = ErreurApi;

    async fn from_request(requete: Request, etat: &S) -> Result<Self, Self::Rejection> {
        if requete.headers().contains_key("content-type") {
            Corps::from_request(requete, etat)
                .await
                .map(|Corps(corps)| Self(corps))
        } else {
            Ok(Self(T::default()))
        }
    }
}

/// Comme [`Acteur::ouvrir_etablissement`], avec une des permissions : un salaire
/// n'appartient à aucune classe.
pub async fn ouvrir_avec_une<'a>(
    acteur: &'a Acteur,
    etat: &'a AppState,
    permissions: &[&str],
) -> Result<Operation<'a>, ErreurApi> {
    let mut op = acteur.ouvrir_avec_une(etat, permissions).await?;
    for permission in permissions {
        if op.perimetre(permission).await?.complet {
            return Ok(op);
        }
    }
    Err(ErreurApi::interdit())
}

/// Exige en plus une permission, elle aussi pour tout l'établissement.
pub async fn exiger_partout(op: &mut Operation<'_>, permission: &str) -> Result<(), ErreurApi> {
    if op.perimetre(permission).await?.complet {
        Ok(())
    } else {
        Err(ErreurApi::interdit())
    }
}

pub fn introuvable() -> ErreurApi {
    ErreurApi::introuvable("Élément introuvable.")
}

/// Règle métier (`422`) rattachée à un champ du formulaire.
pub fn regle_champ(code: &'static str, champ: &str, message: &str) -> ErreurApi {
    ErreurApi::regle(code, message.to_string()).avec_details(vec![format!("{champ} : {message}")])
}

/// Devise déjà contrôlée par une contrainte de la base.
pub fn devise(code: &str) -> Result<Devise, ErreurApi> {
    Devise::from_str(code).map_err(|err| ErreurApi::interne(&err))
}

/// Rassemble les erreurs de saisie pour refuser en une fois.
#[derive(Default)]
pub struct Controle(Vec<String>);

impl Controle {
    pub fn refuser(&mut self, champ: &str, message: &str) {
        self.0.push(format!("{champ} : {message}"));
    }

    /// Texte obligatoire, espaces réduits.
    pub fn texte(
        &mut self,
        champ: &str,
        valeur: &str,
        (minimum, maximum): (usize, usize),
        manquant: &str,
    ) -> String {
        let texte = valeur.split_whitespace().collect::<Vec<_>>().join(" ");
        let longueur = texte.chars().count();
        if longueur < minimum {
            self.refuser(champ, manquant);
        } else if longueur > maximum {
            self.refuser(champ, &format!("{maximum} caractères au plus."));
        }
        texte
    }

    pub fn montant(&mut self, champ: &str, valeur: i64, minimum: i64) {
        if valeur < minimum {
            self.refuser(champ, "Indiquez un montant positif.");
        } else if valeur > MONTANT_MAX {
            self.refuser(champ, "Ce montant est trop élevé.");
        }
    }

    pub fn pourcentage(&mut self, champ: &str, valeur: Decimal) {
        if valeur <= Decimal::ZERO || valeur > Decimal::ONE_HUNDRED {
            self.refuser(
                champ,
                "Indiquez un pourcentage supérieur à 0 et de 100 au plus.",
            );
        } else if valeur.normalize().scale() > 4 {
            self.refuser(champ, "Quatre décimales au plus.");
        }
    }

    pub fn conclure(self) -> Result<(), ErreurApi> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(self.0))
        }
    }
}

/// Établissement courant : nom, devise de référence et date locale.
pub struct Etablissement {
    pub nom: String,
    pub devise: Devise,
    pub jour: NaiveDate,
}

impl Etablissement {
    pub async fn lire(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let (nom, code, jour): (String, String, NaiveDate) = sqlx::query_as(
            "SELECT name, base_currency, (now() AT TIME ZONE timezone)::date
             FROM tenant_courant()",
        )
        .fetch_one(&mut **op)
        .await?;
        Ok(Self {
            nom,
            devise: devise(&code)?,
            jour,
        })
    }
}

/// `salary.read` protège tous les montants : sans elle, ou si elle ne vient que
/// d'un rôle limité à certaines classes, ils valent `null`. Celui qui approuve
/// un cycle en voit tout de même la masse salariale (UC-PAY-002), jamais le
/// salaire de chacun.
#[derive(Debug, Clone, Copy)]
pub struct Montants {
    pub visibles: bool,
    /// Totaux d'un cycle, par devise.
    pub totaux: bool,
}

impl Montants {
    pub async fn de(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let visibles = op.perimetre("salary.read").await?.complet;
        Ok(Self {
            visibles,
            totaux: visibles || op.perimetre("payroll.approve").await?.complet,
        })
    }

    pub fn json(self, montant: impl Into<Option<i64>>) -> Value {
        Self::si(self.visibles, montant.into())
    }

    pub fn total(self, montant: impl Into<Option<i64>>) -> Value {
        Self::si(self.totaux, montant.into())
    }

    fn si(visible: bool, montant: Option<i64>) -> Value {
        montant
            .filter(|_| visible)
            .map_or(Value::Null, |montant| json!(montant))
    }
}

/// Pourcentage sans zéros superflus : `"5"`, `"7.5"`.
pub fn taux_json(taux: Option<Decimal>) -> Value {
    taux.map_or(Value::Null, |taux| json!(taux.normalize().to_string()))
}

/// Noms des auteurs d'écritures, lus en une requête.
pub struct Auteurs(HashMap<Uuid, String>);

impl Auteurs {
    pub async fn lire(
        op: &mut Operation<'_>,
        comptes: impl IntoIterator<Item = Option<Uuid>>,
    ) -> Result<Self, ErreurApi> {
        let mut comptes: Vec<Uuid> = comptes.into_iter().flatten().collect();
        comptes.sort_unstable();
        comptes.dedup();
        let libelles: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT user_id, label FROM libelles_comptes($1)")
                .bind(&comptes)
                .fetch_all(&mut **op)
                .await?;
        Ok(Self(libelles.into_iter().collect()))
    }

    pub fn nom(&self, compte: Uuid) -> &str {
        self.0.get(&compte).map_or("Compte retiré", String::as_str)
    }

    pub fn json(&self, compte: Option<Uuid>) -> Value {
        compte.map_or(
            Value::Null,
            |compte| json!({ "user_id": compte, "label": self.nom(compte) }),
        )
    }
}

/// Confirmation renforcée de l'approbation et du versement : exigée des
/// comptes protégés par MFA (architecture § 7.4).
pub async fn exiger_confirmation(
    op: &mut Operation<'_>,
    etat: &AppState,
    entetes: &HeaderMap,
) -> Result<(), ErreurApi> {
    let user_id = op.acteur.user_id();
    let mfa_active: Option<bool> =
        sqlx::query_scalar("SELECT mfa_active FROM iam_etat_mfa_utilisateur($1)")
            .bind(user_id)
            .fetch_optional(&mut **op)
            .await?;
    if mfa_active == Some(true) {
        valider_jeton_step_up(etat, &op.acteur.contexte, entetes, &op.acteur.session)?;
    }
    Ok(())
}

/// Séparation des tâches refusée de façon lisible, avant la contrainte en base.
pub fn separation(message: &'static str) -> ErreurApi {
    ErreurApi::conflit("SEPARATION_OF_DUTIES", message)
}
