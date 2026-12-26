//! Outils partagés par les ressources du module : paramètres de requête,
//! contrôle de saisie, noms affichés et date du jour.

use std::collections::HashMap;

use axum::extract::{FromRequestParts, Path, Query};
use axum::http::request::Parts;
use chrono::NaiveDate;
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

/// Identifiant de chemin. Mal formé, il ne désigne rien : `404`.
pub struct Identifiant(pub Uuid);

impl<S: Send + Sync> FromRequestParts<S> for Identifiant {
    type Rejection = ErreurApi;

    async fn from_request_parts(parts: &mut Parts, etat: &S) -> Result<Self, Self::Rejection> {
        Path::<Uuid>::from_request_parts(parts, etat)
            .await
            .map(|Path(id)| Self(id))
            .map_err(|_| ErreurApi::introuvable("Élément introuvable."))
    }
}

/// Filtres d'une lecture, refusés dans l'enveloppe d'erreur commune.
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

/// La permission vaut-elle pour tout l'établissement ? Un employé, un contrat et
/// un salaire n'appartiennent à aucune classe : un rôle limité à une classe, un
/// niveau ou un campus n'y donne pas accès, même avec la permission (US-03-03,
/// FR-IAM-014).
pub async fn partout(op: &mut Operation<'_>, permission: &str) -> Result<bool, ErreurApi> {
    Ok(op.perimetre(permission).await?.complet)
}

pub async fn exiger_partout(op: &mut Operation<'_>, permission: &str) -> Result<(), ErreurApi> {
    if partout(op, permission).await? {
        Ok(())
    } else {
        Err(ErreurApi::interdit())
    }
}

/// Recherche saisie par l'utilisateur, découpée pour la clé `search_name`.
pub fn recherche(saisie: Option<&str>) -> Option<String> {
    saisie.map(normaliser).filter(|texte| !texte.is_empty())
}

/// Rassemble les erreurs de saisie avant de refuser en une fois. Le préfixe
/// désigne l'objet imbriqué (`contract.`) auquel appartiennent les champs.
#[derive(Default)]
pub struct Controle {
    prefixe: &'static str,
    erreurs: Vec<String>,
}

impl Controle {
    pub fn de(prefixe: &'static str) -> Self {
        Self {
            prefixe,
            erreurs: Vec::new(),
        }
    }

    pub fn refuser(&mut self, champ: &str, message: &str) {
        self.erreurs
            .push(format!("{}{champ} : {message}", self.prefixe));
    }

    /// Ligne de texte obligatoire, espaces réduits.
    pub fn requis(
        &mut self,
        champ: &str,
        valeur: Option<&str>,
        maximum: usize,
        manquant: &str,
    ) -> String {
        let texte = self.ligne(champ, valeur, maximum);
        if texte.is_none() {
            self.refuser(champ, manquant);
        }
        texte.unwrap_or_default()
    }

    /// Ligne de texte facultative, espaces réduits ; vide vaut absente.
    pub fn ligne(&mut self, champ: &str, valeur: Option<&str>, maximum: usize) -> Option<String> {
        let texte = valeur?.split_whitespace().collect::<Vec<_>>().join(" ");
        self.borner(champ, texte, maximum)
    }

    /// Texte libre facultatif : les retours à la ligne sont conservés.
    pub fn libre(&mut self, champ: &str, valeur: Option<&str>, maximum: usize) -> Option<String> {
        self.borner(champ, valeur?.trim().to_string(), maximum)
    }

    fn borner(&mut self, champ: &str, texte: String, maximum: usize) -> Option<String> {
        if texte.is_empty() {
            return None;
        }
        if texte.chars().count() > maximum {
            self.refuser(champ, &format!("{maximum} caractères au plus."));
        }
        Some(texte)
    }

    /// Valeur obligatoire d'un autre type (date, identifiant, montant).
    pub fn present<T>(&mut self, champ: &str, valeur: Option<T>, manquant: &str) -> Option<T> {
        if valeur.is_none() {
            self.refuser(champ, manquant);
        }
        valeur
    }

    /// Code court : majuscules, sans espace.
    pub fn code(&mut self, champ: &str, valeur: Option<&str>) -> Option<String> {
        let code = valeur?.trim().to_uppercase();
        if code.is_empty() {
            return None;
        }
        if code.chars().count() > 30
            || !code
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        {
            self.refuser(
                champ,
                "30 caractères au plus : lettres, chiffres, tiret, point.",
            );
        }
        Some(code)
    }

