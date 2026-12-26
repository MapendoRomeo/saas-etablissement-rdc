//! Relances (US-13-11, UX-FIN-10) : l'école écrit aux parents d'une facture en
//! retard, une fois par semaine au plus, et garde la trace de chaque envoi.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_des_tuteurs};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Auteurs, annee, aujourdhui, nom_personne};
use crate::retards::{Echeance, message};

/// Au-delà, l'école relance classe par classe.
const ELEVES_MAX: usize = 200;
const DELAI_JOURS: i64 = 7;

#[derive(Debug, sqlx::FromRow)]
struct Relance {
    id: Uuid,
    sent_at: DateTime<Utc>,
    sent_by: Uuid,
    recipients: i32,
}

/// Relances d'une facture, de la plus récente à la plus ancienne. Réservé à
/// l'école : une famille les a déjà reçues.
pub async fn de_la_facture(op: &mut Operation<'_>, facture: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let relances: Vec<Relance> = sqlx::query_as(
        "SELECT id, sent_at, sent_by, recipients FROM invoice_reminders
         WHERE tenant_id = $1 AND invoice_id = $2 ORDER BY sent_at DESC, id DESC",
    )
    .bind(tenant_id)
    .bind(facture)
    .fetch_all(&mut **op)
    .await?;
    let auteurs = Auteurs::charger(op, relances.iter().map(|r| Some(r.sent_by))).await?;
    Ok(relances
        .iter()
        .map(|relance| {
            json!({
                "id": relance.id, "sent_at": relance.sent_at,
                "sent_by": auteurs.json(Some(relance.sent_by)), "recipients": relance.recipients,
            })
        })
        .collect())
}

#[derive(Debug, Deserialize)]
pub struct Demande {
    /// À défaut, l'année active. Ne sert qu'avec `student_ids`.
    year_id: Option<Uuid>,
    /// Toutes leurs factures en retard de l'année.
    #[serde(default)]
    student_ids: Vec<Uuid>,
    #[serde(default)]
    invoice_ids: Vec<Uuid>,
}

#[derive(Debug, sqlx::FromRow)]
struct EnRetard {
    id: Uuid,
    number: String,
    student_id: Uuid,
    eleve: String,
    retard: i64,
    plus_ancienne: Option<NaiveDate>,
    /// Jour, dans le fuseau de l'école, où une nouvelle relance redevient possible.
    possible_le: Option<NaiveDate>,
}

/// Pourquoi une facture n'est pas relancée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Obstacle {
    Reglee,
    Recente,
    SansCompte,
}

impl Obstacle {
    const fn code(self) -> &'static str {
        match self {
            Self::Reglee => "not_overdue",
            Self::Recente => "too_soon",
            Self::SansCompte => "no_account",
        }
    }

    /// Une facture relancée seule : la personne doit savoir pourquoi rien ne part.
    fn refus(self, facture: &EnRetard) -> ErreurApi {
        match self {
            Self::Reglee => ErreurApi::conflit(
                "INVOICE_NOT_OVERDUE",
                "Aucune échéance de cette facture n'est dépassée : il n'y a rien à relancer.",
            ),
            Self::Recente => ErreurApi::conflit(
                "REMINDER_TOO_SOON",
                format!(
                    "Cette facture a déjà été relancée il y a moins de {DELAI_JOURS} jours. Une \
                     nouvelle relance sera possible le {}.",
                    facture
                        .possible_le
                        .map(|jour| jour.format("%d/%m/%Y").to_string())
                        .unwrap_or_default()
                ),
            ),
            Self::SansCompte => ErreurApi::conflit(
                "NO_FAMILY_ACCOUNT",
                "Aucun parent de cet élève n'a de compte dans l'application. Appelez la famille.",
            ),
        }
    }
}

