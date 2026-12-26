//! Outils partagés par les ressources du module : paramètres de requête,
//! contrôle de saisie, année de travail et verrou de configuration.

use std::fmt::Display;
use std::str::FromStr;

use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use rust_decimal::Decimal;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use socle::{Corps, ErreurApi, Operation};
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

/// Corps facultatif d'une action (`archive`, `deactivate`) : absent, il vaut
/// la valeur par défaut.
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

/// Version lue par le client, quand l'action n'a pas d'autre saisie.
#[derive(Debug, Default, Deserialize)]
pub struct VersionLue {
    pub version: Option<i64>,
}

/// Lit une valeur facultative ; une chaîne vide vaut « absente ».
pub fn facultatif<'de, D, T>(lecteur: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: FromStr,
    T::Err: Display,
{
    match Option::<String>::deserialize(lecteur)?
        .as_deref()
        .map(str::trim)
    {
        None | Some("") => Ok(None),
        Some(texte) => texte.parse().map(Some).map_err(D::Error::custom),
    }
}

/// Tri demandé, `champ` ou `-champ` (FR-API-003) : la clé et `true` s'il est
/// décroissant. Sans demande, l'ordre de la liste ne change pas.
pub fn tri<'a>(
    demande: Option<&'a str>,
    champs: &[&str],
) -> Result<Option<(&'a str, bool)>, ErreurApi> {
    let Some(demande) = demande.filter(|champ| !champ.is_empty()) else {
        return Ok(None);
    };
    let champ = demande.strip_prefix('-').unwrap_or(demande);
    if champs.contains(&champ) {
        Ok(Some((champ, champ.len() < demande.len())))
    } else {
        Err(ErreurApi::validation(vec![format!(
            "sort : choisissez {}.",
            champs.join(", ")
        )]))
    }
}

/// Règle métier (`422`) rattachée à un champ du formulaire.
pub fn regle_champ(code: &'static str, champ: &str, message: &str) -> ErreurApi {
    ErreurApi::regle(code, message.to_string()).avec_details(vec![format!("{champ} : {message}")])
}

/// Conflit (`409`) rattaché à un champ du formulaire.
pub fn conflit_champ(code: &'static str, champ: &str, message: &str) -> ErreurApi {
    ErreurApi::conflit(code, message.to_string()).avec_details(vec![format!("{champ} : {message}")])
}

/// Rassemble les erreurs de saisie avant de refuser en une fois.
#[derive(Default)]
pub struct Controle(Vec<String>);

impl Controle {
    pub fn refuser(&mut self, champ: &str, message: &str) {
        self.0.push(format!("{champ} : {message}"));
    }

    /// Texte obligatoire, espaces réduits.
    pub fn texte(&mut self, champ: &str, valeur: &str, maximum: usize, manquant: &str) -> String {
        let texte = valeur.split_whitespace().collect::<Vec<_>>().join(" ");
        if texte.is_empty() {
            self.refuser(champ, manquant);
        } else if texte.chars().count() > maximum {
            self.refuser(champ, &format!("{maximum} caractères au plus."));
        }
        texte
    }

    /// Code court : majuscules, sans espace.
    pub fn code(&mut self, champ: &str, valeur: &str) -> String {
        let code = valeur.trim().to_uppercase();
        if code.is_empty() {
            self.refuser(champ, "Indiquez un code.");
        } else if code.chars().count() > 20
            || !code
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            self.refuser(
                champ,
                "20 caractères au plus : lettres, chiffres, tiret, point.",
            );
        }
        code
    }

    /// Rang d'affichage.
    pub fn rang(&mut self, champ: &str, valeur: Option<i32>) -> Option<i32> {
        if valeur.is_some_and(|rang| !(1..=999).contains(&rang)) {
            self.refuser(champ, "Le rang va de 1 à 999.");
        }
        valeur
    }

    /// Coefficient strictement positif, deux décimales au plus.
    pub fn coefficient(&mut self, champ: &str, valeur: Option<&Value>) -> Option<Decimal> {
        self.decimal(
            champ,
            valeur,
            2,
            Decimal::from(999),
            "Le coefficient va de 0,01 à 999, avec deux décimales au plus.",
        )
    }

    /// Heures par semaine, au dixième.
    pub fn heures(&mut self, champ: &str, valeur: Option<&Value>) -> Option<Decimal> {
        self.decimal(
            champ,
            valeur,
            1,
            Decimal::from(60),
            "Les heures vont de 0,1 à 60 par semaine, avec une décimale au plus.",
        )
    }

    /// Lit un décimal reçu en chaîne (virgule admise) ou en nombre.
    fn decimal(
        &mut self,
        champ: &str,
        valeur: Option<&Value>,
        decimales: u32,
        maximum: Decimal,
        message: &str,
    ) -> Option<Decimal> {
        let texte = match valeur {
            None | Some(Value::Null) => return None,
            Some(Value::String(texte)) => texte.trim().replace(',', "."),
            Some(Value::Number(nombre)) => nombre.to_string(),
            Some(_) => "?".to_string(),
        };
        if texte.is_empty() {
            return None;
        }
        match Decimal::from_str(&texte) {
            Ok(nombre)
                if nombre > Decimal::ZERO
                    && nombre <= maximum
                    && nombre.normalize().scale() <= decimales =>
            {
                Some(nombre)
            }
            _ => {
                self.refuser(champ, message);
                None
            }
        }
    }

    pub fn verifier(self) -> Result<(), ErreurApi> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(self.0))
        }
    }
}

