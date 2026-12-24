//! Qui peut consulter quel élève : l'unique règle d'accès du module.
//!
//! Le droit vient du lien de famille, jamais d'une permission ni d'un rôle
//! (contrats-modules § 4.12, UC-STD-009) : un tuteur actif dont le lien est
//! actif et vérifié, ou le compte de l'élève lui-même.
//!
//! `Operation::perimetre` ne suffit pas ici : pour un propriétaire ou un
//! directeur, il répond « tout l'établissement » sans dire quels élèves sont
//! ses enfants. Un membre du personnel ne doit voir que ceux-là.

use chrono::NaiveDate;
use kernel::texte::nom_affiche;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

/// `relationship_type` du compte de l'élève lui-même.
const SOI_MEME: &str = "self";

/// Élève que l'acteur peut consulter, avec son inscription de référence :
/// celle de l'année active, à défaut la plus récente.
#[derive(Debug, sqlx::FromRow)]
pub struct Dossier {
    pub eleve: Uuid,
    matricule: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    pub relation: String,
    /// Classe de l'inscription, `None` si l'élève n'y est plus.
    pub classe: Option<Uuid>,
    classe_nom: Option<String>,
    /// Inscription active dans une année qui n'est pas terminée.
    pub en_cours: bool,
    pub annee: Option<Uuid>,
    annee_nom: Option<String>,
    pub annee_debut: Option<NaiveDate>,
    pub annee_fin: Option<NaiveDate>,
}

impl Dossier {
    pub fn est_soi_meme(&self) -> bool {
        self.relation == SOI_MEME
    }

    /// `StudentRef` du contrat, avec le prénom : c'est lui qu'un parent
    /// reconnaît dans le sélecteur d'enfant.
    pub fn ref_eleve(&self) -> Value {
        json!({
            "id": self.eleve,
            "matricule": self.matricule,
            "display_name": nom_affiche(
                &self.last_name, self.middle_name.as_deref(), &self.first_name,
            ),
            "first_name": self.first_name,
        })
    }

    pub fn ref_classe(&self) -> Value {
        match (&self.classe, &self.classe_nom) {
            (Some(id), Some(nom)) => json!({ "id": id, "display_name": nom }),
            _ => Value::Null,
        }
    }

    pub fn ref_annee(&self) -> Value {
        match (&self.annee, &self.annee_nom) {
            (Some(id), Some(nom)) => json!({ "id": id, "name": nom }),
            _ => Value::Null,
        }
    }
}

/// Élèves de l'acteur, ou le seul `eleve` demandé s'il en fait partie.
pub async fn dossiers(
    op: &mut Operation<'_>,
    eleve: Option<Uuid>,
) -> Result<Vec<Dossier>, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mut dossiers: Vec<Dossier> = sqlx::query_as(
        "WITH liens AS (
             SELECT gs.student_id, gs.relationship_type AS relation
             FROM persons p
             JOIN guardians g
               ON g.tenant_id = p.tenant_id AND g.person_id = p.id AND g.status = 'active'
             JOIN guardian_students gs
               ON gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
              AND gs.status = 'active' AND gs.verified_at IS NOT NULL
             WHERE p.tenant_id = $1 AND p.user_id = $2
             UNION ALL
             SELECT s.id, $4
             FROM persons p
             JOIN students s ON s.tenant_id = p.tenant_id AND s.person_id = p.id
             WHERE p.tenant_id = $1 AND p.user_id = $2
         )
         SELECT s.id AS eleve, s.matricule, p.last_name, p.middle_name, p.first_name, l.relation,
                i.classe, i.classe_nom, coalesce(i.en_cours, false) AS en_cours,
                coalesce(i.annee, a.id) AS annee, coalesce(i.annee_nom, a.name) AS annee_nom,
                coalesce(i.debut, a.start_date) AS annee_debut,
                coalesce(i.fin, a.end_date) AS annee_fin
         FROM liens l
         JOIN students s
           ON s.tenant_id = $1 AND s.id = l.student_id AND s.status <> 'archived'
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         LEFT JOIN academic_years a ON a.tenant_id = $1 AND a.status = 'active'
         LEFT JOIN LATERAL (
             SELECT CASE WHEN e.status IN ('active', 'completed') THEN c.id END AS classe,
                    c.display_name AS classe_nom,
                    e.status = 'active' AND y.status IN ('planned', 'active') AS en_cours,
                    y.id AS annee, y.name AS annee_nom, y.start_date AS debut, y.end_date AS fin
             FROM enrollments e
             JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
             JOIN academic_years y ON y.tenant_id = e.tenant_id AND y.id = e.academic_year_id
             WHERE e.tenant_id = $1 AND e.student_id = s.id
               AND e.status NOT IN ('draft', 'archived')
             ORDER BY y.status = 'active' DESC, y.start_date DESC, e.status = 'active' DESC,
                      e.enrollment_date DESC, e.id DESC
             LIMIT 1
         ) i ON true
         WHERE $3::uuid IS NULL OR s.id = $3
         ORDER BY p.search_name, s.id, l.relation = $4",
    )
    .bind(tenant_id)
    .bind(user_id)
    .bind(eleve)
    .bind(SOI_MEME)
    .fetch_all(&mut **op)
    .await?;
    // Élève majeur et tuteur de lui-même : une seule ligne, celle du tuteur.
    dossiers.dedup_by_key(|dossier| dossier.eleve);
    Ok(dossiers)
}

/// Dossier d'un élève de l'acteur. Identifiant illisible ou inconnu, élève
/// d'une autre famille ou d'un autre établissement, lien non vérifié ou
/// terminé, élève archivé : le même `404`, qui ne révèle rien.
pub async fn exiger(op: &mut Operation<'_>, identifiant: &str) -> Result<Dossier, ErreurApi> {
    let introuvable = || ErreurApi::introuvable("Élève introuvable.");
    let eleve = Uuid::parse_str(identifiant).map_err(|_| introuvable())?;
    dossiers(op, Some(eleve))
        .await?
        .into_iter()
        .next()
        .ok_or_else(introuvable)
}
