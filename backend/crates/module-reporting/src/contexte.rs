//! Contexte d'un rapport : établissement, année, jour local, filtres et
//! périmètre de l'acteur.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use kernel::Devise;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation, Perimetre};
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Contexte {
    pub etablissement: String,
    pub devise_base: String,
    pub fuseau: String,
    /// Jour civil de l'établissement, pas celui du serveur.
    pub aujourdhui: NaiveDate,
    pub genere_le: DateTime<Utc>,
    pub annee_id: Uuid,
    pub annee_nom: String,
    pub annee_debut: NaiveDate,
    pub annee_fin: NaiveDate,
    pub annee_statut: String,
}

/// Fichier du logo actuel. Lu seulement pour imprimer : l'accueil et les rapports
/// à l'écran n'ont pas à le charger.
pub async fn logo(op: &mut Operation<'_>) -> Result<Option<Vec<u8>>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT l.content FROM schools s
         JOIN school_images l ON l.tenant_id = s.tenant_id AND l.id = s.logo_image_id
         WHERE s.tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(&mut **op)
    .await?)
}

impl Contexte {
    pub async fn charger(op: &mut Operation<'_>, annee: Option<Uuid>) -> Result<Self, ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let contexte: Option<Self> = sqlx::query_as(
            "SELECT coalesce(s.name, t.name) AS etablissement, t.base_currency AS devise_base,
                    t.timezone AS fuseau, (now() AT TIME ZONE t.timezone)::date AS aujourdhui,
                    now() AS genere_le, y.id AS annee_id, y.name AS annee_nom,
                    y.start_date AS annee_debut, y.end_date AS annee_fin, y.status AS annee_statut
             FROM tenant_courant() t
             JOIN academic_years y ON y.tenant_id = t.id
                  AND CASE WHEN $2::uuid IS NULL THEN y.status = 'active' ELSE y.id = $2 END
             LEFT JOIN schools s ON s.tenant_id = t.id
             WHERE t.id = $1",
        )
        .bind(tenant_id)
        .bind(annee)
        .fetch_optional(&mut **op)
        .await?;
        contexte.ok_or_else(|| match annee {
            Some(_) => ErreurApi::introuvable("Année scolaire introuvable."),
            None => ErreurApi::conflit(
                "NO_ACTIVE_YEAR",
                "Aucune année scolaire n'est active. Activez une année pour consulter cette page.",
            ),
        })
    }

    pub fn annee_en_json(&self) -> Value {
        json!({
            "id": self.annee_id, "name": self.annee_nom, "status": self.annee_statut,
            "start_date": self.annee_debut, "end_date": self.annee_fin,
        })
    }

    /// L'école vit cette année en ce moment : les tâches du jour ont un sens.
    pub fn annee_en_cours(&self) -> bool {
        self.annee_statut == "active"
            && (self.annee_debut..=self.annee_fin).contains(&self.aujourdhui)
    }

    /// Lien vers un écran web, qui retient l'année si ce n'est pas l'année
    /// active (`?annee=`, paramètre commun à tous les écrans).
    pub fn lien_web(&self, chemin: &str) -> String {
        if self.annee_statut == "active" {
            return chemin.to_string();
        }
        let separateur = if chemin.contains('?') { '&' } else { '?' };
        format!("{chemin}{separateur}annee={}", self.annee_id)
    }

    /// Intervalle demandé, borné à l'année et au jour courant.
    pub fn intervalle(&self, filtres: &Filtres) -> (NaiveDate, NaiveDate) {
        let fin = self.annee_fin.min(self.aujourdhui).max(self.annee_debut);
        let du = filtres.du.unwrap_or(self.annee_debut).max(self.annee_debut);
        let au = filtres.au.unwrap_or(fin).min(self.annee_fin);
        (du, au)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoixPeriode {
    Periode(Uuid),
    Annuel,
}

/// Filtres communs aux rapports, tous facultatifs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filtres {
    pub annee: Option<Uuid>,
    pub classe: Option<Uuid>,
    pub periode: Option<ChoixPeriode>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub devise: Option<Devise>,
    pub mode_paiement: Option<Uuid>,
    pub cycle_paie: Option<Uuid>,
    pub employe: Option<Uuid>,
    pub fonction: Option<String>,
    /// État d'un cycle de paie, parmi [`ETATS_PAIE`].
    pub etat_paie: Option<&'static str>,
}

