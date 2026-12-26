//! `/academics/class-settings` : comment l'école nomme ses classes (FR-ACD-007) et ce
//! qui se passe quand l'une est pleine (FR-ACD-008).
//!
//! Un nouveau modèle vaut pour les classes à créer. Il renomme les autres seulement si
//! on le demande, et jamais un nom choisi à la main sans l'avoir dit : l'aperçu les
//! montre avant d'enregistrer.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Controle, Filtres, conflit_champ, exiger_version, verrouiller_structure};
use crate::modeles::{MORCEAUX_USUELS, ModeleNom, Nommee, SEPARATEUR_USUEL};

const LECTURE: &[&str] = &["academic.class.read", "academic.structure.manage"];
const ECRITURE: &str = "academic.structure.manage";

/// Classes à venir seulement, ou aussi celles d'une année ouverte.
const RENOMMAGES: [&str; 3] = ["none", "automatic", "all"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct Regles {
    name_parts: Vec<String>,
    name_separator: String,
    /// `warn` : dépasser se confirme ; `block` : c'est refusé.
    capacity_policy: String,
    /// `0` tant que l'école n'a rien réglé.
    version: i64,
}

impl Regles {
    pub fn modele(&self) -> Result<ModeleNom, ErreurApi> {
        ModeleNom::lire(&self.name_parts, &self.name_separator)
            .map_err(|raison| ErreurApi::validation(vec![format!("name_parts : {raison}")]))
    }
}

pub async fn charger(op: &mut Operation<'_>) -> Result<Regles, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let regles: Option<Regles> = sqlx::query_as(
        "SELECT name_parts, name_separator, capacity_policy, version
         FROM class_settings WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(&mut **op)
    .await?;
    Ok(regles.unwrap_or_else(|| Regles {
        name_parts: MORCEAUX_USUELS.map(str::to_string).to_vec(),
        name_separator: SEPARATEUR_USUEL.to_string(),
        capacity_policy: "warn".to_string(),
        version: 0,
    }))
}

/// `GET /academics/class-settings`
pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let regles = charger(&mut op).await?;
    op.valider().await?;
    Ok(Json(regles).into_response())
}

/// Classe d'une année ouverte, avec de quoi composer son nom.
#[derive(Debug, sqlx::FromRow)]
struct Existante {
    id: Uuid,
    academic_year_id: Uuid,
    year_name: String,
    campus_id: Option<Uuid>,
    display_name: String,
    custom_name: bool,
    parallel_code: String,
    grade_name: String,
    grade_code: String,
    section_name: Option<String>,
    section_code: Option<String>,
}

impl Existante {
    fn propose(&self, modele: &ModeleNom) -> String {
        modele.composer(&Nommee {
            annee: &self.grade_name,
            annee_code: &self.grade_code,
            section: self
                .section_name
                .as_deref()
                .zip(self.section_code.as_deref()),
            parallele: &self.parallel_code,
        })
    }
}

/// Une année clôturée garde ses noms (BR-ACD-09), une classe archivée aussi.
async fn classes_ouvertes(op: &mut Operation<'_>) -> Result<Vec<Existante>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT c.id, c.academic_year_id, y.name AS year_name, c.campus_id, c.display_name,
                c.custom_name, c.parallel_code, g.name AS grade_name, g.code AS grade_code,
                s.name AS section_name, s.code AS section_code
         FROM classes c
         JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles k ON k.tenant_id = g.tenant_id AND k.id = g.cycle_id
         LEFT JOIN sections s ON s.tenant_id = c.tenant_id AND s.id = c.section_id
         WHERE c.tenant_id = $1 AND c.status <> 'archived' AND y.status IN ('planned', 'active')
         ORDER BY y.start_date, k.sequence, g.sequence, g.name, s.sequence NULLS FIRST, s.name,
                  c.parallel_code",
    )
    .bind(tenant_id)
    .fetch_all(&mut **op)
    .await?)
}