    /// Heures par semaine, au dixième.
    pub fn heures(&mut self, champ: &str, valeur: Option<Decimal>) -> Option<Decimal> {
        let heures = valeur?;
        if heures <= Decimal::ZERO || heures > Decimal::from(60) || heures.normalize().scale() > 1 {
            self.refuser(
                champ,
                "Les heures vont de 0,1 à 60 par semaine, avec une décimale au plus.",
            );
        }
        Some(heures)
    }

    pub fn absorber(&mut self, autre: Self) {
        self.erreurs.extend(autre.erreurs);
    }

    pub fn verifier(self) -> Result<(), ErreurApi> {
        if self.erreurs.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(self.erreurs))
        }
    }
}

/// Règle métier (`422`) rattachée à un champ du formulaire.
pub fn regle_champ(code: &'static str, champ: &str, message: String) -> ErreurApi {
    let detail = format!("{champ} : {message}");
    ErreurApi::regle(code, message).avec_details(vec![detail])
}

/// Conflit (`409`) rattaché à un champ du formulaire.
pub fn conflit_champ(code: &'static str, champ: &str, message: &str) -> ErreurApi {
    ErreurApi::conflit(code, message.to_string()).avec_details(vec![format!("{champ} : {message}")])
}

/// Exige la version lue par le client (concurrence optimiste).
pub fn exiger_version(lue: i64, actuelle: i64) -> Result<(), ErreurApi> {
    if lue == actuelle {
        Ok(())
    } else {
        Err(ErreurApi::version_perimee())
    }
}

/// Date affichée dans un message : « 24/12/2026 ».
pub fn jour(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

/// Date du jour dans le fuseau de l'établissement.
pub async fn aujourd_hui(op: &mut Operation<'_>) -> Result<NaiveDate, ErreurApi> {
    Ok(
        sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenant_courant()")
            .fetch_one(&mut **op)
            .await?,
    )
}

/// Nom d'une personne, tel que lu en base.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Personne {
    pub person_id: Uuid,
    pub last_name: String,
    pub middle_name: Option<String>,
    pub first_name: String,
}

impl Personne {
    pub fn affiche(&self) -> String {
        nom_affiche(
            &self.last_name,
            self.middle_name.as_deref(),
            &self.first_name,
        )
    }

    /// Forme partagée `PersonRef`.
    pub fn en_json(&self) -> Value {
        json!({
            "id": self.person_id,
            "last_name": self.last_name,
            "middle_name": self.middle_name,
            "first_name": self.first_name,
            "display_name": self.affiche(),
        })
    }
}

/// Auteurs d'écritures, sous la forme partagée `Actor`.
pub struct Auteurs(HashMap<Uuid, String>);

impl Auteurs {
    pub async fn charger(op: &mut Operation<'_>, comptes: &[Uuid]) -> Result<Self, ErreurApi> {
        let libelles: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT user_id, label FROM libelles_comptes($1)")
                .bind(comptes)
                .fetch_all(&mut **op)
                .await?;
        Ok(Self(libelles.into_iter().collect()))
    }

    pub fn en_json(&self, compte: Uuid) -> Value {
        json!({ "user_id": compte, "label": self.0.get(&compte) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_erreurs_de_saisie_sont_rassemblees_avec_leur_prefixe() {
        let mut controle = Controle::de("contract.");
        controle.requis("reason", Some("   "), 10, "Indiquez un motif.");
        controle.ligne("title", Some("beaucoup trop long"), 5);
        let erreur = controle.verifier().expect_err("saisie invalide");
        let texte = format!("{erreur:?}");
        assert!(texte.contains("contract.reason : Indiquez un motif."));
        assert!(texte.contains("contract.title : 5 caractères au plus."));
    }

    #[test]
    fn les_heures_sont_positives_et_au_dixieme() {
        let lire = |texte: &str| {
            let mut controle = Controle::default();
            controle.heures("weekly_hours", texte.parse().ok());
            controle.verifier().is_ok()
        };
        assert!(lire("20"));
        assert!(lire("17.5"));
        assert!(lire("17.50"));
        assert!(!lire("0"));
        assert!(!lire("61"));
        assert!(!lire("3.25"));
    }

    #[test]
    fn un_code_est_mis_en_majuscules() {
        let mut controle = Controle::default();
        assert_eq!(
            controle.code("code", Some(" cdi-1 ")).as_deref(),
            Some("CDI-1")
        );
        assert_eq!(controle.code("code", Some("  ")), None);
        assert!(controle.verifier().is_ok());
        let mut controle = Controle::default();
        controle.code("code", Some("C D"));
        assert!(controle.verifier().is_err());
    }
}
