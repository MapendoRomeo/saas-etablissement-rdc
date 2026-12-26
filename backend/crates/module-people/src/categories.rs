//! Catégories d'élèves de l'école (FR-FIN-001) : internes, boursiers, enfants du
//! personnel… Un frais peut n'en viser qu'une. Rien ne s'efface : une catégorie
//! désactivée reste sur les élèves qui la portent.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use sqlx::FromRow;
use uuid::Uuid;

use crate::commun::{Controle, Identifiant};

const CODE_MAX: usize = 20;

#[derive(FromRow)]
struct Categorie {
    id: Uuid,
    code: String,
    name: String,
    active: bool,
    version: i64,
    student_count: i64,
}

impl Categorie {
    fn json(&self) -> Value {
        json!({
            "id": self.id, "code": self.code, "name": self.name, "active": self.active,
            "version": self.version,
        })
    }
}

async fn charger(op: &mut Operation<'_>) -> Result<Vec<Categorie>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT k.id, k.code, k.name, k.active, k.version,
                (SELECT count(*) FROM students s
                  WHERE s.tenant_id = k.tenant_id AND s.category_id = k.id
                    AND s.status <> 'archived') AS student_count
         FROM student_categories k WHERE k.tenant_id = $1 ORDER BY k.name, k.id",
    )
    .bind(op.acteur.tenant_id())
    .fetch_all(&mut **op)
    .await?)
}