/// Sans classe encore, l'aperçu se fait sur la structure de l'école.
async fn exemples(op: &mut Operation<'_>, modele: &ModeleNom) -> Result<Vec<String>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let grades: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT g.name, g.code, s.name, s.code
         FROM grades g
         JOIN cycles k ON k.tenant_id = g.tenant_id AND k.id = g.cycle_id
         LEFT JOIN LATERAL (
             SELECT s.name, s.code FROM grade_sections gs
             JOIN sections s ON s.tenant_id = gs.tenant_id AND s.id = gs.section_id
             WHERE gs.tenant_id = g.tenant_id AND gs.grade_id = g.id AND s.active
             ORDER BY s.sequence, s.name LIMIT 1) s ON true
         WHERE g.tenant_id = $1 AND g.active AND k.active
         ORDER BY s.name IS NULL, k.sequence, g.sequence LIMIT 4",
    )
    .bind(tenant_id)
    .fetch_all(&mut **op)
    .await?;
    Ok(grades
        .iter()
        .map(|(annee, code, section, section_code)| {
            modele.composer(&Nommee {
                annee,
                annee_code: code,
                section: section.as_deref().zip(section_code.as_deref()),
                parallele: "A",
            })
        })
        .collect())
}

#[derive(Debug, Deserialize)]
pub struct ModeleDemande {
    /// Morceaux séparés par des virgules.
    #[serde(default)]
    parts: String,
    #[serde(default)]
    separator: String,
}

