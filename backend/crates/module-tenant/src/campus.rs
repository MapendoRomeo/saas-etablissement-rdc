//! `/school/campuses` : implantations de l'école (US-06-02). Un campus ne se
//! supprime pas : il se désactive, une fois ses classes déplacées.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Resultat};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::saisie::{Saisie, identifiant};

const ABSENT: &str = "Campus introuvable.";
const REGLES: &[(&str, &str, &str)] = &[
    (
        "campuses_code_unique",
        "CAMPUS_CODE_TAKEN",
        "Un autre campus porte déjà ce code.",
    ),
    (
        "campuses_principal_unique",
        "CONCURRENT_UPDATE",
        "Le campus principal vient de changer. Rechargez la liste.",
    ),
];

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Campus {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub is_main: bool,
    pub active: bool,
    pub version: i64,
    /// Classes non archivées des années en préparation ou en cours.
    pub class_count: i64,
}

async fn charger(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<Campus>, sqlx::Error> {
    sqlx::query_as(
        "SELECT c.id, c.code, c.name, c.address, c.phone, c.is_main, c.active, c.version,
                count(a.id) AS class_count
         FROM campuses c
         LEFT JOIN classes k
           ON k.tenant_id = c.tenant_id AND k.campus_id = c.id AND k.status <> 'archived'
         LEFT JOIN academic_years a
           ON a.tenant_id = k.tenant_id AND a.id = k.academic_year_id
          AND a.status IN ('planned', 'active')
         WHERE c.tenant_id = $1 AND ($2::uuid IS NULL OR c.id = $2)
         GROUP BY c.tenant_id, c.id
         ORDER BY c.is_main DESC, c.active DESC, lower(c.name)",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(conn)
    .await
}

async fn charger_un(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<Campus, ErreurApi> {
    charger(conn, tenant_id, Some(id))
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable(ABSENT))
}

pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "tenant.settings.read").await?;
    let campus = charger(&mut op, acteur.tenant_id(), None).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": campus })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieCampus {
    code: String,
    name: String,
    address: Option<String>,
    phone: Option<String>,
    is_main: Option<bool>,
    active: Option<bool>,
    version: Option<i64>,
}

struct Coordonnees {
    code: String,
    nom: String,
    adresse: Option<String>,
    telephone: Option<String>,
}

impl SaisieCampus {
    fn verifier(&self) -> Result<Coordonnees, ErreurApi> {
        let mut saisie = Saisie::default();
        let code = self.code.trim().to_uppercase();
        let permis = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-';
        if code.is_empty() || code.len() > 12 || !code.chars().all(permis) {
            saisie.refuser(
                "code",
                "Indiquez un code de 1 à 12 lettres, chiffres ou tirets, par exemple GOMBE.",
            );
        }
        let coordonnees = Coordonnees {
            code,
            nom: saisie.texte("name", &self.name, 120, "Indiquez le nom du campus."),
            adresse: saisie.texte_facultatif("address", self.address.as_deref(), 300),
            telephone: saisie.telephone("phone", self.phone.as_deref()),
        };
        saisie.conclure()?;
        Ok(coordonnees)
    }
}

/// Retire son rang à l'actuel campus principal, avant d'en désigner un autre.
async fn liberer_principal(conn: &mut PgConnection, tenant_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE campuses SET is_main = false, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND is_main",
    )
    .bind(tenant_id)
    .execute(conn)
    .await
    .map(|_| ())
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(corps): Corps<SaisieCampus>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur
        .ouvrir_etablissement(&etat, "tenant.settings.update")
        .await?;
    let champs = corps.verifier()?;
    // Le premier campus est d'office le principal.
    let principal_existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM campuses WHERE tenant_id = $1 AND is_main)",
    )
    .bind(tenant_id)
    .fetch_one(&mut *op)
    .await?;
    let principal = corps.is_main.unwrap_or(false) || !principal_existe;
    if principal && principal_existe {
        liberer_principal(&mut op, tenant_id).await?;
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO campuses (id, tenant_id, code, name, address, phone, is_main)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&champs.code)
    .bind(&champs.nom)
    .bind(&champs.adresse)
    .bind(&champs.telephone)
    .bind(principal)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, REGLES))?;
    let campus = charger_un(&mut op, tenant_id, id).await?;
    op.auditer(
        "campus.created",
        "campus",
        Some(id),
        None,
        Some(&json!(campus)),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(campus)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
    Corps(corps): Corps<SaisieCampus>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur
        .ouvrir_etablissement(&etat, "tenant.settings.update")
        .await?;
    let id = identifiant(&id, ABSENT)?;
    let avant = charger_un(&mut op, tenant_id, id).await?;
    let champs = corps.verifier()?;
    if corps.version != Some(avant.version) {
        return Err(ErreurApi::version_perimee());
    }
    let principal = corps.is_main.unwrap_or(avant.is_main);
    let actif = corps.active.unwrap_or(avant.active);
    if avant.is_main && !principal {
        return Err(ErreurApi::regle(
            "MAIN_CAMPUS_REQUIRED",
            "Désignez un autre campus comme principal : celui-ci perdra ce rang.",
        ));
    }
    if principal && !actif {
        return Err(ErreurApi::regle(
            "MAIN_CAMPUS_REQUIRED",
            "Le campus principal reste actif. Désignez d'abord un autre campus principal.",
        ));
    }
    if avant.active && !actif && avant.class_count > 0 {
        return Err(ErreurApi::conflit(
            "CAMPUS_IN_USE",
            format!(
                "{} de ce campus {} encore en service. Rattachez-les à un autre campus d'abord.",
                if avant.class_count == 1 {
                    "Une classe".to_string()
                } else {
                    format!("{} classes", avant.class_count)
                },
                if avant.class_count == 1 {
                    "est"
                } else {
                    "sont"
                },
            ),
        )
        .avec_donnees(json!({ "class_count": avant.class_count })));
    }
    if principal && !avant.is_main {
        liberer_principal(&mut op, tenant_id).await?;
    }
    let modification = sqlx::query(
        "UPDATE campuses
         SET code = $4, name = $5, address = $6, phone = $7, is_main = $8, active = $9,
             updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(avant.version)
    .bind(&champs.code)
    .bind(&champs.nom)
    .bind(&champs.adresse)
    .bind(&champs.telephone)
    .bind(principal)
    .bind(actif)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, REGLES))?;
    if modification.rows_affected() == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let apres = charger_un(&mut op, tenant_id, id).await?;
    op.auditer(
        "campus.updated",
        "campus",
        Some(id),
        Some(&json!(avant)),
        Some(&json!(apres)),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