/// `GET /students/categories` : inactives comprises. Le nombre d'élèves n'accompagne la
/// réponse que pour qui les voit tous.
pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "student.read").await?;
    let complet = op.perimetre("student.read").await?.complet;
    let categories = charger(&mut op).await?;
    op.valider().await?;
    let items: Vec<Value> = categories
        .iter()
        .map(|categorie| {
            let mut corps = categorie.json();
            if complet {
                corps["student_count"] = json!(categorie.student_count);
            }
            corps
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

/// Qui tient les dossiers des élèves, ou les frais qu'une catégorie cible. Elles sont
/// communes à l'école : un rôle limité à une classe ne les change pas. Pas
/// `ouvrir_etablissement` : le site en déduirait qu'un tel rôle ne modifie aucun élève
/// (`PERMISSIONS_COMMUNES`).
async fn ouvrir<'a>(acteur: &'a Acteur, etat: &'a AppState) -> Result<Operation<'a>, ErreurApi> {
    let mut op = acteur
        .ouvrir_avec_une(etat, &["student.update", "fee.manage"])
        .await?;
    if !op.perimetre("student.update").await?.complet && !op.perimetre("fee.manage").await?.complet
    {
        return Err(ErreurApi::interdit());
    }
    // Le nom et le code se comparent à ceux de toute la liste : un à la fois.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('people.categories:' || $1, 0))")
        .bind(acteur.tenant_id().to_string())
        .execute(&mut *op)
        .await?;
    Ok(op)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CategorieSaisie {
    /// Absent : tiré du nom.
    code: Option<String>,
    name: Option<String>,
    active: Option<bool>,
    version: Option<i64>,
}

impl CategorieSaisie {
    fn nom(&self) -> Result<String, ErreurApi> {
        let mut controle = Controle::default();
        let nom = controle.requis(
            "name",
            self.name.as_deref(),
            80,
            "Indiquez le nom de la catégorie.",
        );
        controle.texte("code", self.code.as_deref(), CODE_MAX);
        controle.terminer()?;
        Ok(nom)
    }
}

fn existe(message: &'static str, champ: &str) -> ErreurApi {
    ErreurApi::conflit("CATEGORY_EXISTS", message)
        .avec_details(vec![format!("{champ} : {message}")])
}

fn refuser_homonyme(
    categories: &[Categorie],
    nom: &str,
    sauf: Option<Uuid>,
) -> Result<(), ErreurApi> {
    let homonyme = categories
        .iter()
        .any(|autre| Some(autre.id) != sauf && normaliser(&autre.name) == normaliser(nom));
    if homonyme {
        Err(existe("Une catégorie porte déjà ce nom.", "name"))
    } else {
        Ok(())
    }
}

/// Code tiré du nom : « Enfants du personnel » → `ENFANTS-DU-PERSONNEL`, numéroté si une
/// autre catégorie l'a déjà.
fn code_libre(categories: &[Categorie], nom: &str) -> String {
    let base: String = normaliser(nom)
        .to_uppercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(CODE_MAX - 3)
        .collect();
    let base = match base.trim_matches('-') {
        "" => "CATEGORIE",
        code => code,
    };
    let pris = |code: &str| categories.iter().any(|autre| autre.code == code);
    if !pris(base) {
        return base.to_string();
    }
    (2..)
        .map(|rang| format!("{base}-{rang}"))
        .find(|code| !pris(code))
        .unwrap_or_default()
}

/// `POST /students/categories`
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<CategorieSaisie>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let nom = saisie.nom()?;
    let categories = charger(&mut op).await?;
    let code = match saisie.code.as_deref().map(str::trim) {
        Some(code) if !code.is_empty() => code.to_uppercase(),
        _ => code_libre(&categories, &nom),
    };
    if categories.iter().any(|autre| autre.code == code) {
        return Err(existe("Une catégorie porte déjà ce code.", "code"));
    }
    refuser_homonyme(&categories, &nom, None)?;
    let categorie = Categorie {
        id: Uuid::now_v7(),
        code,
        name: nom,
        active: true,
        version: 1,
        student_count: 0,
    };
    sqlx::query(
        "INSERT INTO student_categories (id, tenant_id, code, name) VALUES ($1, $2, $3, $4)",
    )
    .bind(categorie.id)
    .bind(acteur.tenant_id())
    .bind(&categorie.code)
    .bind(&categorie.name)
    .execute(&mut *op)
    .await?;
    let corps = categorie.json();
    op.auditer(
        "student_category.saved",
        "student_category",
        Some(categorie.id),
        None,
        Some(&corps),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// `PUT /students/categories/{id}` : renomme, désactive ou réactive.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<CategorieSaisie>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let categories = charger(&mut op).await?;
    let avant = categories
        .iter()
        .find(|categorie| categorie.id == id)
        .ok_or_else(|| ErreurApi::introuvable("Catégorie introuvable."))?;
    let nom = saisie.nom()?;
    if saisie.version != Some(avant.version) {
        return Err(ErreurApi::version_perimee());
    }
    refuser_homonyme(&categories, &nom, Some(id))?;
    let apres = Categorie {
        id,
        code: avant.code.clone(),
        name: nom,
        active: saisie.active.unwrap_or(avant.active),
        version: avant.version + 1,
        student_count: avant.student_count,
    };
    sqlx::query(
        "UPDATE student_categories
         SET name = $3, active = $4, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&apres.name)
    .bind(apres.active)
    .execute(&mut *op)
    .await?;
    let corps = apres.json();
    op.auditer(
        "student_category.saved",
        "student_category",
        Some(id),
        Some(&avant.json()),
        Some(&corps),
    )
    .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn categorie(code: &str) -> Categorie {
        Categorie {
            id: Uuid::now_v7(),
            code: code.to_string(),
            name: code.to_lowercase(),
            active: true,
            version: 1,
            student_count: 0,
        }
    }

    #[test]
    fn le_code_se_tire_du_nom_sans_jamais_se_repeter() {
        assert_eq!(code_libre(&[], "Élèves internés"), "ELEVES-INTERNES");
        assert_eq!(code_libre(&[], "« »"), "CATEGORIE");
        let prises = [categorie("INTERNES"), categorie("INTERNES-2")];
        assert_eq!(code_libre(&prises, "Internes"), "INTERNES-3");
        let long = code_libre(&[], "Enfants du personnel administratif");
        assert!(long.len() <= CODE_MAX && !long.ends_with('-'), "{long}");
    }
}
