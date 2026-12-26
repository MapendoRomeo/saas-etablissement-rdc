//! Ce qu'il y a à appeler un jour donné : les classes, puis leurs cours
//! (US-10-01, FR-ATT-001).

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::{NaiveDate, NaiveTime};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::perimetre::service;
use socle::{Acteur, AppState, ErreurApi, Operation, Perimetre, Resultat};
use uuid::Uuid;

use crate::feuilles::{ResumeFeuille, sql_resumes};
use crate::regles::{DroitDAppel, TypeSeance, aujourd_hui, heure, sql_effectif};

#[derive(Debug, Deserialize)]
pub struct FiltreJournee {
    pub date: Option<NaiveDate>,
}

/// Jour demandé, et classes de l'année active que l'acteur y voit.
struct Jour {
    date: NaiveDate,
    aujourd_hui: NaiveDate,
    dans_l_annee: bool,
    /// Identifiants et noms, par ordre alphabétique.
    ids: Vec<Uuid>,
    noms: Vec<String>,
    effectifs: BTreeMap<Uuid, i64>,
    droit: DroitDAppel,
}

impl Jour {
    async fn charger(
        op: &mut Operation<'_>,
        lecture: &Perimetre,
        date: Option<NaiveDate>,
    ) -> Result<Self, ErreurApi> {
        let tenant = op.acteur.tenant_id();
        let aujourd_hui = aujourd_hui(op).await?;
        let date = date.unwrap_or(aujourd_hui);
        let droit = DroitDAppel::charger(op, "attendance.create", date).await?;
        let (annee, debut, fin): (Uuid, NaiveDate, NaiveDate) = sqlx::query_as(
            "SELECT id, start_date, end_date FROM academic_years
             WHERE tenant_id = $1 AND status = 'active'",
        )
        .bind(tenant)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| {
            ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active.")
        })?;
        let (ids, noms): (Vec<Uuid>, Vec<String>) = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, display_name FROM classes
             WHERE tenant_id = $1 AND academic_year_id = $2 AND status <> 'archived'
               AND ($3 OR id = ANY($4))
             ORDER BY display_name",
        )
        .bind(tenant)
        .bind(annee)
        .bind(lecture.complet)
        .bind(lecture.classes_visibles())
        .fetch_all(&mut **op)
        .await?
        .into_iter()
        .unzip();
        let effectifs = sqlx::query_as::<_, (Uuid, i64)>(concat!(
            "WITH ",
            sql_effectif!(),
            " SELECT class_id, count(*) FROM effectif GROUP BY class_id"
        ))
        .bind(tenant)
        .bind(date)
        .bind(&ids)
        .fetch_all(&mut **op)
        .await?
        .into_iter()
        .collect();
        Ok(Self {
            date,
            aujourd_hui,
            dans_l_annee: (debut..=fin).contains(&date),
            ids,
            noms,
            effectifs,
            droit,
        })
    }

    fn classes(&self) -> impl Iterator<Item = (Uuid, &str)> {
        self.ids
            .iter()
            .copied()
            .zip(self.noms.iter().map(String::as_str))
    }

    fn effectif(&self, classe: Uuid) -> i64 {
        self.effectifs.get(&classe).copied().unwrap_or(0)
    }

    /// L'acteur fait cet appel, et le jour est venu.
    fn saisissable(&self, classe: Uuid, seance: TypeSeance, cours: Option<Uuid>) -> bool {
        self.date <= self.aujourd_hui && self.droit.permet(classe, seance.code(), cours)
    }
}

