//! Liste et détail des bulletins (US-12-04, US-12-06).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use kernel::texte::nom_affiche;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{Acces, bulletin_introuvable};
use crate::appreciations::peut_saisir;
use crate::calcul::canonique;
use crate::instantane::{Genre, empreinte};

#[derive(Debug, Deserialize)]
pub struct Filtres {
    class_id: Option<Uuid>,
    period_id: Option<Uuid>,
    student_id: Option<Uuid>,
    #[serde(rename = "type")]
    genre: Option<String>,
    status: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct Carte {
    pub id: Uuid,
    pub number: String,
    pub report_card_type: String,
    pub revision: i32,
    pub status: String,
    pub supersedes_id: Option<Uuid>,
    pub amendment_reason: Option<String>,
    pub published_id: Option<Uuid>,
    pub enrollment_id: Uuid,
    pub student_id: Uuid,
    pub matricule: String,
    pub last_name: String,
    pub middle_name: Option<String>,
    pub first_name: String,
    pub class_id: Uuid,
    pub class_name: String,
    pub period_id: Option<Uuid>,
    pub period_name: Option<String>,
    pub year_id: Uuid,
    pub year_name: String,
    pub general_percentage: Decimal,
    pub rank: Option<i32>,
    pub class_size: i32,
    pub decision: Option<String>,
    pub conduct: Option<String>,
    pub application: Option<String>,
    pub missing_marks: i32,
    pub ungraded_subjects: i32,
    pub generated_at: DateTime<Utc>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub published_at: Option<DateTime<Utc>>,
    pub version: i64,
}

impl Carte {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "number": self.number,
            "type": self.report_card_type,
            "revision": self.revision,
            "status": self.status,
            "supersedes_id": self.supersedes_id,
            "amendment_reason": self.amendment_reason,
            // Version encore lue par les familles pendant qu'un avenant se
            // prépare.
            "published_id": self.published_id,
            "enrollment_id": self.enrollment_id,
            "student": {
                "id": self.student_id,
                "matricule": self.matricule,
                "display_name":
                    nom_affiche(&self.last_name, self.middle_name.as_deref(), &self.first_name),
            },
            "class": { "id": self.class_id, "display_name": self.class_name },
            "period": self.period_id.map(|id| json!({ "id": id, "name": self.period_name })),
            "year": { "id": self.year_id, "name": self.year_name },
            "percentage": canonique(self.general_percentage),
            "rank": self.rank,
            "class_size": self.class_size,
            "decision": self.decision,
            "conduct": self.conduct,
            "application": self.application,
            "missing_marks": self.missing_marks,
            "ungraded_subjects": self.ungraded_subjects,
            "generated_at": self.generated_at,
            "reviewed_at": self.reviewed_at,
            "published_at": self.published_at,
            "version": self.version,
        })
    }
}

