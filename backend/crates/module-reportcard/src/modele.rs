//! Modèle de bulletin `RDC-REF-V1` et ses réglages (US-12-01).
//!
//! Le format (colonnes, formule, arrondi, classement) n'est pas réglable. Une
//! école règle ce qui lui est propre : ministère affiché, signataire, échelles
//! de conduite, règle annuelle. Un modèle déjà utilisé par un bulletin publié
//! ne change plus : l'enregistrer crée la version suivante (DM-INV-043).

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use sqlx::types::Json as JsonSql;
use uuid::Uuid;

use crate::calcul::RegleAnnuelle;
use crate::instantane::empreinte;

pub const FORMAT: &str = "RDC-REF-V1";
const MINISTERE: &str = "Ministère de l'Enseignement primaire, secondaire et technique";
const SIGNATAIRE: &str = "Le Préfet / Directeur";

/// Échelon d'une échelle de conduite ou d'application (« B », « Bonne »).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Echelon {
    pub code: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub ministry: String,
    /// Fonction et nom du signataire de la direction.
    pub head_title: String,
    pub head_name: Option<String>,
    pub parent_signature: bool,
    pub show_rank: bool,
    /// Affiche la décision aussi sur les bulletins de période et de semestre.
    pub show_interim_decision: bool,
    /// Vides : la conduite et l'application se saisissent librement.
    pub conduct_scale: Vec<Echelon>,
    pub application_scale: Vec<Echelon>,
    pub footer_note: Option<String>,
    /// Que faire d'un cours obligatoire sans aucune note (FR-RCP-016).
    pub ungraded_subjects: CoursSansNote,
    /// Synthèse annuelle en A4 paysage, semestres côte à côte.
    pub annual_landscape: bool,
    /// Code QR de vérification sur le bulletin publié.
    pub verification_code: bool,
    /// Photo de l'élève, s'il en a une, près de son identité.
    pub student_photo: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoursSansNote {
    /// Imprimer « — » et l'exclure des totaux.
    #[default]
    Exclude,
    /// Refuser la publication du bulletin.
    Block,
}

