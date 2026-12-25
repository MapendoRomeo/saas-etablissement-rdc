//! Salles de cours (US-09-01).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};

use crate::commun::{CADRE, ELABORATION, LECTURE};

const TYPES: [&str; 7] = [
    "classroom",
    "laboratory",
    "computer",
    "workshop",
    "sports",
    "library",
    "other",
];

#[derive(Debug, Clone, sqlx::FromRow)]
struct Salle {
    id: Uuid,
    code: String,
    name: String,
    campus_id: Option<Uuid>,
    campus_name: Option<String>,
    capacity: Option<i32>,
    room_type: String,
    active: bool,
    version: i64,
    /// Séances de la semaine dans cette salle, d'après les emplois du temps en
    /// vigueur de l'année active.
    planned_sessions: i64,
}

impl Salle {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "code": self.code,
            "name": self.name,
            "campus": self.campus_id.map(|id| json!({ "id": id, "name": self.campus_name })),
            "capacity": self.capacity,
            "room_type": self.room_type,
            "active": self.active,
            "planned_sessions": self.planned_sessions,
            "version": self.version,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct Filtre {
    active: Option<bool>,
}

async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
    active: Option<bool>,
) -> Result<Vec<Salle>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut salles: Vec<Salle> = sqlx::query_as(
        "SELECT r.id, r.code, r.name, r.campus_id, c.name AS campus_name, r.capacity, r.room_type,
                r.active, r.version, coalesce(u.seances, 0) AS planned_sessions
         FROM rooms r
         LEFT JOIN campuses c ON c.tenant_id = r.tenant_id AND c.id = r.campus_id
         LEFT JOIN (
             SELECT e.room_id, count(*) AS seances
             FROM timetable_entries e
             JOIN timetables t ON t.tenant_id = e.tenant_id AND t.id = e.timetable_id
             JOIN academic_years y ON y.tenant_id = t.tenant_id AND y.id = t.academic_year_id
             WHERE e.tenant_id = $1 AND e.room_id IS NOT NULL
               AND y.status = 'active'
               AND t.id IN (SELECT v.timetable_id
                            FROM tenant_courant() k,
                                 emplois_en_vigueur($1, (now() AT TIME ZONE k.timezone)::date) v)
             GROUP BY e.room_id) u ON u.room_id = r.id
         WHERE r.tenant_id = $1 AND ($2::uuid IS NULL OR r.id = $2)
           AND ($3::boolean IS NULL OR r.active = $3)
         ORDER BY r.code",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(active)
    .fetch_all(&mut **op)
    .await?;
    salles.sort_by_cached_key(|salle| {
        (
            salle.campus_name.as_deref().map(normaliser),
            normaliser(&salle.name),
        )
    });
    Ok(salles)
}

async fn charger_une(op: &mut Operation<'_>, id: Uuid) -> Result<Salle, ErreurApi> {
    charger(op, Some(id), None)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Salle introuvable."))
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<Filtre>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &[LECTURE, ELABORATION, CADRE])
        .await?;
    let salles = charger(&mut op, None, filtre.active).await?;
    let campus: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, name FROM campuses WHERE tenant_id = $1 AND active
         ORDER BY is_main DESC, name",
    )
    .bind(acteur.tenant_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({
        "items": salles.iter().map(Salle::json).collect::<Vec<_>>(),
        // Sites proposés à la création, sans exiger l'accès aux paramètres.
        "campuses": campus
            .iter()
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect::<Vec<_>>(),
    }))
    .into_response())
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    code: String,
    name: String,
    campus_id: Option<Uuid>,
    capacity: Option<i32>,
    #[serde(default = "type_par_defaut")]
    room_type: String,
    #[serde(default = "active_par_defaut")]
    active: bool,
}

#[derive(Debug, Deserialize)]
pub struct Modification {
    #[serde(flatten)]
    salle: Saisie,
    version: i64,
}

fn type_par_defaut() -> String {
    "classroom".to_string()
}

const fn active_par_defaut() -> bool {
    true
}

impl Saisie {
    async fn controler(mut self, op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        self.code = self.code.trim().to_uppercase();
        self.name = self.name.trim().to_string();
        let mut details = Vec::new();
        if !(1..=20).contains(&self.code.chars().count()) {
            details.push("code : indiquez un code de 1 à 20 caractères.".to_string());
        }
        if !(1..=100).contains(&self.name.chars().count()) {
            details.push("name : indiquez un nom de 1 à 100 caractères.".to_string());
        }
        if self
            .capacity
            .is_some_and(|places| !(1..=2000).contains(&places))
        {
            details.push("capacity : la capacité va de 1 à 2000 places.".to_string());
        }
        if !TYPES.contains(&self.room_type.as_str()) {
            details.push("room_type : ce type de salle n'existe pas.".to_string());
        }
        if let Some(campus) = self.campus_id {
            let tenant_id = op.acteur.tenant_id();
            let connu: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM campuses WHERE tenant_id = $1 AND id = $2)",
            )
            .bind(tenant_id)
            .bind(campus)
            .fetch_one(&mut **op)
            .await?;
            if !connu {
                details.push("campus_id : ce site n'existe pas.".to_string());
            }
        }
        if details.is_empty() {
            Ok(self)
        } else {
            Err(ErreurApi::validation(details))
        }
    }
}

fn code_deja_pris(erreur: sqlx::Error) -> ErreurApi {
    ErreurApi::contrainte(
        erreur,
        &[(
            "rooms_code_unique",
            "ROOM_CODE_TAKEN",
            "Une salle de ce site porte déjà ce code.",
        )],
    )
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    let saisie = saisie.controler(&mut op).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO rooms (id, tenant_id, campus_id, code, name, capacity, room_type, active)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(saisie.campus_id)
    .bind(&saisie.code)
    .bind(&saisie.name)
    .bind(saisie.capacity)
    .bind(&saisie.room_type)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(code_deja_pris)?;
    let salle = charger_une(&mut op, id).await?.json();
    op.auditer("room.saved", "room", Some(id), None, Some(&salle))
        .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(salle)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(modification): Corps<Modification>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    let avant = charger_une(&mut op, id).await?.json();
    let saisie = modification.salle.controler(&mut op).await?;
    let ecrites = sqlx::query(
        "UPDATE rooms SET campus_id = $3, code = $4, name = $5, capacity = $6, room_type = $7,
                active = $8, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2 AND version = $9",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.campus_id)
    .bind(&saisie.code)
    .bind(&saisie.name)
    .bind(saisie.capacity)
    .bind(&saisie.room_type)
    .bind(saisie.active)
    .bind(modification.version)
    .execute(&mut *op)
    .await
    .map_err(code_deja_pris)?
    .rows_affected();
    if ecrites == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let apres = charger_une(&mut op, id).await?.json();
    op.auditer("room.saved", "room", Some(id), Some(&avant), Some(&apres))
        .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