/// Exige la version lue par le client (concurrence optimiste).
pub fn exiger_version(lue: Option<i64>, actuelle: i64) -> Result<(), ErreurApi> {
    if lue == Some(actuelle) {
        Ok(())
    } else {
        Err(ErreurApi::version_perimee())
    }
}

/// Sérialise les écritures de structure d'un établissement : les contrôles
/// d'unicité et d'usage restent vrais jusqu'à la fin de la transaction.
pub async fn verrouiller_structure(op: &mut Operation<'_>) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('academic.structure:' || $1, 0))")
        .bind(tenant_id.to_string())
        .execute(&mut **op)
        .await?;
    Ok(())
}

/// Année à consulter : celle demandée, sinon l'année active.
pub async fn annee_de_lecture(
    op: &mut Operation<'_>,
    demandee: Option<Uuid>,
) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annee: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM academic_years
         WHERE tenant_id = $1 AND (id = $2 OR ($2 IS NULL AND status = 'active'))",
    )
    .bind(tenant_id)
    .bind(demandee)
    .fetch_optional(&mut **op)
    .await?;
    annee.ok_or_else(|| match demandee {
        Some(_) => ErreurApi::introuvable("Année scolaire introuvable."),
        None => aucune_annee_active(),
    })
}

fn aucune_annee_active() -> ErreurApi {
    ErreurApi::conflit(
        "NO_ACTIVE_YEAR",
        "Aucune année scolaire n'est active. Activez-en une dans la configuration.",
    )
}

/// Année à modifier, verrouillée : les écritures sur les classes et les offres
/// d'une même année se suivent. Une année clôturée ne change plus (BR-ACD-09).
pub async fn annee_modifiable(
    op: &mut Operation<'_>,
    demandee: Option<Uuid>,
) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annee: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, status FROM academic_years
         WHERE tenant_id = $1 AND (id = $2 OR ($2 IS NULL AND status = 'active'))
         FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(demandee)
    .fetch_optional(&mut **op)
    .await?;
    match annee {
        Some((id, _, statut)) if matches!(statut.as_str(), "planned" | "active") => Ok(id),
        Some((_, nom, _)) => Err(ErreurApi::conflit(
            "YEAR_CLOSED",
            format!("L'année {nom} est clôturée : ses classes et ses offres ne changent plus."),
        )),
        None if demandee.is_some() => Err(ErreurApi::validation(vec![
            "academic_year_id : Année scolaire introuvable.".into(),
        ])),
        None => Err(aucune_annee_active()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn coefficient(valeur: Value) -> Result<Option<Decimal>, ErreurApi> {
        let mut controle = Controle::default();
        let lu = controle.coefficient("coefficient", Some(&valeur));
        controle.verifier().map(|()| lu)
    }

    #[test]
    fn un_coefficient_se_lit_en_chaine_ou_en_nombre() {
        let attendu = Decimal::from_str("2.5").ok();
        assert_eq!(coefficient(json!("2,5")).ok(), Some(attendu));
        assert_eq!(coefficient(json!("2.50")).ok(), Some(attendu));
        assert_eq!(coefficient(json!(2.5)).ok(), Some(attendu));
        assert_eq!(coefficient(json!("")).ok(), Some(None));
        assert_eq!(coefficient(Value::Null).ok(), Some(None));
    }

    #[test]
    fn un_coefficient_nul_negatif_trop_precis_ou_illisible_est_refuse() {
        for valeur in [
            json!("0"),
            json!(-1),
            json!("1.234"),
            json!("abc"),
            json!("1000"),
            json!([2]),
        ] {
            assert!(coefficient(valeur.clone()).is_err(), "{valeur}");
        }
    }

    #[test]
    fn un_tri_suit_un_champ_connu_dans_un_sens_ou_dans_l_autre() {
        let champs = ["name", "code"];
        assert_eq!(tri(None, &champs).ok(), Some(None));
        assert_eq!(tri(Some(""), &champs).ok(), Some(None));
        assert_eq!(tri(Some("name"), &champs).ok(), Some(Some(("name", false))));
        assert_eq!(tri(Some("-code"), &champs).ok(), Some(Some(("code", true))));
        assert!(tri(Some("--code"), &champs).is_err());
        assert!(tri(Some("tenant_id"), &champs).is_err());
    }

    #[test]
    fn les_codes_sont_mis_en_majuscules_et_sans_espace() {
        let mut controle = Controle::default();
        assert_eq!(controle.code("code", " math-1 "), "MATH-1");
        assert!(controle.verifier().is_ok());
        let mut controle = Controle::default();
        controle.code("code", "MA TH");
        assert!(controle.verifier().is_err());
    }
}