/// États d'un cycle de paie que l'on peut filtrer, avec leur nom à l'écran.
pub const ETATS_PAIE: [(&str, &str); 7] = [
    ("calculated", "À approuver"),
    ("approved", "À verser"),
    ("partially_paid", "Versement incomplet"),
    ("paid", "Versé"),
    ("closed", "Clôturé"),
    ("cancelled", "Annulé"),
    ("applied", "Annulation"),
];

impl Filtres {
    /// Lit la chaîne de requête et signale toutes les valeurs invalides.
    pub fn lire(parametres: &HashMap<String, String>) -> Result<Self, ErreurApi> {
        let mut erreurs = Vec::new();
        let texte = |cle: &str| {
            parametres
                .get(cle)
                .map(|valeur| valeur.trim())
                .filter(|valeur| !valeur.is_empty())
        };
        let mut identifiant = |cle: &str| {
            let valeur = texte(cle)?;
            let lu = Uuid::parse_str(valeur).ok();
            if lu.is_none() {
                erreurs.push(format!("{cle} : identifiant invalide."));
            }
            lu
        };
        let annee = identifiant("year_id");
        let classe = identifiant("class_id");
        let mode_paiement = identifiant("payment_method_id");
        let cycle_paie = identifiant("run_id");
        let employe = identifiant("employee_id");
        let periode = match texte("period_id") {
            Some("annual") => Some(ChoixPeriode::Annuel),
            _ => identifiant("period_id").map(ChoixPeriode::Periode),
        };
        let mut date = |cle: &str| {
            let valeur = texte(cle)?;
            let lue = NaiveDate::parse_from_str(valeur, "%Y-%m-%d").ok();
            if lue.is_none() {
                erreurs.push(format!("{cle} : date invalide (attendu AAAA-MM-JJ)."));
            }
            lue
        };
        let (du, au) = (date("from"), date("to"));
        if let (Some(du), Some(au)) = (du, au)
            && du > au
        {
            erreurs.push("to : la date de fin doit suivre la date de début.".to_string());
        }
        let devise = texte("currency").and_then(|code| {
            let lue = code.parse().ok();
            if lue.is_none() {
                erreurs.push("currency : choisissez USD ou CDF.".to_string());
            }
            lue
        });
        let etat_paie = texte("status").and_then(|code| {
            let lu = ETATS_PAIE.iter().find(|(connu, _)| *connu == code);
            if lu.is_none() {
                erreurs.push("status : état de paie inconnu.".to_string());
            }
            lu.map(|(connu, _)| *connu)
        });
        if !erreurs.is_empty() {
            return Err(ErreurApi::validation(erreurs));
        }
        Ok(Self {
            annee,
            classe,
            periode,
            du,
            au,
            devise,
            mode_paiement,
            cycle_paie,
            employe,
            fonction: texte("function").map(str::to_string),
            etat_paie,
        })
    }

    /// Trace des filtres dans `export_jobs` et dans l'audit.
    pub fn en_json(&self) -> Value {
        let mut objet = serde_json::Map::new();
        let mut poser = |cle: &str, valeur: Option<Value>| {
            if let Some(valeur) = valeur {
                objet.insert(cle.to_string(), valeur);
            }
        };
        poser("year_id", self.annee.map(|id| json!(id)));
        poser("class_id", self.classe.map(|id| json!(id)));
        poser(
            "period_id",
            self.periode.map(|choix| match choix {
                ChoixPeriode::Periode(id) => json!(id),
                ChoixPeriode::Annuel => json!("annual"),
            }),
        );
        poser("from", self.du.map(|jour| json!(jour)));
        poser("to", self.au.map(|jour| json!(jour)));
        poser("currency", self.devise.map(|devise| json!(devise)));
        poser("payment_method_id", self.mode_paiement.map(|id| json!(id)));
        poser("run_id", self.cycle_paie.map(|id| json!(id)));
        poser("employee_id", self.employe.map(|id| json!(id)));
        poser("function", self.fonction.as_ref().map(|nom| json!(nom)));
        poser("status", self.etat_paie.map(|code| json!(code)));
        Value::Object(objet)
    }
}