macro_rules! carte {
    ($suite:literal) => {
        concat!(
            "SELECT rc.id, rc.number, rc.report_card_type, rc.revision, rc.status,
                    rc.supersedes_id, rc.amendment_reason,
                    (SELECT p.id FROM report_cards p
                      WHERE p.tenant_id = rc.tenant_id AND p.enrollment_id = rc.enrollment_id
                        AND p.period_id IS NOT DISTINCT FROM rc.period_id
                        AND p.report_card_type = rc.report_card_type
                        AND p.status = 'published') AS published_id,
                    rc.enrollment_id, s.id AS student_id, s.matricule, pe.last_name,
                    pe.middle_name, pe.first_name, rc.class_id, c.display_name AS class_name,
                    rc.period_id, ap.name AS period_name, y.id AS year_id, y.name AS year_name,
                    rc.general_percentage, rc.rank, rc.class_size, rc.decision, rc.conduct,
                    rc.application,
                    coalesce((rc.snapshot #>> '{result,missing_marks}')::integer, 0)
                        AS missing_marks,
                    coalesce((rc.snapshot #>> '{result,ungraded_subjects}')::integer, 0)
                        AS ungraded_subjects,
                    rc.generated_at, rc.reviewed_at, rc.published_at, rc.version
             FROM report_cards rc
             JOIN enrollments e ON e.tenant_id = rc.tenant_id AND e.id = rc.enrollment_id
             JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
             JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
             JOIN classes c ON c.tenant_id = rc.tenant_id AND c.id = rc.class_id
             JOIN academic_years y ON y.tenant_id = rc.tenant_id AND y.id = rc.academic_year_id
             LEFT JOIN academic_periods ap
               ON ap.tenant_id = rc.tenant_id AND ap.id = rc.period_id
             WHERE rc.tenant_id = $1 ",
            $suite
        )
    };
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(
            &etat,
            &[
                "reportcard.read",
                "reportcard.generate",
                "reportcard.publish",
            ],
        )
        .await?;
    if filtres.class_id.is_none() && filtres.student_id.is_none() {
        return Err(ErreurApi::validation(vec![
            "class_id : choisissez une classe ou un élève.".to_owned(),
        ]));
    }
    // Une classe et une période, c'est un bulletin par élève : la liste a la
    // taille de la classe. Toute l'année d'une classe n'aurait plus cette borne.
    if filtres.student_id.is_none()
        && filtres.period_id.is_none()
        && filtres.genre.as_deref() != Some(Genre::Annual.code())
    {
        return Err(ErreurApi::validation(vec![
            "period_id : choisissez une période, ou les bulletins annuels.".to_owned(),
        ]));
    }
    if filtres
        .genre
        .as_deref()
        .is_some_and(|genre| Genre::lire(genre).is_none())
    {
        return Err(ErreurApi::validation(vec![
            "type : valeur inconnue.".to_owned(),
        ]));
    }
    let acces = Acces::charger(&mut op).await?;
    // Une ligne par élève et par période : la version la plus récente que
    // l'acteur a le droit de voir.
    let cartes: Vec<Carte> = sqlx::query_as(carte!(
        "AND ($2::uuid IS NULL OR rc.class_id = $2)
         AND ($3::uuid IS NULL OR rc.period_id = $3)
         AND ($4::uuid IS NULL OR s.id = $4)
         AND ($5::text IS NULL OR rc.report_card_type = $5)
         AND ($6::text IS NULL OR rc.status = $6)
         AND ($7 OR rc.class_id = ANY($8)
              OR (rc.status = 'published'
                  AND ($9 OR rc.class_id = ANY($10) OR s.id = ANY($11))))
         AND rc.revision = (
              SELECT max(v.revision) FROM report_cards v
              WHERE v.tenant_id = rc.tenant_id AND v.enrollment_id = rc.enrollment_id
                AND v.period_id IS NOT DISTINCT FROM rc.period_id
                AND v.report_card_type = rc.report_card_type
                AND (v.status = 'published' OR $7 OR rc.class_id = ANY($8)))
         ORDER BY pe.search_name, rc.enrollment_id, ap.start_date NULLS LAST, rc.id"
    ))
    .bind(acteur.tenant_id())
    .bind(filtres.class_id)
    .bind(filtres.period_id)
    .bind(filtres.student_id)
    .bind(&filtres.genre)
    .bind(&filtres.status)
    .bind(acces.preparation.complet)
    .bind(&acces.preparation.classes)
    .bind(acces.lecture.complet)
    .bind(&acces.lecture.classes)
    .bind(&acces.lecture.eleves)
    .fetch_all(&mut *op)
    .await?;
    // Le nom du titulaire ne le dirait pas : absent, c'est son remplaçant qui remplit la
    // grille de conduite.
    let conduite = match filtres.class_id {
        Some(classe) => peut_saisir(&mut op, classe).await?,
        None => false,
    };
    op.valider().await?;
    let items: Vec<Value> = cartes.iter().map(Carte::json).collect();
    // Jamais coupée : le total le dit à qui la lit.
    Ok(
        Json(json!({ "total": items.len(), "can_appraise": conduite, "items": items }))
            .into_response(),
    )
}

#[derive(Debug, sqlx::FromRow)]
struct Version {
    id: Uuid,
    number: String,
    revision: i32,
    status: String,
    amendment_reason: Option<String>,
    generated_at: DateTime<Utc>,
    published_at: Option<DateTime<Utc>>,
}

/// Bulletin complet si l'acteur a le droit de le voir, sinon `404`.
pub async fn detailler(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let acces = Acces::charger(op).await?;
    let carte: Carte = sqlx::query_as(carte!("AND rc.id = $2"))
        .bind(op.acteur.tenant_id())
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .filter(|carte: &Carte| acces.voit(&carte.status, carte.class_id, carte.student_id))
        .ok_or_else(bulletin_introuvable)?;
    let (instantane, checksum): (Value, String) = sqlx::query_as(
        "SELECT snapshot, checksum FROM report_cards WHERE tenant_id = $1 AND id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut **op)
    .await?;
    let prepare = acces.prepare(carte.class_id);
    let versions: Vec<Version> = sqlx::query_as(
        "SELECT id, number, revision, status, amendment_reason, generated_at, published_at
         FROM report_cards
         WHERE tenant_id = $1 AND enrollment_id = $2 AND period_id IS NOT DISTINCT FROM $3
           AND report_card_type = $4 AND ($5 OR status = 'published')
         ORDER BY revision DESC",
    )
    .bind(op.acteur.tenant_id())
    .bind(carte.enrollment_id)
    .bind(carte.period_id)
    .bind(&carte.report_card_type)
    .bind(prepare)
    .fetch_all(&mut **op)
    .await?;
    let en_preparation = matches!(carte.status.as_str(), "draft" | "generated" | "reviewed");
    let derniere = versions
        .first()
        .is_none_or(|version| version.id == carte.id);
    let mut corps = carte.json();
    corps["checksum_valid"] = json!(empreinte(&instantane) == checksum);
    corps["checksum"] = json!(checksum);
    corps["snapshot"] = instantane;
    corps["versions"] = versions
        .iter()
        .map(|version| {
            json!({
                "id": version.id, "number": version.number, "revision": version.revision,
                "status": version.status, "amendment_reason": version.amendment_reason,
                "generated_at": version.generated_at, "published_at": version.published_at,
            })
        })
        .collect();
    corps["actions"] = json!({
        "appraise": prepare && en_preparation && op.peut("reportcard.generate"),
        "review": prepare && matches!(carte.status.as_str(), "draft" | "generated")
            && op.peut("reportcard.generate"),
        "publish": prepare && carte.status == "reviewed" && op.peut("reportcard.publish"),
        "amend": prepare && carte.status == "published" && derniere
            && op.peut("reportcard.publish"),
    });
    Ok(corps)
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(
            &etat,
            &[
                "reportcard.read",
                "reportcard.generate",
                "reportcard.publish",
            ],
        )
        .await?;
    let corps = detailler(&mut op, id).await?;
    // Le détail porte les notes, le rang et la décision : l'ouvrir laisse la
    // même trace que le télécharger (US-12-06).
    op.auditer("reportcard.viewed", "report_card", Some(id), None, None)
        .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
