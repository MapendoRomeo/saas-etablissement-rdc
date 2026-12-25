//! `GET|PUT /school` : identité de l'établissement (US-06-01), reprise sur les
//! bulletins, factures et reçus, et devise de référence (FR-TNT-006).

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use kernel::Devise;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Resultat};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::saisie::Saisie;

/// Coordonnées propres à l'école, hors devise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct Identite {
    pub name: String,
    pub legal_name: Option<String>,
    pub school_code: Option<String>,
    pub approval_number: Option<String>,
    pub education_province: Option<String>,
    pub district: Option<String>,
    pub commune: Option<String>,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub motto: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Ecole {
    /// `None` tant que l'identité n'a pas été enregistrée.
    pub id: Option<Uuid>,
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub identite: Identite,
    pub base_currency: String,
    /// `false` dès qu'une écriture financière existe.
    pub base_currency_editable: bool,
    /// `{id, width, height}`, l'image elle-même se lit par `images::lire`.
    pub logo: Option<Value>,
    /// `{id, signatory_name, signatory_title}`.
    pub signature: Option<Value>,
    pub version: i64,
}

impl Ecole {
    /// Informations des documents officiels encore absentes.
    pub fn manquantes(&self) -> Vec<&'static str> {
        [
            ("province éducationnelle", &self.identite.education_province),
            ("commune", &self.identite.commune),
            ("adresse", &self.identite.address),
            ("téléphone", &self.identite.phone),
        ]
        .into_iter()
        .filter(|(_, valeur)| valeur.is_none())
        .map(|(libelle, _)| libelle)
        .collect()
    }
}

