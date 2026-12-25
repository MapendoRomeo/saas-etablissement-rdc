//! Inscriptions : lecture, historique et entrée dans une classe (US-07-02).
//! Une inscription n'est jamais supprimée ; chaque affectation à une classe est
//! datée.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{Datelike, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Perimetre, Resultat, page};
use sqlx::FromRow;
use uuid::Uuid;

use crate::annonces;
use crate::classes::{Classe, verrouiller_classe};
use crate::commun::{
    Controle, Identifiant, classe_ref, eleve_ref, exiger_id, motif_contenu, motifs_recherche,
};
use crate::eleves::{exiger_non_archive, exiger_visible};

const STATUTS: [&str; 6] = [
    "draft",
    "active",
    "transferred",
    "withdrawn",
    "completed",
    "archived",
];

pub async fn annee_active(op: &mut Operation<'_>) -> Result<Option<Uuid>, ErreurApi> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM academic_years WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(op.acteur.tenant_id())
    .fetch_optional(&mut **op)
    .await?)
}

pub async fn a_une_inscription_active(
    op: &mut Operation<'_>,
    eleve: Uuid,
) -> Result<bool, ErreurApi> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM enrollments
          WHERE tenant_id = $1 AND student_id = $2 AND status = 'active')",
    )
    .bind(op.acteur.tenant_id())
    .bind(eleve)
    .fetch_one(&mut **op)
    .await?)
}

const DEJA_INSCRIT: &[(&str, &str, &str)] = &[(
    "enrollments_active_unique",
    "ALREADY_ENROLLED",
    "Cet élève a déjà une inscription en cours pour cette année.",
)];

/// Crée l'inscription, sa première affectation et l'audit. La classe est déjà
/// verrouillée et contrôlée.
pub async fn inscrire(
    op: &mut Operation<'_>,
    eleve: Uuid,
    classe: &Classe,
    date: NaiveDate,
) -> Result<Uuid, ErreurApi> {
    if date > classe.year_end {
        return Err(ErreurApi::validation(vec![format!(
            "enrollment_date : La date dépasse la fin de l'année {}.",
            classe.year_name
        )]));
    }
    let tenant = op.acteur.tenant_id();
    let auteur = op.acteur.user_id();
    let numero = op.numero("enrollment", date.year()).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO enrollments
             (id, tenant_id, academic_year_id, student_id, class_id, number, enrollment_date,
              created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(tenant)
    .bind(classe.academic_year_id)
    .bind(eleve)
    .bind(classe.id)
    .bind(&numero)
    .bind(date)
    .bind(auteur)
    .execute(&mut **op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, DEJA_INSCRIT))?;
    affecter(op, id, classe.id, date, None).await?;
    // Un élève parti redevient présent dans l'établissement.
    sqlx::query(
        "UPDATE students SET status = 'active', updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND status = 'inactive'",
    )
    .bind(tenant)
    .bind(eleve)
    .execute(&mut **op)
    .await?;
    op.auditer(
        "enrollment.created",
        "enrollment",
        Some(id),
        None,
        Some(&json!({
            "number": numero, "student_id": eleve, "class_id": classe.id,
            "class": classe.display_name, "academic_year": classe.year_name,
            "enrollment_date": date,
        })),
    )
    .await?;
    annonces::inscription(op, eleve, classe).await?;
    Ok(id)
}