/// Classes que l'acteur peut voir pour un domaine, éventuellement réduites à
/// la classe demandée. En SQL : `($2 OR c.id = ANY($3))`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Portee {
    pub tout: bool,
    pub classes: Vec<Uuid>,
}

impl Portee {
    /// Classes dont l'acteur voit les élèves (effectifs, présences).
    pub fn eleves(perimetre: &Perimetre) -> Self {
        Self {
            tout: perimetre.complet,
            classes: perimetre.classes_visibles(),
        }
    }

    /// Classes vues en entier : résultats généraux, finances. Enseigner un
    /// cours ne donne pas accès aux moyennes générales de la classe.
    pub fn classes_entieres(perimetre: &Perimetre) -> Self {
        Self {
            tout: perimetre.complet,
            classes: perimetre.classes.clone(),
        }
    }

    pub fn est_vide(&self) -> bool {
        !self.tout && self.classes.is_empty()
    }

    /// Ne garde que ce que les deux portées ont en commun.
    pub fn croiser(self, autre: &Self) -> Self {
        match (self.tout, autre.tout) {
            (_, true) => self,
            (true, false) => autre.clone(),
            (false, false) => Self {
                tout: false,
                classes: self
                    .classes
                    .into_iter()
                    .filter(|classe| autre.classes.contains(classe))
                    .collect(),
            },
        }
    }

    /// Réduit la portée à une classe de l'année ; `404` si elle n'existe pas
    /// ou si l'acteur ne la voit pas.
    pub async fn restreindre(
        self,
        op: &mut Operation<'_>,
        contexte: &Contexte,
        classe: Option<Uuid>,
    ) -> Result<(Self, Option<String>), ErreurApi> {
        let Some(classe) = classe else {
            return Ok((self, None));
        };
        let introuvable = || ErreurApi::introuvable("Classe introuvable.");
        if !self.tout && !self.classes.contains(&classe) {
            return Err(introuvable());
        }
        let nom: Option<String> = sqlx::query_scalar(
            "SELECT display_name FROM classes
             WHERE tenant_id = $1 AND id = $2 AND academic_year_id = $3",
        )
        .bind(op.acteur.tenant_id())
        .bind(classe)
        .bind(contexte.annee_id)
        .fetch_optional(&mut **op)
        .await?;
        Ok((
            Self {
                tout: false,
                classes: vec![classe],
            },
            Some(nom.ok_or_else(introuvable)?),
        ))
    }
}

/// « 24/12/2026 ».
pub fn date_fr(jour: NaiveDate) -> String {
    jour.format("%d/%m/%Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parametres(paires: &[(&str, &str)]) -> HashMap<String, String> {
        paires
            .iter()
            .map(|(cle, valeur)| (cle.to_string(), valeur.to_string()))
            .collect()
    }

    #[test]
    fn les_filtres_vides_sont_ignores_et_les_invalides_tous_signales() {
        assert_eq!(
            Filtres::lire(&parametres(&[("class_id", " "), ("from", "")])).expect("filtres"),
            Filtres::default()
        );
        let refus = Filtres::lire(&parametres(&[
            ("class_id", "42"),
            ("from", "24/12/2026"),
            ("currency", "EUR"),
        ]))
        .expect_err("refus");
        assert_eq!(refus.code(), "VALIDATION_ERROR");
        assert!(
            Filtres::lire(&parametres(&[("from", "2026-10-02"), ("to", "2026-10-01")])).is_err()
        );
    }

    #[test]
    fn le_bulletin_annuel_se_demande_par_son_nom() {
        let filtres = Filtres::lire(&parametres(&[("period_id", "annual")])).expect("filtres");
        assert_eq!(filtres.periode, Some(ChoixPeriode::Annuel));
        assert_eq!(filtres.en_json(), json!({"period_id": "annual"}));
    }

    #[test]
    fn croiser_deux_portees_ne_les_elargit_jamais() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let tout = Portee {
            tout: true,
            classes: vec![],
        };
        let gauche = Portee {
            tout: false,
            classes: vec![a, b],
        };
        let droite = Portee {
            tout: false,
            classes: vec![b],
        };
        assert_eq!(tout.clone().croiser(&droite), droite);
        assert_eq!(gauche.clone().croiser(&tout), gauche);
        assert_eq!(gauche.croiser(&droite).classes, vec![b]);
    }
}