/// Verrouille les factures demandées, puis relit leur retard et leur dernière
/// relance : deux personnes qui relancent ensemble n'écrivent qu'une fois.
async fn reserver(
    op: &mut Operation<'_>,
    demande: &Demande,
    annee_id: Option<Uuid>,
    jour: NaiveDate,
) -> Result<Vec<EnRetard>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let perimetre = op.perimetre("invoice.update").await?;
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i.id FROM invoices i
         JOIN enrollments e ON e.tenant_id = i.tenant_id AND e.id = i.enrollment_id
         WHERE i.tenant_id = $1 AND i.number IS NOT NULL AND ($2 OR e.class_id = ANY($3))
           AND (i.id = ANY($4)
                OR (i.student_id = ANY($5) AND i.academic_year_id = $6
                    AND i.status IN ('issued', 'partially_paid')))
         ORDER BY i.id FOR UPDATE OF i",
    )
    .bind(tenant_id)
    .bind(perimetre.complet)
    .bind(perimetre.classes_visibles())
    .bind(&demande.invoice_ids)
    .bind(&demande.student_ids)
    .bind(annee_id)
    .fetch_all(&mut **op)
    .await?;
    if demande.invoice_ids.iter().any(|id| !ids.contains(id)) {
        return Err(ErreurApi::introuvable("Facture introuvable."));
    }
    Ok(sqlx::query_as(concat!(
        "SELECT i.id, i.number, i.student_id, ",
        nom_personne!(),
        " AS eleve, coalesce(r.retard, 0)::bigint AS retard, r.plus_ancienne,
                ((m.derniere + make_interval(days => $4)) AT TIME ZONE t.timezone)::date
                    AS possible_le
         FROM invoices i
         CROSS JOIN tenant_courant() t
         JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         LEFT JOIN LATERAL (
             SELECT sum(x.amount_minor - x.paid_minor) AS retard, min(x.due_date) AS plus_ancienne
             FROM echeances_en_vigueur x
             WHERE i.status IN ('issued', 'partially_paid') AND x.tenant_id = i.tenant_id
               AND x.invoice_id = i.id AND x.paid_minor < x.amount_minor AND x.due_date < $3
         ) r ON true
         LEFT JOIN LATERAL (
             SELECT max(q.sent_at) AS derniere FROM invoice_reminders q
              WHERE q.tenant_id = i.tenant_id AND q.invoice_id = i.id) m ON true
         WHERE i.tenant_id = $1 AND i.id = ANY($2) ORDER BY p.search_name, i.number"
    ))
    .bind(tenant_id)
    .bind(&ids)
    .bind(jour)
    .bind(i32::try_from(DELAI_JOURS).unwrap_or(7))
    .fetch_all(&mut **op)
    .await?)
}

/// Comptes des tuteurs qui reçoivent encore un avis. Un accès suspendu ou retiré
/// n'en reçoit aucun : le compter ferait croire que la famille est prévenue.
async fn parents_joignables(
    op: &mut Operation<'_>,
    eleves: &[Uuid],
) -> Result<Vec<(Uuid, Uuid)>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut tuteurs = comptes_des_tuteurs(&mut *op, tenant_id, eleves).await?;
    let comptes: Vec<Uuid> = tuteurs.iter().map(|(compte, _)| *compte).collect();
    let actifs: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
        "SELECT user_id FROM tenant_memberships
         WHERE tenant_id = $1 AND status = 'active' AND user_id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(&comptes)
    .fetch_all(&mut **op)
    .await?
    .into_iter()
    .collect();
    tuteurs.retain(|(compte, _)| actifs.contains(compte));
    Ok(tuteurs)
}