pub async fn affecter(
    op: &mut Operation<'_>,
    inscription: Uuid,
    classe: Uuid,
    debut: NaiveDate,
    motif: Option<&str>,
) -> Result<(), ErreurApi> {
    sqlx::query(
        "INSERT INTO enrollment_class_history
             (id, tenant_id, enrollment_id, class_id, start_date, reason, changed_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(op.acteur.tenant_id())
    .bind(inscription)
    .bind(classe)
    .bind(debut)
    .bind(motif)
    .bind(op.acteur.user_id())
    .execute(&mut **op)
    .await?;
    Ok(())
}

#[derive(FromRow)]
pub struct Ligne {
    pub id: Uuid,
    number: String,
    pub enrollment_date: NaiveDate,
    pub status: String,
    exit_date: Option<NaiveDate>,
    exit_reason: Option<String>,
    pub version: i64,
    pub academic_year_id: Uuid,
    year_name: String,
    year_status: String,
    pub year_end: NaiveDate,
    pub class_id: Uuid,
    pub class_name: String,
    pub student_id: Uuid,
    matricule: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    gender: Option<String>,
    birth_date: Option<NaiveDate>,
}

impl Ligne {
    /// `motifs` : les raisons d'un départ ne sont pas montrées aux familles.
    fn json(&self, motifs: bool) -> Value {
        json!({
            "id": self.id,
            "number": self.number,
            "academic_year": {
                "id": self.academic_year_id, "name": self.year_name, "status": self.year_status,
            },
            "class": classe_ref(Some(self.class_id), Some(&self.class_name)),
            "enrollment_date": self.enrollment_date,
            "status": self.status,
            "exit_date": self.exit_date,
            "exit_reason": self.exit_reason.as_deref().filter(|_| motifs),
            "version": self.version,
        })
    }

    fn json_avec_eleve(&self, motifs: bool) -> Value {
        let mut corps = self.json(motifs);
        corps["student"] = eleve_ref(
            self.student_id,
            &self.matricule,
            &self.last_name,
            self.middle_name.as_deref(),
            &self.first_name,
        );
        corps["gender"] = json!(self.gender);
        corps["birth_date"] = json!(self.birth_date);
        corps
    }
}

macro_rules! selection {
    () => {
        "SELECT e.id, e.number, e.enrollment_date, e.status, e.exit_date, e.exit_reason, e.version,
                e.academic_year_id, y.name AS year_name, y.status AS year_status,
                y.end_date AS year_end, e.class_id, c.display_name AS class_name, e.student_id, s.matricule,
                p.last_name, p.middle_name, p.first_name, p.gender, p.birth_date"
    };
}

macro_rules! depuis_inscriptions {
    () => {
        " FROM enrollments e
          JOIN academic_years y ON y.tenant_id = e.tenant_id AND y.id = e.academic_year_id
          JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
          JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
          JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
          WHERE e.tenant_id = $1"
    };
}

/// Inscriptions d'un élève, de la plus récente à la plus ancienne, avec les
/// classes successives.
pub async fn historique(
    op: &mut Operation<'_>,
    eleve: Uuid,
    motifs: bool,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let lignes: Vec<Ligne> = sqlx::query_as(concat!(
        selection!(),
        depuis_inscriptions!(),
        " AND e.student_id = $2 ORDER BY y.start_date DESC, e.created_at DESC"
    ))
    .bind(tenant)
    .bind(eleve)
    .fetch_all(&mut **op)
    .await?;
    let affectations: Vec<Affectation> = sqlx::query_as(
        "SELECT h.enrollment_id, h.class_id, c.display_name AS class_name, h.start_date, h.end_date,
                h.reason, h.changed_by, l.label AS changed_by_label
         FROM enrollment_class_history h
         JOIN enrollments e ON e.tenant_id = h.tenant_id AND e.id = h.enrollment_id
         JOIN classes c ON c.tenant_id = h.tenant_id AND c.id = h.class_id
         LEFT JOIN LATERAL libelles_comptes(ARRAY[h.changed_by]) l ON $3
         WHERE h.tenant_id = $1 AND e.student_id = $2
         ORDER BY h.start_date DESC, h.created_at DESC",
    )
    .bind(tenant)
    .bind(eleve)
    .bind(motifs)
    .fetch_all(&mut **op)
    .await?;
    Ok(lignes
        .iter()
        .map(|ligne| {
            let mut corps = ligne.json(motifs);
            corps["class_history"] = affectations
                .iter()
                .filter(|affectation| affectation.enrollment_id == ligne.id)
                .map(|affectation| affectation.json(motifs))
                .collect();
            corps
        })
        .collect())
}

#[derive(FromRow)]
struct Affectation {
    enrollment_id: Uuid,
    class_id: Uuid,
    class_name: String,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    reason: Option<String>,
    changed_by: Uuid,
    changed_by_label: Option<String>,
}

impl Affectation {
    fn json(&self, motifs: bool) -> Value {
        json!({
            "class": classe_ref(Some(self.class_id), Some(&self.class_name)),
            "start_date": self.start_date,
            "end_date": self.end_date,
            "reason": self.reason.as_deref().filter(|_| motifs),
            "changed_by": motifs.then(|| json!({
                "user_id": self.changed_by, "label": self.changed_by_label,
            })),
        })
    }
}

/// Inscription en cours : celle de l'année active, sinon la prochaine.
pub fn en_cours(inscriptions: &[Value]) -> Value {
    let actives = || {
        inscriptions
            .iter()
            .filter(|inscription| inscription["status"] == "active")
    };
    actives()
        .find(|inscription| inscription["academic_year"]["status"] == "active")
        .or_else(|| actives().next())
        .cloned()
        .unwrap_or(Value::Null)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filtres {
    q: Option<String>,
    class_id: Option<String>,
    status: Option<String>,
    year_id: Option<String>,
    /// Écarte les élèves déjà inscrits dans cette année (réinscription).
    not_enrolled_in: Option<String>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "enrollment.read").await?;
    let perimetre = op.perimetre("enrollment.read").await?;
    let mut controle = Controle::default();
    let classe = controle.uuid("class_id", filtres.class_id.as_deref());
    let annee = controle.uuid("year_id", filtres.year_id.as_deref());
    let cible = controle.uuid("not_enrolled_in", filtres.not_enrolled_in.as_deref());
    let statut = controle.choix("status", filtres.status.as_deref(), &STATUTS);
    controle.terminer()?;
    // La classe désigne déjà son année.
    let annee = match (annee, classe) {
        (None, None) => Some(annee_active(&mut op).await?.ok_or_else(|| {
            ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active.")
        })?),
        (annee, _) => annee,
    };
    let recherche = filtres
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let motifs = motifs_recherche(recherche);
    let numero = recherche.map(|q| motif_contenu(&q.to_lowercase()));

    macro_rules! filtre {
        () => {
            concat!(
                depuis_inscriptions!(),
                " AND ($2::uuid IS NULL OR e.academic_year_id = $2)
                  AND ($3::uuid IS NULL OR e.class_id = $3)
                  AND ($4::text IS NULL OR e.status = $4)
                  AND (p.search_name LIKE ALL($5::text[]) OR lower(s.matricule) LIKE $6::text
                       OR lower(e.number) LIKE $6::text)
                  AND ($7::uuid IS NULL OR (s.status <> 'archived' AND NOT EXISTS (
                       SELECT 1 FROM enrollments v
                       WHERE v.tenant_id = e.tenant_id AND v.student_id = e.student_id
                         AND v.academic_year_id = $7 AND v.status = 'active')))
                  AND ($8 OR e.student_id = ANY($9) OR e.class_id = ANY($10))"
            )
        };
    }
    macro_rules! lier {
        ($requete:expr) => {
            $requete
                .bind(acteur.tenant_id())
                .bind(annee)
                .bind(classe)
                .bind(&statut)
                .bind(&motifs)
                .bind(&numero)
                .bind(cible)
                .bind(perimetre.complet)
                .bind(&perimetre.eleves)
                .bind(&perimetre.classes)
        };
    }
    let total: i64 = lier!(sqlx::query_scalar(concat!("SELECT count(*)", filtre!())))
        .fetch_one(&mut *op)
        .await?;
    let lignes: Vec<Ligne> = lier!(sqlx::query_as(concat!(
        selection!(),
        filtre!(),
        " ORDER BY p.search_name, e.enrollment_date DESC, e.id LIMIT $11 OFFSET $12"
    )))
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = lignes
        .iter()
        .map(|ligne| ligne.json_avec_eleve(perimetre.complet))
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

/// Verrouille une inscription visible de l'acteur ; sinon `404`.
pub async fn verrouiller(
    op: &mut Operation<'_>,
    permission: &str,
    id: Uuid,
) -> Result<Ligne, ErreurApi> {
    let absente = || ErreurApi::introuvable("Inscription introuvable.");
    let tenant = op.acteur.tenant_id();
    let ligne: Ligne = sqlx::query_as(concat!(
        selection!(),
        depuis_inscriptions!(),
        " AND e.id = $2 FOR UPDATE OF e"
    ))
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(absente)?;
    if op
        .perimetre(permission)
        .await?
        .couvre_classe(ligne.class_id)
    {
        Ok(ligne)
    } else {
        Err(absente())
    }
}

pub async fn lire_une(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let ligne: Ligne = sqlx::query_as(concat!(
        selection!(),
        depuis_inscriptions!(),
        " AND e.id = $2"
    ))
    .bind(op.acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut **op)
    .await?;
    Ok(ligne.json_avec_eleve(true))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct InscriptionSaisie {
    student_id: Option<String>,
    class_id: Option<String>,
    enrollment_date: Option<String>,
    confirm_capacity: bool,
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<InscriptionSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "enrollment.create").await?;
    let mut controle = Controle::default();
    let eleve = exiger_id(
        &mut controle,
        "student_id",
        saisie.student_id.as_deref(),
        "Choisissez l'élève.",
    );
    let classe = exiger_id(
        &mut controle,
        "class_id",
        saisie.class_id.as_deref(),
        "Choisissez la classe.",
    );
    let date = controle.date_passee("enrollment_date", saisie.enrollment_date.as_deref());
    controle.terminer()?;
    let perimetre = op.perimetre("enrollment.create").await?;
    let classe = verrouiller_classe(&mut op, classe, &perimetre).await?;
    verifier_eleve(&mut op, eleve, &perimetre).await?;
    classe
        .controler_places(&mut op, 1, saisie.confirm_capacity)
        .await?;
    let id = inscrire(&mut op, eleve, &classe, date).await?;
    let corps = lire_une(&mut op, id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// L'élève existe, n'est pas archivé et reste dans le périmètre de l'acteur.
pub async fn verifier_eleve(
    op: &mut Operation<'_>,
    eleve: Uuid,
    perimetre: &Perimetre,
) -> Result<(), ErreurApi> {
    let absent = || ErreurApi::introuvable("Élève introuvable.");
    let tenant = op.acteur.tenant_id();
    let statut: String = sqlx::query_scalar(
        "SELECT status FROM students WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant)
    .bind(eleve)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(absent)?;
    if !perimetre.complet && !perimetre.couvre_eleve(&mut *op, tenant, eleve).await? {
        return Err(absent());
    }
    exiger_non_archive(&statut)
}
#[derive(FromRow)]
struct Frais {
    id: Uuid,
    code: String,
    name: String,
    fee_type: String,
    amount_minor: i64,
    currency: String,
    mandatory: bool,
}

/// Frais de la grille applicables à l'inscription (US-07-02) : lecture seule,
/// la facturation reste à la finance.
pub async fn frais_applicables(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "enrollment.read").await?;
    op.exiger("fee.read")?;
    let eleve: Uuid =
        sqlx::query_scalar("SELECT student_id FROM enrollments WHERE tenant_id = $1 AND id = $2")
            .bind(acteur.tenant_id())
            .bind(id)
            .fetch_optional(&mut *op)
            .await?
            .ok_or_else(|| ErreurApi::introuvable("Inscription introuvable."))?;
    exiger_visible(&mut op, "enrollment.read", eleve).await?;
    let frais: Vec<Frais> = sqlx::query_as(
        "SELECT f.id, f.code, f.name, f.fee_type, f.amount_minor, f.currency, f.mandatory
         FROM enrollments e
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN fees f ON f.tenant_id = e.tenant_id AND f.academic_year_id = e.academic_year_id
              AND f.active
         WHERE e.tenant_id = $1 AND e.id = $2
           AND (NOT EXISTS (SELECT 1 FROM fee_applicabilities a
                            WHERE a.tenant_id = f.tenant_id AND a.fee_id = f.id)
                OR EXISTS (SELECT 1 FROM fee_applicabilities a
                           WHERE a.tenant_id = f.tenant_id AND a.fee_id = f.id
                             AND (a.grade_id IS NULL OR a.grade_id = c.grade_id)
                             AND (a.section_id IS NULL OR a.section_id = c.section_id)
                             AND (a.student_category_id IS NULL
                                  OR a.student_category_id = s.category_id)
                             AND (a.campus_id IS NULL OR a.campus_id = c.campus_id)
                             AND (a.class_id IS NULL OR a.class_id = c.id)))
         ORDER BY f.mandatory DESC, f.name",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = frais
        .iter()
        .map(|f| {
            json!({
                "id": f.id, "code": f.code, "name": f.name, "fee_type": f.fee_type,
                "amount": { "amount_minor": f.amount_minor, "currency": f.currency },
                "mandatory": f.mandatory,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inscription(statut: &str, annee: &str) -> Value {
        json!({ "id": annee, "status": statut, "academic_year": { "status": annee } })
    }

    #[test]
    fn l_inscription_en_cours_est_celle_de_l_annee_active() {
        let liste = [
            inscription("active", "planned"),
            inscription("active", "active"),
            inscription("completed", "closed"),
        ];
        assert_eq!(en_cours(&liste)["id"], "active");
        assert_eq!(en_cours(&liste[..1])["id"], "planned");
        assert_eq!(en_cours(&liste[2..]), Value::Null);
    }
}
