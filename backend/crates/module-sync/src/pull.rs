//! `GET /sync/pull` : données du périmètre de l'enseignant modifiées depuis le
//! curseur, pour l'année active.
//!
//! **Ne rien perdre.** Une ligne porte l'heure de début de la transaction qui
//! l'écrit : une transaction encore ouverte peut donc valider plus tard une
//! ligne « ancienne ». On ne livre que jusqu'à l'horizon, antérieur au début de
//! toute transaction en cours ; ce qui est plus récent part au tirage suivant.
//!
//! **Périmètre.** Si l'accès à une classe ou à un cours est retiré, la réponse
//! porte `revoked: true` et aucun curseur : l'appareil purge ses données puis
//! repart de zéro. Si le périmètre s'étend, tout est relivré, sans purge.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Perimetre, Resultat};
use uuid::Uuid;

use crate::Modules;
use crate::curseur::{Curseur, FLUX, Position};

const LIGNES_PAR_PAGE: i64 = 500;
const LIGNES_MAX: i64 = 1000;

#[derive(Debug, Deserialize)]
pub struct Demande {
    pub cursor: Option<String>,
    /// Nombre total de lignes de la page, toutes natures confondues.
    pub page_size: Option<i64>,
}

/// Paramètres communs à tous les flux : `$1` établissement, `$2` année,
/// `$3`/`$4` classes, `$5`/`$6` cours notés, `$7`/`$8` classes appelées,
/// `$9`/`$10` position, `$11` horizon, `$12` limite.
struct Flux {
    nom: &'static str,
    sql: &'static str,
}

macro_rules! flux {
    ($nom:literal, $lignes:literal) => {
        Flux {
            nom: $nom,
            sql: concat!(
                "SELECT x.maj, x.id, x.corps FROM (",
                $lignes,
                ") x WHERE (x.maj, x.id) > ($9, $10) AND x.maj < $11
                 ORDER BY x.maj, x.id LIMIT $12"
            ),
        }
    };
}