/// `POST /finance/invoices/reminders` : une facture, ou les factures en retard
/// des élèves choisis. Un parent ne reçoit qu'un message, même pour une fratrie.
pub async fn relancer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(demande): Corps<Demande>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.update").await?;
    let (eleves, factures) = (demande.student_ids.len(), demande.invoice_ids.len());
    if (eleves == 0) == (factures == 0) {
        return Err(ErreurApi::validation(vec![
            "student_ids : choisissez des élèves, ou une facture.".into(),
        ]));
    }
    if eleves.max(factures) > ELEVES_MAX {
        // La confirmation à l'écran ne montre que le message.
        return Err(ErreurApi::regle(
            "SELECTION_TOO_LARGE",
            format!("Relancez {ELEVES_MAX} élèves au plus à la fois."),
        ));
    }
    let annee_id = if eleves > 0 {
        Some(annee(&mut op, demande.year_id).await?.id)
    } else {
        None
    };
    let jour = aujourdhui(&mut op).await?;
    let demandees = reserver(&mut op, &demande, annee_id, jour).await?;
    let concernes: Vec<Uuid> = demandees.iter().map(|facture| facture.student_id).collect();
    let mut comptes: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (compte, eleve) in parents_joignables(&mut op, &concernes).await? {
        comptes.entry(eleve).or_default().push(compte);
    }

    let mut retenues: Vec<(&EnRetard, &[Uuid])> = Vec::new();
    let mut ecartees: Vec<Value> = Vec::new();
    for facture in &demandees {
        let destinataires = comptes
            .get(&facture.student_id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let obstacle = if facture.retard == 0 {
            Some(Obstacle::Reglee)
        } else if facture.possible_le.is_some_and(|possible| possible > jour) {
            Some(Obstacle::Recente)
        } else if destinataires.is_empty() {
            Some(Obstacle::SansCompte)
        } else {
            None
        };
        match obstacle {
            Some(obstacle) if factures == 1 => return Err(obstacle.refus(facture)),
            Some(obstacle) => ecartees.push(json!({
                "invoice": { "id": facture.id, "number": facture.number },
                "student": { "id": facture.student_id, "display_name": facture.eleve },
                "reason": obstacle.code(),
            })),
            None => retenues.push((facture, destinataires)),
        }
    }

    let prevenus = ecrire(&mut op, &retenues).await?;
    op.valider().await?;
    let relances: BTreeSet<Uuid> = retenues.iter().map(|(f, _)| f.student_id).collect();
    Ok(Json(json!({
        "reminded_invoices": retenues.len(),
        "reminded_students": relances.len(),
        "accounts": prevenus,
        "skipped": ecartees,
    }))
    .into_response())
}

/// Garde la trace de chaque relance, puis dépose un avis par compte. Rend le
/// nombre de comptes prévenus.
async fn ecrire(
    op: &mut Operation<'_>,
    retenues: &[(&EnRetard, &[Uuid])],
) -> Result<usize, ErreurApi> {
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mut par_compte: BTreeMap<Uuid, Vec<Echeance>> = BTreeMap::new();
    for (facture, destinataires) in retenues {
        sqlx::query(
            "INSERT INTO invoice_reminders
                 (id, tenant_id, invoice_id, overdue_minor, recipients, sent_by)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(facture.id)
        .bind(facture.retard)
        .bind(i32::try_from(destinataires.len()).unwrap_or(i32::MAX))
        .bind(auteur)
        .execute(&mut **op)
        .await?;
        op.auditer(
            "invoice.reminded",
            "invoice",
            Some(facture.id),
            None,
            Some(&json!({
                "number": facture.number, "overdue_minor": facture.retard,
                "recipients": destinataires.len(),
            })),
        )
        .await?;
        let Some(jour) = facture.plus_ancienne else {
            continue;
        };
        for compte in *destinataires {
            par_compte.entry(*compte).or_default().push(Echeance {
                facture: facture.id,
                numero: facture.number.clone(),
                eleve: facture.student_id,
                jour,
            });
        }
    }
    for (compte, echeances) in &par_compte {
        let echeances: Vec<&Echeance> = echeances.iter().collect();
        let (corps, lien, donnees) = message(&echeances);
        op.notifier(
            &[*compte],
            &Notification {
                type_code: "invoice.reminder",
                titre: "Rappel de l'école : facture à régler",
                corps: &corps,
                lien: Some(&lien),
                donnees,
            },
        )
        .await?;
    }
    Ok(par_compte.len())
}
