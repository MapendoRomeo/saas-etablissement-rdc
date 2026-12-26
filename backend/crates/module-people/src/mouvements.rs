//! Changement de classe, transfert, retrait et fin d'inscription (US-07-05).

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{Days, NaiveDate};
use serde::Deserialize;
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::annonces;
use crate::classes::{Classe, verrouiller_classe};
use crate::commun::{Controle, Identifiant, aujourdhui, exiger_id};
use crate::inscriptions::{Ligne, affecter, lire_une, verrouiller};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ChangementSaisie {
    class_id: Option<String>,
    effective_date: Option<String>,
    reason: Option<String>,
    version: Option<i64>,
    confirm_capacity: bool,
}

pub struct Changement {
    pub classe: Uuid,
    date: NaiveDate,
    motif: String,
}

pub fn controler_changement(
    classe: Option<&str>,
    date: Option<&str>,
    motif: Option<&str>,
) -> Result<Changement, ErreurApi> {
    let mut controle = Controle::default();
    let changement = Changement {
        classe: exiger_id(
            &mut controle,
            "class_id",
            classe,
            "Choisissez la nouvelle classe.",
        ),
        date: controle.date_passee("effective_date", date),
        motif: controle.requis("reason", motif, 500, "Indiquez le motif du changement."),
    };
    controle.terminer()?;
    Ok(changement)
}

pub async fn changer_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<ChangementSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "enrollment.transfer").await?;
    let ligne = verrouiller(&mut op, "enrollment.transfer", id).await?;
    let changement = controler_changement(
        saisie.class_id.as_deref(),
        saisie.effective_date.as_deref(),
        saisie.reason.as_deref(),
    )?;
    exiger_version(&ligne, saisie.version)?;
    let perimetre = op.perimetre("enrollment.transfer").await?;
    let classe = verrouiller_classe(&mut op, changement.classe, &perimetre).await?;
    classe
        .controler_places(&mut op, 1, saisie.confirm_capacity)
        .await?;
    deplacer(&mut op, &ligne, &classe, &changement).await?;
    let corps = lire_une(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

fn exiger_version(ligne: &Ligne, version: Option<i64>) -> Result<(), ErreurApi> {
    if version.is_some_and(|version| version != ligne.version) {
        Err(ErreurApi::version_perimee())
    } else {
        Ok(())
    }
}

fn exiger_en_cours(ligne: &Ligne) -> Result<(), ErreurApi> {
    let message = match ligne.status.as_str() {
        "active" => return Ok(()),
        "draft" => {
            "Cette préinscription n'est pas confirmée. Confirmez-la, au besoin dans une autre classe, ou abandonnez-la."
        }
        _ => "Cette inscription n'est plus en cours.",
    };
    Err(ErreurApi::conflit("ENROLLMENT_NOT_ACTIVE", message))
}

/// Clôt l'affectation courante la veille de la date d'effet et ouvre la
/// suivante. Les notes et présences déjà saisies ne bougent pas : la date ne
/// peut donc pas précéder une évaluation notée dans l'ancienne classe.
pub async fn deplacer(
    op: &mut Operation<'_>,
    ligne: &Ligne,
    classe: &Classe,
    changement: &Changement,
) -> Result<(), ErreurApi> {
    exiger_en_cours(ligne)?;
    if classe.id == ligne.class_id {
        return Err(ErreurApi::regle(
            "SAME_CLASS",
            format!("L'élève est déjà en {}.", classe.display_name),
        ));
    }
    if classe.academic_year_id != ligne.academic_year_id {
        return Err(ErreurApi::regle(
            "CLASS_OTHER_YEAR",
            "La nouvelle classe appartient à une autre année scolaire. Utilisez la réinscription.",
        ));
    }
    let tenant = op.acteur.tenant_id();
    let (affectation, debut): (Uuid, NaiveDate) = sqlx::query_as(
        "SELECT id, start_date FROM enrollment_class_history
         WHERE tenant_id = $1 AND enrollment_id = $2 AND end_date IS NULL
         ORDER BY start_date DESC, created_at DESC LIMIT 1",
    )
    .bind(tenant)
    .bind(ligne.id)
    .fetch_one(&mut **op)
    .await?;
    if changement.date < debut {
        return Err(ErreurApi::validation(vec![format!(
            "effective_date : L'élève est dans sa classe actuelle depuis le {}.",
            debut.format("%d/%m/%Y")
        )]));
    }
    let derniere_note: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT max(ev.evaluation_date) FROM marks m
         JOIN evaluations ev ON ev.tenant_id = m.tenant_id AND ev.id = m.evaluation_id
         WHERE m.tenant_id = $1 AND m.enrollment_id = $2",
    )
    .bind(tenant)
    .bind(ligne.id)
    .fetch_one(&mut **op)
    .await?;
    if let Some(date) = derniere_note.filter(|date| *date > changement.date) {
        return Err(ErreurApi::regle(
            "MARKS_AFTER_DATE",
            format!(
                "Une évaluation du {} est déjà notée dans la classe actuelle. Choisissez une date d'effet à partir de ce jour.",
                date.format("%d/%m/%Y")
            ),
        ));
    }
    let fin = changement
        .date
        .checked_sub_days(Days::new(1))
        .unwrap_or(changement.date)
        .max(debut);
    sqlx::query(
        "UPDATE enrollment_class_history SET end_date = $3 WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(affectation)
    .bind(fin)
    .execute(&mut **op)
    .await?;
    affecter(
        op,
        ligne.id,
        classe.id,
        changement.date,
        Some(&changement.motif),
    )
    .await?;
    sqlx::query(
        "UPDATE enrollments SET class_id = $3, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(ligne.id)
    .bind(classe.id)
    .execute(&mut **op)
    .await?;
    op.auditer(
        "enrollment.class_changed",
        "enrollment",
        Some(ligne.id),
        Some(&json!({ "class_id": ligne.class_id, "class": ligne.class_name })),
        Some(&json!({
            "class_id": classe.id, "class": classe.display_name,
            "effective_date": changement.date, "reason": changement.motif,
            "student_id": ligne.student_id,
        })),
    )
    .await?;
    annonces::changement(op, ligne.student_id, &classe.display_name, changement.date).await
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SortieSaisie {
    exit_date: Option<String>,
    reason: Option<String>,
    version: Option<i64>,
}

/// Façon de clore une inscription.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sortie {
    Transfert,
    Retrait,
    Fin,
}

impl Sortie {
    fn permission(self) -> &'static str {
        match self {
            Self::Transfert => "enrollment.transfer",
            Self::Retrait | Self::Fin => "enrollment.update",
        }
    }

    fn statut(self) -> &'static str {
        match self {
            Self::Transfert => "transferred",
            Self::Retrait => "withdrawn",
            Self::Fin => "completed",
        }
    }

    fn action(self) -> &'static str {
        match self {
            Self::Transfert => "enrollment.transferred",
            Self::Retrait => "enrollment.withdrawn",
            Self::Fin => "enrollment.completed",
        }
    }
}