/// Les données dont d'autres dépendent viennent d'abord : une classe précède
/// ses élèves, une évaluation précède ses notes.
const TOUS: [Flux; FLUX] = [
    flux!(
        "classes",
        "SELECT c.id,
                greatest(c.updated_at, max(cs.updated_at), max(m.updated_at)) AS maj,
                jsonb_build_object(
                    'id', c.id, 'display_name', c.display_name, 'status', c.status,
                    'courses', coalesce(jsonb_agg(jsonb_build_object(
                        'class_subject_id', cs.id,
                        'subject', jsonb_build_object('id', m.id, 'name', m.name))
                        ORDER BY m.name) FILTER (WHERE cs.active), '[]'::jsonb)) AS corps
         FROM classes c
         LEFT JOIN (class_subjects cs
                    JOIN subject_offerings o
                      ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
                    JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id)
           ON cs.tenant_id = c.tenant_id AND cs.class_id = c.id AND ($5 OR cs.id = ANY($6))
         WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND ($3 OR c.id = ANY($4))
         GROUP BY c.tenant_id, c.id"
    ),
    // Un élève sorti de la classe est livré une dernière fois, `active: false`.
    flux!(
        "students",
        "SELECT e.id, greatest(e.updated_at, s.updated_at, p.updated_at) AS maj,
                jsonb_build_object(
                    'enrollment_id', e.id, 'class_id', v.class_id,
                    'student', jsonb_build_object(
                        'id', s.id, 'matricule', s.matricule, 'display_name',
                        concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)),
                    'gender', p.gender,
                    'active', v.class_id = e.class_id AND e.status = 'active'
                              AND s.status = 'active') AS corps
         FROM enrollments e
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         JOIN LATERAL (
             SELECT h.class_id FROM enrollment_class_history h
             WHERE h.tenant_id = e.tenant_id AND h.enrollment_id = e.id
               AND ($3 OR h.class_id = ANY($4))
             ORDER BY h.class_id = e.class_id DESC, h.start_date DESC, h.created_at DESC
             LIMIT 1) v ON true
         WHERE e.tenant_id = $1 AND e.academic_year_id = $2 AND e.status <> 'draft'"
    ),
    flux!(
        "evaluations",
        "SELECT v.id, greatest(v.updated_at, q.updated_at, k.updated_at) AS maj,
                jsonb_build_object(
                    'id', v.id, 'title', v.title, 'class_subject_id', v.class_subject_id,
                    'class', jsonb_build_object('id', c.id, 'display_name', c.display_name),
                    'subject', jsonb_build_object('id', m.id, 'name', m.name),
                    'period', jsonb_build_object('id', q.id, 'name', q.name, 'status', q.status),
                    'category', jsonb_build_object('id', k.id, 'name', k.name, 'kind', k.kind),
                    'evaluation_date', v.evaluation_date, 'max_score', v.max_score::text,
                    'weight', v.weight::text, 'status', v.status, 'version', v.version,
                    'entered_count', (SELECT count(*) FROM marks n
                                       WHERE n.tenant_id = v.tenant_id AND n.evaluation_id = v.id
                                         AND (n.score IS NOT NULL OR n.is_absent)),
                    'student_count', (SELECT count(*) FROM enrollments e
                                       WHERE e.tenant_id = v.tenant_id AND e.class_id = c.id
                                         AND e.status = 'active')) AS corps
         FROM evaluations v
         JOIN class_subjects cs ON cs.tenant_id = v.tenant_id AND cs.id = v.class_subject_id
         JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
         JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         JOIN academic_periods q ON q.tenant_id = v.tenant_id AND q.id = v.period_id
         JOIN evaluation_categories k ON k.tenant_id = v.tenant_id AND k.id = v.category_id
         WHERE v.tenant_id = $1 AND v.academic_year_id = $2
           AND ($5 OR v.class_subject_id = ANY($6))"
    ),
    flux!(
        "sessions",
        "SELECT f.id, f.updated_at AS maj,
                jsonb_build_object(
                    'id', f.id, 'class_id', f.class_id, 'date', f.session_date,
                    'session_type', f.session_type, 'half_day', f.half_day,
                    'slot_id', f.time_slot_id, 'status', f.status, 'version', f.version) AS corps
         FROM attendance_sessions f
         WHERE f.tenant_id = $1 AND f.academic_year_id = $2 AND ($7 OR f.class_id = ANY($8))"
    ),
    flux!(
        "attendance",
        "SELECT r.id, r.updated_at AS maj,
                jsonb_build_object(
                    'session_id', f.id, 'class_id', f.class_id, 'date', f.session_date,
                    'session_type', f.session_type, 'half_day', f.half_day,
                    'slot_id', f.time_slot_id, 'enrollment_id', r.enrollment_id,
                    'status', r.status, 'minutes_late', r.minutes_late, 'note', r.note,
                    'version', r.version) AS corps
         FROM attendance_records r
         JOIN attendance_sessions f ON f.tenant_id = r.tenant_id AND f.id = r.session_id
         WHERE r.tenant_id = $1 AND f.academic_year_id = $2 AND ($7 OR f.class_id = ANY($8))"
    ),
    flux!(
        "marks",
        "SELECT n.id, n.updated_at AS maj,
                jsonb_build_object(
                    'mark_id', n.id, 'evaluation_id', n.evaluation_id,
                    'enrollment_id', n.enrollment_id, 'score', n.score::text,
                    'is_absent', n.is_absent, 'comment', n.comment, 'status', n.status,
                    'version', n.version) AS corps
         FROM marks n
         JOIN evaluations v ON v.tenant_id = n.tenant_id AND v.id = n.evaluation_id
         WHERE n.tenant_id = $1 AND v.academic_year_id = $2
           AND ($5 OR v.class_subject_id = ANY($6))"
    ),
    // Une évaluation supprimée ne laisse de trace que dans le journal d'audit. Une
    // trace qui ne dit pas son cours est livrée à tous : ce n'est qu'un identifiant.
    flux!(
        "deleted",
        "SELECT a.id, a.created_at AS maj,
                jsonb_build_object('type', 'evaluation', 'id', a.resource_id) AS corps
         FROM audit_events a
         WHERE a.tenant_id = $1 AND a.action = 'evaluation.deleted'
           AND a.resource_id IS NOT NULL
           AND ($5 OR coalesce((a.before_data->>'class_subject_id')::uuid = ANY($6), true))"
    ),
];
const SUPPRESSIONS: usize = FLUX - 1;