/// `GET /academics/class-settings/preview` : ce que donnerait un modèle sur les classes
/// de l'école. Rien n'est enregistré.
pub async fn apercu(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(demande): Filtres<ModeleDemande>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let morceaux: Vec<&str> = demande.parts.split(',').filter(|m| !m.is_empty()).collect();
    let modele = ModeleNom::lire(&morceaux, &demande.separator)
        .map_err(|raison| ErreurApi::validation(vec![format!("name_parts : {raison}")]))?;
    let classes = classes_ouvertes(&mut op).await?;
    let examples = if classes.is_empty() {
        exemples(&mut op, &modele).await?
    } else {
        Vec::new()
    };
    op.valider().await?;
    let items: Vec<Value> = classes
        .iter()
        .map(|classe| {
            json!({
                "id": classe.id,
                "year_name": classe.year_name,
                "current": classe.display_name,
                "proposed": classe.propose(&modele),
                "custom_name": classe.custom_name,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items, "examples": examples })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieRegles {
    #[serde(default)]
    name_parts: Vec<String>,
    #[serde(default)]
    name_separator: String,
    #[serde(default)]
    capacity_policy: String,
    /// `none` : les classes à venir ; `automatic` : aussi celles dont personne n'a choisi
    /// le nom ; `all` : aussi celles nommées à la main.
    rename: Option<String>,
    version: Option<i64>,
}

/// `PUT /academics/class-settings`
pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieRegles>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let avant = charger(&mut op).await?;
    exiger_version(saisie.version, avant.version)?;
    let mut controle = Controle::default();
    let modele = ModeleNom::lire(&saisie.name_parts, &saisie.name_separator)
        .map_err(|raison| controle.refuser("name_parts", raison))
        .ok();
    if !matches!(saisie.capacity_policy.as_str(), "warn" | "block") {
        controle.refuser("capacity_policy", "Choisissez d'avertir ou de refuser.");
    }
    let renommage = saisie.rename.as_deref().unwrap_or("none");
    if !RENOMMAGES.contains(&renommage) {
        controle.refuser("rename", "Choisissez les classes à renommer.");
    }
    controle.verifier()?;
    let Some(modele) = modele else {
        return Err(ErreurApi::validation(Vec::new()));
    };

    let voulues = Regles {
        name_parts: saisie.name_parts,
        name_separator: saisie.name_separator,
        capacity_policy: saisie.capacity_policy,
        version: avant.version,
    };
    if voulues != avant {
        sqlx::query(
            "INSERT INTO class_settings
                 (id, tenant_id, name_parts, name_separator, capacity_policy, updated_by)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT ON CONSTRAINT class_settings_tenant_unique DO UPDATE
                SET name_parts = excluded.name_parts, name_separator = excluded.name_separator,
                    capacity_policy = excluded.capacity_policy, updated_by = excluded.updated_by,
                    updated_at = now(), version = class_settings.version + 1",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(&voulues.name_parts)
        .bind(&voulues.name_separator)
        .bind(&voulues.capacity_policy)
        .bind(acteur.user_id())
        .execute(&mut *op)
        .await?;
    }
    let apres = charger(&mut op).await?;
    if voulues != avant {
        op.auditer(
            "academic.class_settings_saved",
            "class_settings",
            None,
            Some(&json!(avant)),
            Some(&json!(apres)),
        )
        .await?;
    }
    let renommees = match renommage {
        "none" => 0,
        choix => renommer(&mut op, &modele, choix == "all").await?,
    };
    op.valider().await?;
    let mut corps = json!(apres);
    corps["renamed"] = json!(renommees);
    Ok(Json(corps).into_response())
}

/// Applique le modèle aux classes des années ouvertes et rend leur nombre.
async fn renommer(
    op: &mut Operation<'_>,
    modele: &ModeleNom,
    aussi_a_la_main: bool,
) -> Result<usize, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    // Les créations de classes attendent : elles prennent le même verrou.
    sqlx::query(
        "SELECT 1 FROM academic_years
         WHERE tenant_id = $1 AND status IN ('planned', 'active') ORDER BY id FOR UPDATE",
    )
    .bind(tenant_id)
    .execute(&mut **op)
    .await?;
    let classes = classes_ouvertes(op).await?;
    let noms: Vec<(&Existante, String)> = classes
        .iter()
        .map(|classe| {
            let nom = if aussi_a_la_main || !classe.custom_name {
                classe.propose(modele)
            } else {
                classe.display_name.clone()
            };
            (classe, nom)
        })
        .collect();
    refuser_homonymes(&noms)?;
    let changees: Vec<&(&Existante, String)> = noms
        .iter()
        .filter(|(classe, nom)| *nom != classe.display_name)
        .collect();
    sqlx::query(
        "UPDATE classes c
         SET display_name = u.nom, custom_name = false, version = c.version + 1,
             updated_at = now()
         FROM unnest($2::uuid[], $3::text[]) AS u (id, nom)
         WHERE c.tenant_id = $1 AND c.id = u.id",
    )
    .bind(tenant_id)
    .bind(changees.iter().map(|(c, _)| c.id).collect::<Vec<_>>())
    .bind(
        changees
            .iter()
            .map(|(_, nom)| nom.clone())
            .collect::<Vec<_>>(),
    )
    .execute(&mut **op)
    .await?;
    // Un nom écrit à la main que le modèle donne aussi n'a plus rien de particulier : il
    // suivra désormais la section et le parallèle, comme les autres.
    sqlx::query("UPDATE classes SET custom_name = false WHERE tenant_id = $1 AND id = ANY($2)")
        .bind(tenant_id)
        .bind(
            classes
                .iter()
                .filter(|classe| {
                    classe.custom_name && classe.propose(modele) == classe.display_name
                })
                .map(|classe| classe.id)
                .collect::<Vec<_>>(),
        )
        .execute(&mut **op)
        .await?;
    for (classe, nom) in &changees {
        op.auditer(
            "academic.class_updated",
            "class",
            Some(classe.id),
            Some(&json!({ "display_name": classe.display_name })),
            Some(&json!({ "display_name": nom })),
        )
        .await?;
    }
    Ok(changees.len())
}

/// Deux classes d'un même campus ne portent pas le même nom la même année.
fn refuser_homonymes(noms: &[(&Existante, String)]) -> Result<(), ErreurApi> {
    let mut pris: HashMap<(Uuid, Option<Uuid>, String), &Existante> = HashMap::new();
    for (classe, nom) in noms {
        let cle = (classe.academic_year_id, classe.campus_id, normaliser(nom));
        let Some(autre) = pris.insert(cle, *classe) else {
            continue;
        };
        let message = format!(
            "« {nom} » désignerait deux classes : {} et {}. Ajoutez un morceau au modèle.",
            autre.display_name, classe.display_name
        );
        return Err(
            conflit_champ("CLASS_NAME_TAKEN", "name_parts", &message).avec_donnees(json!({
                "classes": [
                    { "id": autre.id, "display_name": autre.display_name },
                    { "id": classe.id, "display_name": classe.display_name },
                ],
            })),
        );
    }
    Ok(())
}