pub async fn transferer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SortieSaisie>,
) -> Resultat {
    sortir(&acteur, &etat, id, &saisie, Sortie::Transfert).await
}

pub async fn retirer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SortieSaisie>,
) -> Resultat {
    sortir(&acteur, &etat, id, &saisie, Sortie::Retrait).await
}

pub async fn terminer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SortieSaisie>,
) -> Resultat {
    sortir(&acteur, &etat, id, &saisie, Sortie::Fin).await
}

/// Clôt l'inscription avec sa date et son motif. Transfert et retrait
/// marquent aussi le départ de l'élève ; notes, présences et factures restent
/// attachées à l'inscription.
async fn sortir(
    acteur: &Acteur,
    etat: &AppState,
    id: Uuid,
    saisie: &SortieSaisie,
    sortie: Sortie,
) -> Resultat {
    let mut op = acteur.ouvrir(etat, sortie.permission()).await?;
    let ligne = verrouiller(&mut op, sortie.permission(), id).await?;
    let mut controle = Controle::default();
    // Une inscription terminée après coup s'arrête à la fin de son année.
    let date = match controle.date("exit_date", saisie.exit_date.as_deref()) {
        Some(date) => date,
        None if sortie == Sortie::Fin => aujourdhui().min(ligne.year_end),
        None => aujourdhui(),
    };
    if date > aujourdhui() {
        controle.signaler("exit_date", "La date ne peut pas être dans le futur.");
    }
    if date > ligne.year_end {
        controle.signaler("exit_date", "La date dépasse la fin de l'année scolaire.");
    }
    let motif = if sortie == Sortie::Fin {
        controle.texte("reason", saisie.reason.as_deref(), 500)
    } else {
        Some(controle.requis(
            "reason",
            saisie.reason.as_deref(),
            500,
            "Indiquez le motif du départ.",
        ))
    };
    if date < ligne.enrollment_date {
        controle.signaler(
            "exit_date",
            &format!(
                "La date ne peut pas précéder l'inscription ({}).",
                ligne.enrollment_date.format("%d/%m/%Y")
            ),
        );
    }
    controle.terminer()?;
    exiger_version(&ligne, saisie.version)?;
    exiger_en_cours(&ligne)?;
    let tenant = acteur.tenant_id();
    sqlx::query(
        "UPDATE enrollments
         SET status = $3, exit_date = $4, exit_reason = $5, updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(sortie.statut())
    .bind(date)
    .bind(&motif)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE enrollment_class_history SET end_date = greatest(start_date, $3)
         WHERE tenant_id = $1 AND enrollment_id = $2 AND end_date IS NULL",
    )
    .bind(tenant)
    .bind(id)
    .bind(date)
    .execute(&mut *op)
    .await?;
    if sortie != Sortie::Fin {
        sqlx::query(
            "UPDATE students s SET status = 'inactive', updated_at = now(), version = s.version + 1
             WHERE s.tenant_id = $1 AND s.id = $2 AND s.status = 'active'
               AND NOT EXISTS (SELECT 1 FROM enrollments e
                               WHERE e.tenant_id = s.tenant_id AND e.student_id = s.id
                                 AND e.status = 'active')",
        )
        .bind(tenant)
        .bind(ligne.student_id)
        .execute(&mut *op)
        .await?;
    }
    op.auditer(
        sortie.action(),
        "enrollment",
        Some(id),
        Some(&json!({ "status": ligne.status, "class_id": ligne.class_id })),
        Some(&json!({
            "status": sortie.statut(), "exit_date": date, "reason": motif,
            "student_id": ligne.student_id,
        })),
    )
    .await?;
    if sortie != Sortie::Fin {
        annonces::depart(&mut op, ligne.student_id, &ligne.class_name, date).await?;
    }
    let corps = lire_une(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