pub async fn livrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(demande): Query<Demande>,
) -> Resultat {
    let (tenant, compte) = (acteur.tenant_id(), acteur.user_id());
    let curseur = demande
        .cursor
        .as_deref()
        .filter(|texte| !texte.is_empty())
        .map(Curseur::lire)
        .transpose()?;
    let mut op = acteur.ouvrir_membre(&etat).await?;
    if !op.peut("attendance.read") && !op.peut("grade.read") {
        return if curseur.is_some() {
            Ok(revoque(false))
        } else {
            Err(ErreurApi::interdit())
        };
    }
    let annee: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, name FROM academic_years WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(tenant)
    .fetch_optional(&mut *op)
    .await?;
    let (annee, nom_annee) = annee.ok_or_else(|| {
        ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active.")
    })?;
    let portee = Portee::charger(&mut op, annee).await?;
    // À lire avant les flux : toute transaction plus ancienne que l'horizon est
    // alors terminée, donc visible.
    let horizon = horizon(&mut op).await?;
    let jetons = portee.jetons();

    let mut positions = [Position::DEBUT; FLUX];
    // Un premier tirage n'a rien à oublier.
    positions[SUPPRESSIONS] = Position::apres(horizon, Uuid::nil());
    if let Some(curseur) = curseur {
        let etranger = curseur.tenant != tenant || curseur.compte != compte;
        if etranger || curseur.portee.iter().any(|jeton| !portee.couvre(jeton)) {
            return Ok(revoque(!portee.est_vide()));
        }
        if jetons
            .iter()
            .all(|jeton| couvert_par(jeton, &curseur.portee))
        {
            positions = curseur.positions;
        } else {
            // Tout est relivré, mais l'appareil garde ce qu'il a : une
            // suppression passée doit encore lui parvenir.
            positions[SUPPRESSIONS] = curseur.positions[SUPPRESSIONS];
        }
    }

    let mut corps = json!({
        "year": { "id": annee, "name": nom_annee },
        "revoked": false,
    });
    let mut reste = demande
        .page_size
        .unwrap_or(LIGNES_PAR_PAGE)
        .clamp(1, LIGNES_MAX);
    let mut suite = false;
    for (flux, position) in TOUS.iter().zip(positions.iter_mut()) {
        let mut lignes = if suite {
            Vec::new()
        } else {
            tirer(&mut op, flux, annee, &portee, *position, horizon, reste + 1).await?
        };
        let place = usize::try_from(reste).unwrap_or_default();
        if lignes.len() > place {
            lignes.truncate(place);
            suite = true;
        }
        if let Some((maj, id, _)) = lignes.last() {
            *position = Position::apres(*maj, *id);
        }
        reste -= i64::try_from(lignes.len()).unwrap_or_default();
        corps[flux.nom] = lignes
            .into_iter()
            .map(|(maj, _, mut ligne)| {
                ligne["updated_at"] = json!(maj);
                ligne
            })
            .collect();
    }
    op.valider().await?;
    corps["cursor"] = json!(Curseur::nouveau(tenant, compte, jetons, positions).ecrire()?);
    corps["has_more"] = json!(suite);
    Ok(Json(corps).into_response())
}

/// L'accès a changé : l'appareil efface ce qu'il détient. `reprendre` lui dit
/// s'il reste des données à demander, sans curseur.
fn revoque(reprendre: bool) -> axum::response::Response {
    let mut corps = json!({ "cursor": null, "has_more": reprendre, "revoked": true });
    for flux in &TOUS {
        corps[flux.nom] = json!([]);
    }
    Json(corps).into_response()
}