impl Default for Reglages {
    fn default() -> Self {
        Self {
            ministry: MINISTERE.to_owned(),
            head_title: SIGNATAIRE.to_owned(),
            head_name: None,
            parent_signature: false,
            show_rank: true,
            show_interim_decision: true,
            conduct_scale: Vec::new(),
            application_scale: Vec::new(),
            footer_note: None,
            ungraded_subjects: CoursSansNote::Exclude,
            annual_landscape: false,
            verification_code: true,
            student_photo: false,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct LigneModele {
    id: Uuid,
    name: String,
    template_version: i32,
    conformity_status: String,
    annual_aggregation: String,
    settings: JsonSql<Reglages>,
    used_at: Option<DateTime<Utc>>,
    version: i64,
}

#[derive(Debug, Clone)]
pub struct Modele {
    /// `None` : l'école n'a encore rien réglé, les valeurs de référence
    /// s'appliquent.
    pub id: Option<Uuid>,
    pub nom: String,
    pub version_format: i32,
    pub conformite: String,
    pub regle_annuelle: RegleAnnuelle,
    pub reglages: Reglages,
    pub utilise_le: Option<DateTime<Utc>>,
    pub version: i64,
}

impl Modele {
    fn reference() -> Self {
        Self {
            id: None,
            nom: "Bulletin de référence RDC".to_owned(),
            version_format: 1,
            conformite: "reference".to_owned(),
            regle_annuelle: RegleAnnuelle::AnnualWeightedPercentage,
            reglages: Reglages::default(),
            utilise_le: None,
            version: 0,
        }
    }

    pub async fn charger(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let ligne: Option<LigneModele> = sqlx::query_as(
            "SELECT id, name, template_version, conformity_status, annual_aggregation, settings,
                    used_at, version
             FROM report_card_templates WHERE tenant_id = $1 AND active",
        )
        .bind(op.acteur.tenant_id())
        .fetch_optional(&mut **op)
        .await?;
        Ok(match ligne {
            None => Self::reference(),
            Some(ligne) => Self {
                id: Some(ligne.id),
                nom: ligne.name,
                version_format: ligne.template_version,
                conformite: ligne.conformity_status,
                // La contrainte de la table n'admet que ces deux règles.
                regle_annuelle: RegleAnnuelle::lire(&ligne.annual_aggregation)
                    .unwrap_or(RegleAnnuelle::AnnualWeightedPercentage),
                reglages: ligne.settings.0,
                utilise_le: ligne.used_at,
                version: ligne.version,
            },
        })
    }

    /// Identifiant du modèle, enregistré avec ses valeurs de référence à la
    /// première génération.
    pub async fn enregistrer_si_absent(
        &mut self,
        op: &mut Operation<'_>,
    ) -> Result<Uuid, ErreurApi> {
        if let Some(id) = self.id {
            return Ok(id);
        }
        let id = self.inserer(op).await?;
        self.id = Some(id);
        Ok(id)
    }

    async fn inserer(&self, op: &mut Operation<'_>) -> Result<Uuid, ErreurApi> {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO report_card_templates
                 (id, tenant_id, format_code, name, template_version, conformity_status,
                  annual_aggregation, settings, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(op.acteur.tenant_id())
        .bind(FORMAT)
        .bind(&self.nom)
        .bind(self.version_format)
        .bind(&self.conformite)
        .bind(self.regle_annuelle.code())
        .bind(JsonSql(&self.reglages))
        .bind(op.acteur.user_id())
        .execute(&mut **op)
        .await
        .map_err(|err| {
            ErreurApi::contrainte(
                err,
                &[(
                    "report_card_templates_actif_unique",
                    "CONCURRENT_UPDATE",
                    "Le modèle vient d'être modifié. Rechargez la page.",
                )],
            )
        })?;
        Ok(id)
    }

    /// Empreinte de ce qui décide de l'aspect et du calcul d'un bulletin, gardée dans
    /// chacun : deux bulletins de même empreinte suivent les mêmes règles.
    pub fn empreinte(&self) -> String {
        empreinte(&json!({
            "format_code": FORMAT,
            "template_version": self.version_format,
            "conformity_status": self.conformite,
            "annual_aggregation": self.regle_annuelle.code(),
            "settings": self.reglages,
        }))
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "format_code": FORMAT,
            "name": self.nom,
            "template_version": self.version_format,
            "conformity_status": self.conformite,
            "annual_aggregation": self.regle_annuelle.code(),
            "settings": self.reglages,
            "checksum": self.empreinte(),
            "used_at": self.utilise_le,
            "version": self.version,
        })
    }
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(
            &etat,
            &["reportcard.template.manage", "reportcard.generate"],
        )
        .await?;
    let modele = Modele::charger(&mut op).await?;
    op.valider().await?;
    Ok(Json(modele.json()).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieModele {
    #[serde(default)]
    name: Option<String>,
    annual_aggregation: String,
    settings: Reglages,
    version: i64,
}

/// Réduit les espaces et vérifie la longueur d'un champ de texte.
fn texte(
    erreurs: &mut Vec<String>,
    champ: &str,
    valeur: &str,
    (max, requis): (usize, bool),
) -> String {
    let propre = valeur.split_whitespace().collect::<Vec<_>>().join(" ");
    if requis && propre.is_empty() {
        erreurs.push(format!("{champ} : obligatoire."));
    } else if propre.chars().count() > max {
        erreurs.push(format!("{champ} : {max} caractères au plus."));
    }
    propre
}

fn verifier(saisie: SaisieModele) -> Result<(Option<String>, RegleAnnuelle, Reglages), ErreurApi> {
    let mut erreurs = Vec::new();
    let regle = RegleAnnuelle::lire(&saisie.annual_aggregation);
    if regle.is_none() {
        erreurs.push("annual_aggregation : choisissez une règle proposée.".to_owned());
    }
    let nom = saisie
        .name
        .map(|nom| texte(&mut erreurs, "name", &nom, (120, true)));
    let mut reglages = saisie.settings;
    reglages.ministry = texte(
        &mut erreurs,
        "settings.ministry",
        &reglages.ministry,
        (150, true),
    );
    reglages.head_title = texte(
        &mut erreurs,
        "settings.head_title",
        &reglages.head_title,
        (60, true),
    );
    for (champ, valeur, max) in [
        ("settings.head_name", &mut reglages.head_name, 100),
        ("settings.footer_note", &mut reglages.footer_note, 200),
    ] {
        let propre = texte(
            &mut erreurs,
            champ,
            valeur.as_deref().unwrap_or_default(),
            (max, false),
        );
        *valeur = (!propre.is_empty()).then_some(propre);
    }
    for (champ, echelle) in [
        ("settings.conduct_scale", &mut reglages.conduct_scale),
        (
            "settings.application_scale",
            &mut reglages.application_scale,
        ),
    ] {
        for echelon in echelle.iter_mut() {
            echelon.code = texte(&mut erreurs, champ, &echelon.code, (5, true));
            echelon.label = texte(&mut erreurs, champ, &echelon.label, (40, true));
        }
        let mut codes: Vec<String> = echelle.iter().map(|e| e.code.to_lowercase()).collect();
        codes.sort_unstable();
        codes.dedup();
        if codes.len() != echelle.len() {
            erreurs.push(format!("{champ} : chaque code doit être unique."));
        }
        if echelle.len() > 10 {
            erreurs.push(format!("{champ} : dix échelons au plus."));
        }
    }
    match regle {
        Some(regle) if erreurs.is_empty() => Ok((nom, regle, reglages)),
        _ => Err(ErreurApi::validation(erreurs)),
    }
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieModele>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "reportcard.template.manage")
        .await?;
    let version = saisie.version;
    let (nom, regle_annuelle, reglages) = verifier(saisie)?;
    let actuel = Modele::charger(&mut op).await?;
    if version != actuel.version {
        return Err(ErreurApi::version_perimee());
    }
    let avant = actuel.id.map(|_| actuel.json());
    let mut suivant = Modele {
        nom: nom.unwrap_or_else(|| actuel.nom.clone()),
        regle_annuelle,
        reglages,
        ..actuel.clone()
    };
    match actuel.id {
        // Version déjà imprimée sur un bulletin publié : elle est conservée.
        Some(id) if actuel.utilise_le.is_some() => {
            let desactive = sqlx::query(
                "UPDATE report_card_templates
                 SET active = false, version = version + 1, updated_at = now()
                 WHERE tenant_id = $1 AND id = $2 AND version = $3 AND active",
            )
            .bind(op.acteur.tenant_id())
            .bind(id)
            .bind(version)
            .execute(&mut *op)
            .await?;
            if desactive.rows_affected() == 0 {
                return Err(ErreurApi::version_perimee());
            }
            suivant.version_format = actuel.version_format + 1;
            suivant.inserer(&mut op).await?;
        }
        Some(id) => {
            let modifie = sqlx::query(
                "UPDATE report_card_templates
                 SET name = $4, annual_aggregation = $5, settings = $6, version = version + 1,
                     updated_at = now()
                 WHERE tenant_id = $1 AND id = $2 AND version = $3 AND used_at IS NULL",
            )
            .bind(op.acteur.tenant_id())
            .bind(id)
            .bind(version)
            .bind(&suivant.nom)
            .bind(suivant.regle_annuelle.code())
            .bind(JsonSql(&suivant.reglages))
            .execute(&mut *op)
            .await?;
            if modifie.rows_affected() == 0 {
                return Err(ErreurApi::version_perimee());
            }
        }
        None => {
            suivant.inserer(&mut op).await?;
        }
    }
    let enregistre = Modele::charger(&mut op).await?;
    let apres = enregistre.json();
    op.auditer(
        "reportcard.template_saved",
        "report_card_template",
        enregistre.id,
        avant.as_ref(),
        Some(&apres),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