pub async fn charger(conn: &mut PgConnection) -> Result<Ecole, sqlx::Error> {
    sqlx::query_as(
        "SELECT s.id, coalesce(s.name, t.name) AS name, s.legal_name, s.school_code,
                s.approval_number, s.education_province, s.district, s.commune, s.address,
                s.phone, s.email, s.motto, t.base_currency,
                tenant_devise_modifiable() AS base_currency_editable,
                CASE WHEN l.id IS NOT NULL THEN jsonb_build_object(
                    'id', l.id, 'width', l.width, 'height', l.height) END AS logo,
                CASE WHEN s.signature_image_id IS NOT NULL THEN jsonb_build_object(
                    'id', s.signature_image_id, 'signatory_name', s.signatory_name,
                    'signatory_title', s.signatory_title) END AS signature,
                coalesce(s.version, 0) AS version
         FROM tenant_courant() t
         LEFT JOIN schools s ON s.tenant_id = t.id
         LEFT JOIN school_images l ON l.tenant_id = s.tenant_id AND l.id = s.logo_image_id",
    )
    .fetch_one(conn)
    .await
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "tenant.settings.read").await?;
    let ecole = charger(&mut op).await?;
    op.valider().await?;
    Ok(Json(ecole).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieEcole {
    name: String,
    legal_name: Option<String>,
    school_code: Option<String>,
    approval_number: Option<String>,
    education_province: Option<String>,
    district: Option<String>,
    commune: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    motto: Option<String>,
    /// Absente : inchangée.
    base_currency: Option<String>,
    /// `0` pour le premier enregistrement.
    version: i64,
}

impl SaisieEcole {
    fn verifier(&self) -> Result<(Identite, Option<Devise>), ErreurApi> {
        let mut saisie = Saisie::default();
        let identite = Identite {
            name: saisie.texte("name", &self.name, 200, "Indiquez le nom de l'école."),
            legal_name: saisie.texte_facultatif("legal_name", self.legal_name.as_deref(), 200),
            school_code: saisie.texte_facultatif("school_code", self.school_code.as_deref(), 40),
            approval_number: saisie.texte_facultatif(
                "approval_number",
                self.approval_number.as_deref(),
                80,
            ),
            education_province: saisie.texte_facultatif(
                "education_province",
                self.education_province.as_deref(),
                120,
            ),
            district: saisie.texte_facultatif("district", self.district.as_deref(), 120),
            commune: saisie.texte_facultatif("commune", self.commune.as_deref(), 120),
            address: saisie.texte_facultatif("address", self.address.as_deref(), 300),
            phone: saisie.telephone("phone", self.phone.as_deref()),
            email: saisie.email("email", self.email.as_deref()),
            motto: saisie.texte_facultatif("motto", self.motto.as_deref(), 200),
        };
        let devise = self.base_currency.as_deref().and_then(|code| {
            let devise = code.parse::<Devise>().ok();
            if devise.is_none() {
                saisie.refuser("base_currency", "Choisissez USD ou CDF.");
            }
            devise
        });
        saisie.conclure()?;
        Ok((identite, devise))
    }
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(corps): Corps<SaisieEcole>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "tenant.settings.update")
        .await?;
    let (identite, devise) = corps.verifier()?;
    let avant = charger(&mut op).await?;
    if avant.version != corps.version {
        return Err(ErreurApi::version_perimee());
    }

    let devise = devise.filter(|devise| devise.code() != avant.base_currency);
    if let Some(devise) = devise {
        if !avant.base_currency_editable {
            return Err(ErreurApi::conflit(
                "BASE_CURRENCY_LOCKED",
                "La devise de référence ne change plus après la première opération financière.",
            ));
        }
        sqlx::query("SELECT tenant_definir_devise($1)")
            .bind(devise.code())
            .execute(&mut *op)
            .await
            .map_err(|err| {
                ErreurApi::contrainte(
                    err,
                    &[(
                        "tenants_devise_figee",
                        "BASE_CURRENCY_LOCKED",
                        "La devise de référence ne change plus après la première opération financière.",
                    )],
                )
            })?;
    }
    if avant.id.is_none() {
        creer(&mut op, acteur.tenant_id(), &identite).await?;
    } else if devise.is_some() || identite != avant.identite {
        modifier(&mut op, acteur.tenant_id(), &identite, avant.version).await?;
    } else {
        op.valider().await?;
        return Ok(Json(avant).into_response());
    }

    let apres = charger(&mut op).await?;
    op.auditer(
        "school.updated",
        "school",
        apres.id,
        avant.id.is_some().then(|| json!(avant)).as_ref(),
        Some(&json!(apres)),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}

async fn creer(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    identite: &Identite,
) -> Result<(), ErreurApi> {
    let creation = sqlx::query(
        "INSERT INTO schools (id, tenant_id, name, legal_name, school_code, approval_number,
                              education_province, district, commune, address, phone, email, motto)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         ON CONFLICT (tenant_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(&identite.name)
    .bind(&identite.legal_name)
    .bind(&identite.school_code)
    .bind(&identite.approval_number)
    .bind(&identite.education_province)
    .bind(&identite.district)
    .bind(&identite.commune)
    .bind(&identite.address)
    .bind(&identite.phone)
    .bind(&identite.email)
    .bind(&identite.motto)
    .execute(conn)
    .await?;
    // Une autre personne vient d'enregistrer l'identité.
    if creation.rows_affected() == 0 {
        return Err(ErreurApi::version_perimee());
    }
    Ok(())
}

async fn modifier(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    identite: &Identite,
    version: i64,
) -> Result<(), ErreurApi> {
    let modification = sqlx::query(
        "UPDATE schools
         SET name = $3, legal_name = $4, school_code = $5, approval_number = $6,
             education_province = $7, district = $8, commune = $9, address = $10, phone = $11,
             email = $12, motto = $13, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND version = $2",
    )
    .bind(tenant_id)
    .bind(version)
    .bind(&identite.name)
    .bind(&identite.legal_name)
    .bind(&identite.school_code)
    .bind(&identite.approval_number)
    .bind(&identite.education_province)
    .bind(&identite.district)
    .bind(&identite.commune)
    .bind(&identite.address)
    .bind(&identite.phone)
    .bind(&identite.email)
    .bind(&identite.motto)
    .execute(conn)
    .await?;
    if modification.rows_affected() == 0 {
        return Err(ErreurApi::version_perimee());
    }
    Ok(())
}