/// `GET /attendance/today` : classes à appeler et état de leur appel.
pub async fn classes(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreJournee>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "attendance.read").await?;
    let lecture = op.perimetre("attendance.read").await?;
    let jour = Jour::charger(&mut op, &lecture, filtre.date).await?;
    let resumes: Vec<ResumeFeuille> = sqlx::query_as(sql_resumes!(
        "WHERE f.tenant_id = $1 AND f.session_date = $2 AND f.class_id = ANY($3)
         ORDER BY f.session_type, t.start_time, f.half_day DESC"
    ))
    .bind(acteur.tenant_id())
    .bind(jour.date)
    .bind(&jour.ids)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    let classes: Vec<Value> = jour
        .classes()
        .map(|(id, nom)| {
            let feuilles: Vec<&ResumeFeuille> = resumes
                .iter()
                .filter(|resume| resume.class_id == id)
                .collect();
            let quotidienne = feuilles
                .iter()
                .find(|resume| resume.session_type == "daily");
            json!({
                "class": { "id": id, "display_name": nom },
                "student_count": jour.effectif(id),
                "can_record": jour.saisissable(id, TypeSeance::Daily, None),
                "session": quotidienne.map(|resume| resume.json()),
                "sessions": feuilles.iter().map(|resume| resume.json()).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(
        Json(json!({ "date": jour.date, "today": jour.aujourd_hui, "classes": classes }))
            .into_response(),
    )
}

/// Cours planifié ce jour-là.
#[derive(sqlx::FromRow)]
struct Seance {
    class_id: Uuid,
    class_subject_id: Uuid,
    slot_id: Uuid,
    slot_label: String,
    start_time: NaiveTime,
    end_time: NaiveTime,
    subject_id: Uuid,
    subject_name: String,
    teacher_id: Uuid,
    teacher_name: String,
    /// Personne que cet enseignant remplace ce jour-là.
    replaced_id: Option<Uuid>,
    replaced_name: Option<String>,
    mine: bool,
    room_id: Option<Uuid>,
    room_name: Option<String>,
}

impl Seance {
    /// La feuille de ce cours : ouverte à son créneau, ou à la même heure avant
    /// que l'horaire de l'école ne soit décalé.
    fn a_pour_feuille(&self, feuille: &ResumeFeuille) -> bool {
        let meme_cours = feuille.class_subject_id == Some(self.class_subject_id);
        let meme_moment = match (feuille.start_time, feuille.end_time) {
            (Some(debut), Some(fin)) => debut < self.end_time && self.start_time < fin,
            _ => false,
        };
        feuille.class_id == self.class_id
            && if feuille.time_slot_id == Some(self.slot_id) {
                meme_cours || feuille.class_subject_id.is_none()
            } else {
                meme_cours && meme_moment
            }
    }
}

/// `GET /attendance/lessons` : cours du jour, dans l'ordre des heures, et état de
/// leur appel. Une feuille dont le cours a changé de place depuis garde sa ligne.
pub async fn cours(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreJournee>,
) -> Resultat {
    let (tenant, compte) = (acteur.tenant_id(), acteur.user_id());
    let mut op = acteur.ouvrir(&etat, "attendance.read").await?;
    let lecture = op.perimetre("attendance.read").await?;
    let jour = Jour::charger(&mut op, &lecture, filtre.date).await?;
    // Hors de l'année, `emplois_en_vigueur` montre la grille à venir ou la
    // dernière : personne n'a cours pour autant.
    let (emplois, planifiees): (Vec<Uuid>, Vec<Uuid>) = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT t.id, t.class_id FROM timetables t
         WHERE $4 AND t.tenant_id = $1 AND t.class_id = ANY($3)
           AND t.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $2))",
    )
    .bind(tenant)
    .bind(jour.date)
    .bind(&jour.ids)
    .bind(jour.dans_l_annee)
    .fetch_all(&mut *op)
    .await?
    .into_iter()
    .unzip();
    // L'enseignant est celui qui tient le cours ce jour-là, comme à son accueil :
    // l'affectation peut avoir changé depuis la publication, et un remplaçant passe
    // avant elle.
    let seances: Vec<Seance> = sqlx::query_as(
        "WITH seances AS MATERIALIZED (
             SELECT v.classe, e.class_subject_id, e.room_id, s.id AS slot_id, s.label,
                    s.start_time, s.end_time, r.replaced_id,
                    coalesce(r.substitute_id, a.teacher_id, e.teacher_id) AS teacher_id
             FROM unnest($2::uuid[], $3::uuid[]) AS v(emploi, classe)
             JOIN timetable_entries e ON e.tenant_id = $1 AND e.timetable_id = v.emploi
             JOIN time_slots s ON s.tenant_id = $1 AND s.id = e.time_slot_id
                  AND s.day_of_week = extract(isodow FROM $4::date)
             LEFT JOIN cours_affectes($1, $4) a ON a.class_subject_id = e.class_subject_id
             LEFT JOIN remplacements_en_vigueur($1, $4) r
               ON r.class_subject_id = e.class_subject_id
         )
         SELECT x.classe AS class_id, x.class_subject_id, x.slot_id, x.label AS slot_label,
                x.start_time, x.end_time, m.id AS subject_id, m.name AS subject_name,
                x.teacher_id,
                concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
                    AS teacher_name,
                x.replaced_id,
                (SELECT concat_ws(' ', rp.last_name, nullif(rp.middle_name, ''), rp.first_name)
                   FROM teachers rt
                   JOIN persons rp ON rp.tenant_id = rt.tenant_id AND rp.id = rt.person_id
                  WHERE rt.tenant_id = $1 AND rt.id = x.replaced_id) AS replaced_name,
                coalesce(p.user_id = $5, false) AS mine, r.id AS room_id, r.name AS room_name
         FROM seances x
         JOIN class_subjects cs ON cs.tenant_id = $1 AND cs.id = x.class_subject_id
         JOIN subject_offerings o ON o.tenant_id = $1 AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = $1 AND m.id = o.subject_id
         JOIN teachers t ON t.tenant_id = $1 AND t.id = x.teacher_id
         JOIN persons p ON p.tenant_id = $1 AND p.id = t.person_id
         LEFT JOIN rooms r ON r.tenant_id = $1 AND r.id = x.room_id",
    )
    .bind(tenant)
    .bind(&emplois)
    .bind(&planifiees)
    .bind(jour.date)
    .bind(compte)
    .fetch_all(&mut *op)
    .await?;
    let enseignes = service(&mut op, tenant, compte, Some(jour.date))
        .await?
        .cours;
    let mut feuilles: Vec<ResumeFeuille> = sqlx::query_as(sql_resumes!(
        "WHERE f.tenant_id = $1 AND f.session_date = $2 AND f.class_id = ANY($3)
           AND f.session_type = 'course'"
    ))
    .bind(tenant)
    .bind(jour.date)
    .bind(&jour.ids)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    let mut lignes: Vec<(NaiveTime, usize, Value)> = Vec::new();
    let mut ajouter = |classe: Uuid, cours: Option<Uuid>, debut: NaiveTime, precisions: Value| {
        let Some(rang) = jour.ids.iter().position(|id| *id == classe) else {
            return;
        };
        let mut ligne = json!({
            "class": { "id": classe, "display_name": jour.noms[rang] },
            "student_count": jour.effectif(classe),
            "can_record": jour.saisissable(classe, TypeSeance::Course, cours),
        });
        if let (Some(ligne), Value::Object(precisions)) = (ligne.as_object_mut(), precisions) {
            ligne.extend(precisions);
        }
        lignes.push((debut, rang, ligne));
    };
    for seance in seances {
        let rang = feuilles
            .iter()
            .position(|feuille| seance.a_pour_feuille(feuille));
        // Une classe n'a qu'une feuille par créneau : si une autre matière y a
        // été appelée, c'est elle qui a eu lieu.
        let pris = feuilles.iter().any(|feuille| {
            feuille.class_id == seance.class_id && feuille.time_slot_id == Some(seance.slot_id)
        });
        if rang.is_none() && pris {
            continue;
        }
        let feuille = rang.map(|rang| feuilles.swap_remove(rang));
        ajouter(
            seance.class_id,
            // Une feuille ouverte garde le cours de son ouverture, même inconnu.
            feuille
                .as_ref()
                .map_or(Some(seance.class_subject_id), |f| f.class_subject_id),
            seance.start_time,
            json!({
                "slot": {
                    "id": seance.slot_id, "label": seance.slot_label,
                    "start_time": heure(seance.start_time), "end_time": heure(seance.end_time),
                },
                "subject": { "id": seance.subject_id, "name": seance.subject_name },
                // La mention est dans le nom : les téléphones déjà installés l'affichent.
                "teacher": {
                    "id": seance.teacher_id,
                    "display_name": if seance.replaced_id.is_some() {
                        format!("{} (remplacement)", seance.teacher_name)
                    } else {
                        seance.teacher_name
                    },
                },
                "replaces": seance.replaced_id.map(|id| json!({
                    "id": id, "display_name": seance.replaced_name,
                })),
                "room": seance.room_id.map(|id| json!({ "id": id, "name": seance.room_name })),
                "mine": seance.mine,
                "session": feuille.map(|feuille| feuille.json()),
            }),
        );
    }
    for feuille in feuilles {
        let (Some(debut), Some(fin)) = (feuille.start_time, feuille.end_time) else {
            continue;
        };
        ajouter(
            feuille.class_id,
            feuille.class_subject_id,
            debut,
            json!({
                "slot": {
                    "id": feuille.time_slot_id, "label": feuille.slot_label,
                    "start_time": heure(debut), "end_time": heure(fin),
                },
                "subject": feuille
                    .subject_id
                    .map(|id| json!({ "id": id, "name": feuille.subject_name })),
                "teacher": null,
                "room": null,
                // Son enseignant la retrouve parmi ses cours, qui que ce soit l'ait ouverte.
                "mine": feuille
                    .class_subject_id
                    .is_some_and(|cours| enseignes.contains(&cours)),
                "session": feuille.json(),
            }),
        );
    }
    lignes.sort_by_key(|(debut, rang, _)| (*debut, *rang));
    let sans_emploi: Vec<Value> = jour
        .classes()
        .filter(|(id, _)| jour.dans_l_annee && !planifiees.contains(id))
        .map(|(id, nom)| json!({ "id": id, "display_name": nom }))
        .collect();
    Ok(Json(json!({
        "date": jour.date,
        "today": jour.aujourd_hui,
        "items": lignes.into_iter().map(|(.., ligne)| ligne).collect::<Vec<_>>(),
        "classes_without_timetable": sans_emploi,
    }))
    .into_response())
}
