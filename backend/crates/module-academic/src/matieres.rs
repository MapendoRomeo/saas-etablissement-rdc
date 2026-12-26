//! Matières de l'établissement (US-06-07) : code unique, coefficient et volume
//! horaire proposés par défaut dans les offres. Une matière ne se supprime
//! pas ; désactivée, elle reste lisible dans l'historique.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Controle, Filtres, Identifiant, conflit_champ, exiger_version, facultatif, tri,
};

const LECTURE: &[&str] = &["academic.class.read", "academic.subject.manage"];
const ECRITURE: &str = "academic.subject.manage";
const TRIS: [&str; 5] = [
    "name",
    "code",
    "default_coefficient",
    "weekly_hours",
    "offering_count",
];

#[derive(Debug, Serialize, sqlx::FromRow)]
struct Matiere {
    id: Uuid,
    code: String,
    name: String,
    default_coefficient: Decimal,
    weekly_hours: Option<Decimal>,
    active: bool,
    version: i64,
    /// Offres actives des années en préparation ou en cours.
    offering_count: i64,
    /// Années clôturées qui l'enseignaient : un nouveau nom s'y lira aussi (BR-ACD-09).
    closed_years: Vec<String>,
}

async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
    inactives: bool,
) -> Result<Vec<Matiere>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT s.id, s.code, s.name, s.default_coefficient, s.weekly_hours, s.active, s.version,
                (SELECT count(*) FROM subject_offerings o
                  JOIN academic_years y
                    ON y.tenant_id = o.tenant_id AND y.id = o.academic_year_id
                  WHERE o.tenant_id = s.tenant_id AND o.subject_id = s.id AND o.active
                    AND y.status IN ('planned', 'active')) AS offering_count,
                ARRAY(SELECT y.name FROM academic_years y
                       WHERE y.tenant_id = s.tenant_id AND y.status IN ('closed', 'archived')
                         AND EXISTS (SELECT 1 FROM subject_offerings o
                                      WHERE o.tenant_id = y.tenant_id
                                        AND o.academic_year_id = y.id AND o.subject_id = s.id)
                       ORDER BY y.start_date DESC) AS closed_years
         FROM subjects s
         WHERE s.tenant_id = $1 AND ($2::uuid IS NULL OR s.id = $2) AND ($3 OR s.active)",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(inactives)
    .fetch_all(&mut **op)
    .await?)
}

async fn matiere_par_id(op: &mut Operation<'_>, id: Uuid) -> Result<Matiere, ErreurApi> {
    charger(op, Some(id), true)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Matière introuvable."))
}

#[derive(Debug, Deserialize)]
pub struct FiltresMatieres {
    #[serde(default)]
    q: String,
    #[serde(default, deserialize_with = "facultatif")]
    include_inactive: Option<bool>,
    sort: Option<String>,
}

/// `GET /academics/subjects` : matières actives, ou toutes avec
/// `include_inactive=true`.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresMatieres>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let ordre = tri(filtres.sort.as_deref(), &TRIS)?;
    let recherche = normaliser(&filtres.q);
    let mut matieres = charger(&mut op, None, filtres.include_inactive.unwrap_or(false)).await?;
    matieres.retain(|matiere| {
        normaliser(&format!("{} {}", matiere.code, matiere.name)).contains(&recherche)
    });
    matieres.sort_by_cached_key(|matiere| normaliser(&matiere.name));
    if let Some((champ, decroissant)) = ordre {
        matieres.sort_by(|a, b| {
            let ordre = match champ {
                "code" => a.code.cmp(&b.code),
                "default_coefficient" => a.default_coefficient.cmp(&b.default_coefficient),
                "weekly_hours" => a.weekly_hours.cmp(&b.weekly_hours),
                "offering_count" => a.offering_count.cmp(&b.offering_count),
                _ => normaliser(&a.name).cmp(&normaliser(&b.name)),
            };
            if decroissant { ordre.reverse() } else { ordre }
        });
    }
    op.valider().await?;
    Ok(Json(json!({ "items": matieres })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieMatiere {
    #[serde(default)]
    code: String,
    #[serde(default)]
    name: String,
    default_coefficient: Option<Value>,
    weekly_hours: Option<Value>,
    active: Option<bool>,
    version: Option<i64>,
}

struct Fiche {
    code: String,
    nom: String,
    coefficient: Decimal,
    heures: Option<Decimal>,
}

fn controler(saisie: &SaisieMatiere) -> Result<Fiche, ErreurApi> {
    let mut controle = Controle::default();
    let fiche = Fiche {
        code: controle.code("code", &saisie.code),
        nom: controle.texte("name", &saisie.name, 100, "Indiquez le nom de la matière."),
        // Sans indication, toutes les matières pèsent autant.
        coefficient: controle
            .coefficient("default_coefficient", saisie.default_coefficient.as_ref())
            .unwrap_or(Decimal::ONE),
        heures: controle.heures("weekly_hours", saisie.weekly_hours.as_ref()),
    };
    controle.verifier()?;
    Ok(fiche)
}

fn code_pris(erreur: sqlx::Error) -> ErreurApi {
    let concernee = erreur
        .as_database_error()
        .and_then(|bd| bd.constraint())
        .is_some_and(|nom| nom == "subjects_code_unique");
    if concernee {
        conflit_champ(
            "CODE_ALREADY_USED",
            "code",
            "Une autre matière porte déjà ce code.",
        )
    } else {
        erreur.into()
    }
}

/// `POST /academics/subjects`
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieMatiere>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let fiche = controler(&saisie)?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO subjects
             (id, tenant_id, code, name, default_coefficient, weekly_hours, active)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&fiche.code)
    .bind(&fiche.nom)
    .bind(fiche.coefficient)
    .bind(fiche.heures)
    .bind(saisie.active.unwrap_or(true))
    .execute(&mut *op)
    .await
    .map_err(code_pris)?;
    let matiere = json!(matiere_par_id(&mut op, id).await?);
    op.auditer(
        "academic.subject_saved",
        "subject",
        Some(id),
        None,
        Some(&matiere),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(matiere)).into_response())
}

/// `PUT /academics/subjects/{id}`
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieMatiere>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let actuelle = matiere_par_id(&mut op, id).await?;
    exiger_version(saisie.version, actuelle.version)?;
    let fiche = controler(&saisie)?;
    let modifiees = sqlx::query(
        "UPDATE subjects
         SET code = $4, name = $5, default_coefficient = $6, weekly_hours = $7,
             active = coalesce($8, active), version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(actuelle.version)
    .bind(&fiche.code)
    .bind(&fiche.nom)
    .bind(fiche.coefficient)
    .bind(fiche.heures)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(code_pris)?
    .rows_affected();
    if modifiees == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let matiere = json!(matiere_par_id(&mut op, id).await?);
    op.auditer(
        "academic.subject_saved",
        "subject",
        Some(id),
        Some(&json!(actuelle)),
        Some(&matiere),
    )
    .await?;
    op.valider().await?;
    Ok(Json(matiere).into_response())
}