async fn tirer(
    op: &mut Operation<'_>,
    flux: &Flux,
    annee: Uuid,
    portee: &Portee,
    position: Position,
    horizon: DateTime<Utc>,
    limite: i64,
) -> Result<Vec<(DateTime<Utc>, Uuid, Value)>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    Ok(sqlx::query_as(flux.sql)
        .bind(tenant)
        .bind(annee)
        .bind(portee.presences.complet || portee.notes.complet)
        .bind(&portee.classes)
        .bind(portee.notes.complet)
        .bind(&portee.notes.cours)
        .bind(portee.presences.complet)
        .bind(portee.presences.classes_visibles())
        .bind(position.instant())
        .bind(position.id())
        .bind(horizon)
        .bind(limite)
        .fetch_all(&mut **op)
        .await?)
}

/// Instant sous lequel plus aucune écriture ne peut apparaître : le début de la
/// plus ancienne transaction en cours, moins une seconde pour celles qui
/// s'ouvrent à l'instant même. Une transaction oubliée n'arrête pas la
/// synchronisation plus de cinq minutes, au-delà de tout délai de l'API.
async fn horizon(op: &mut Operation<'_>) -> Result<DateTime<Utc>, ErreurApi> {
    Ok(sqlx::query_scalar(
        "SELECT greatest(now() - interval '5 minutes',
                         least(now(), min(a.xact_start)) - interval '1 second')
         FROM pg_stat_activity a
         WHERE a.datname = current_database() AND a.pid <> pg_backend_pid()",
    )
    .fetch_one(&mut **op)
    .await?)
}

struct Portee {
    annee: Uuid,
    presences: Perimetre,
    notes: Perimetre,
    /// Classes concernées par l'appel ou par un cours noté.
    classes: Vec<Uuid>,
    /// Cours notés hors des classes visibles en entier, qui les couvrent déjà.
    cours_isoles: Vec<Uuid>,
}

impl Portee {
    async fn charger(op: &mut Operation<'_>, annee: Uuid) -> Result<Self, ErreurApi> {
        let tenant = op.acteur.tenant_id();
        let modules = Modules::charger(op).await?;
        // Un module fermé ne livre plus rien ; l'appareil purge ce qu'il avait.
        let presences = match modules.ouvert("attendance") {
            true => op.perimetre("attendance.read").await?,
            false => Perimetre::default(),
        };
        let notes = match modules.ouvert("assessment") {
            true => op.perimetre("grade.read").await?,
            false => Perimetre::default(),
        };
        let isoles: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, class_id FROM class_subjects
             WHERE tenant_id = $1 AND id = ANY($2) AND NOT class_id = ANY($3)",
        )
        .bind(tenant)
        .bind(&notes.cours)
        .bind(&notes.classes)
        .fetch_all(&mut **op)
        .await?;
        let mut classes: BTreeSet<Uuid> = presences.classes_visibles().into_iter().collect();
        classes.extend(&notes.classes);
        classes.extend(isoles.iter().map(|(_, classe)| *classe));
        Ok(Self {
            annee,
            presences,
            notes,
            classes: classes.into_iter().collect(),
            cours_isoles: isoles.into_iter().map(|(cours, _)| cours).collect(),
        })
    }

    fn est_vide(&self) -> bool {
        !self.presences.complet && !self.notes.complet && self.classes.is_empty()
    }

    /// Empreinte du périmètre : année (`y`), classes appelées (`a`), classes
    /// notées en entier (`g`) et cours notés isolés (`k`). Les huit derniers
    /// chiffres d'un identifiant suffisent à repérer un changement.
    fn jetons(&self) -> Vec<String> {
        let mut jetons = BTreeSet::from([jeton('y', self.annee)]);
        if self.presences.complet {
            jetons.insert("a*".to_string());
        } else {
            jetons.extend(
                self.presences
                    .classes_visibles()
                    .into_iter()
                    .map(|id| jeton('a', id)),
            );
        }
        if self.notes.complet {
            jetons.insert("g*".to_string());
        } else {
            jetons.extend(self.notes.classes.iter().map(|id| jeton('g', *id)));
            jetons.extend(self.cours_isoles.iter().map(|id| jeton('k', *id)));
        }
        jetons.into_iter().collect()
    }

    /// Ce qui avait été livré sous ce jeton est-il encore accessible ?
    fn couvre(&self, ancien: &str) -> bool {
        let parmi = |genre, ids: &[Uuid]| ids.iter().any(|id| jeton(genre, *id) == ancien);
        match ancien.chars().next() {
            Some('y') => jeton('y', self.annee) == ancien,
            Some('a') => self.presences.complet || parmi('a', &self.presences.classes_visibles()),
            Some('g') => self.notes.complet || parmi('g', &self.notes.classes),
            Some('k') => self.notes.complet || parmi('k', &self.notes.cours),
            _ => false,
        }
    }
}

fn jeton(genre: char, id: Uuid) -> String {
    let chiffres = id.simple().to_string();
    format!("{genre}{}", &chiffres[24..])
}

/// Un accès complet couvrait déjà chaque classe et chaque cours.
fn couvert_par(jeton: &str, anciens: &[String]) -> bool {
    let complet = match jeton.chars().next() {
        Some('a') => "a*",
        Some('g' | 'k') => "g*",
        _ => "",
    };
    anciens
        .iter()
        .any(|ancien| ancien == jeton || ancien == complet)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn enseignant(classes: &[u128], cours: &[u128]) -> Portee {
        Portee {
            annee: id(1),
            presences: Perimetre {
                classes_enseignees: classes.iter().map(|n| id(*n)).collect(),
                ..Perimetre::default()
            },
            notes: Perimetre {
                cours: cours.iter().map(|n| id(*n)).collect(),
                ..Perimetre::default()
            },
            classes: classes.iter().map(|n| id(*n)).collect(),
            cours_isoles: cours.iter().map(|n| id(*n)).collect(),
        }
    }

    fn revoque(avant: &Portee, apres: &Portee) -> bool {
        avant.jetons().iter().any(|jeton| !apres.couvre(jeton))
    }

    fn etendu(avant: &Portee, apres: &Portee) -> bool {
        let anciens = avant.jetons();
        !apres
            .jetons()
            .iter()
            .all(|jeton| couvert_par(jeton, &anciens))
    }

    #[test]
    fn un_retrait_est_une_revocation_et_un_ajout_une_extension() {
        let depart = enseignant(&[10, 11], &[20, 21]);
        assert!(!revoque(&depart, &depart) && !etendu(&depart, &depart));
        let sans_cours = enseignant(&[10, 11], &[20]);
        assert!(revoque(&depart, &sans_cours) && !etendu(&depart, &sans_cours));
        let avec_classe = enseignant(&[10, 11, 12], &[20, 21]);
        assert!(!revoque(&depart, &avec_classe) && etendu(&depart, &avec_classe));
    }

    #[test]
    fn un_changement_d_annee_revoque_les_donnees_de_l_ancienne() {
        let depart = enseignant(&[10], &[20]);
        let suivante = Portee {
            annee: id(2),
            ..enseignant(&[10], &[20])
        };
        assert!(revoque(&depart, &suivante));
    }

    #[test]
    fn un_acces_complet_couvre_tout_puis_se_restreint() {
        let complet = Portee {
            annee: id(1),
            presences: Perimetre::tout(),
            notes: Perimetre::tout(),
            classes: Vec::new(),
            cours_isoles: Vec::new(),
        };
        let restreint = enseignant(&[10], &[20]);
        assert!(!revoque(&restreint, &complet) && etendu(&restreint, &complet));
        assert!(revoque(&complet, &restreint));
    }

    #[test]
    fn devenir_titulaire_etend_l_acces_sans_revocation() {
        let depart = enseignant(&[10], &[20]);
        let mut titulaire = enseignant(&[10], &[20, 21, 22]);
        titulaire.notes.classes = vec![id(10)];
        titulaire.cours_isoles.clear();
        assert!(!revoque(&depart, &titulaire) && etendu(&depart, &titulaire));
    }
}
