//! `/academics/years` : années scolaires (US-06-03). Une année est planifiée,
//! active puis clôturée ; une seule est active à la fois (DM-INV-004). La
//! réouverture est exceptionnelle, motivée et auditée.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::calendrier::{
    ANNEE_ABSENTE, Annee, SaisiePeriode, charger_annee, charger_annees, enregistrer_periodes,
    verrouiller_annee,
};
use crate::saisie::{Saisie, date_longue, identifiant, motif};

/// Au-delà, il s'agit d'une erreur de frappe sur l'année de fin.
const DUREE_MAX_JOURS: i64 = 731;

const GESTION: &str = "academic.year.manage";
const CONTRAINTES: &[(&str, &str, &str)] = &[
    (
        "academic_years_name_unique",
        "YEAR_NAME_TAKEN",
        "Une autre année scolaire porte déjà ce nom.",
    ),
    (
        "academic_years_active_unique",
        "ACTIVE_YEAR_EXISTS",
        "Une autre année est déjà active. Clôturez-la d'abord.",
    ),
];

pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["academic.class.read", GESTION])
        .await?;
    let annees = charger_annees(&mut op, acteur.tenant_id(), None, false).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": annees })).into_response())
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["academic.class.read", GESTION])
        .await?;
    let id = identifiant(&id, ANNEE_ABSENTE)?;
    let detail = op.peut(GESTION);
    let annee = charger_annee(&mut op, acteur.tenant_id(), id, detail).await?;
    op.valider().await?;
    Ok(Json(annee).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieAnnee {
    name: String,
    start_date: String,
    end_date: String,
    /// Exigée en modification.
    version: Option<i64>,
    /// Périodes à créer ou à modifier avec l'année ; celles qui ne sont pas
    /// citées restent inchangées.
    #[serde(default)]
    periods: Vec<SaisiePeriode>,
}

impl SaisieAnnee {
    fn verifier(&self) -> Result<(String, NaiveDate, NaiveDate), ErreurApi> {
        let mut saisie = Saisie::default();
        let nom = saisie.texte(
            "name",
            &self.name,
            40,
            "Nommez l'année, par exemple 2026-2027.",
        );
        let intervalle = saisie.intervalle("", &self.start_date, &self.end_date);
        if let Some((debut, fin)) = intervalle
            && (fin - debut).num_days() > DUREE_MAX_JOURS
        {
            saisie.refuser("end_date", "Une année scolaire ne dépasse pas deux ans.");
        }
        saisie.conclure()?;
        let (debut, fin) = intervalle.ok_or_else(|| ErreurApi::validation(Vec::new()))?;
        Ok((nom, debut, fin))
    }
}

/// Une date appartient à une seule année : présences et notes ne se mélangent
/// pas d'une année à l'autre.
async fn exiger_dates_libres(
    op: &mut Operation<'_>,
    annee: Option<Uuid>,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    // Aucune contrainte ne lie deux années entre elles : deux créations
    // simultanées passent l'une après l'autre.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('academic_years:' || $1::text, 0))")
        .bind(tenant_id)
        .execute(&mut **op)
        .await?;
    let autre: Option<(String, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT name, start_date, end_date FROM academic_years
         WHERE tenant_id = $1 AND ($2::uuid IS NULL OR id <> $2)
           AND start_date <= $4 AND end_date >= $3
         ORDER BY start_date LIMIT 1",
    )
    .bind(tenant_id)
    .bind(annee)
    .bind(debut)
    .bind(fin)
    .fetch_optional(&mut **op)
    .await?;
    let Some((nom, autre_debut, autre_fin)) = autre else {
        return Ok(());
    };
    let champ = if debut < autre_debut {
        "end_date"
    } else {
        "start_date"
    };
    Err(ErreurApi::conflit(
        "YEAR_OVERLAP",
        format!("Ces dates chevauchent l'année {nom}."),
    )
    .avec_details(vec![format!(
        "{champ} : L'année {nom} va du {} au {}.",
        date_longue(autre_debut),
        date_longue(autre_fin)
    )]))
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(corps): Corps<SaisieAnnee>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let (nom, debut, fin) = corps.verifier()?;
    exiger_dates_libres(&mut op, None, debut, fin).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&nom)
    .bind(debut)
    .bind(fin)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?;
    let annee = charger_annee(&mut op, tenant_id, id, false).await?;
    op.auditer(
        "academic_year.created",
        "academic_year",
        Some(id),
        None,
        Some(&annee.resume()),
    )
    .await?;
    enregistrer_periodes(&mut op, &annee, corps.periods, true).await?;
    let annee = charger_annee(&mut op, tenant_id, id, true).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(annee)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
    Corps(corps): Corps<SaisieAnnee>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let id = identifiant(&id, ANNEE_ABSENTE)?;
    let avant = verrouiller_annee(&mut op, tenant_id, id).await?;
    avant.exiger_modifiable()?;
    let (nom, debut, fin) = corps.verifier()?;
    if corps.version != Some(avant.version) {
        return Err(ErreurApi::version_perimee());
    }
    let dates_changees = (debut, fin) != (avant.start_date, avant.end_date);
    if dates_changees {
        exiger_dates_libres(&mut op, Some(id), debut, fin).await?;
        exiger_contenu_couvert(&mut op, &avant, &corps.periods, debut, fin).await?;
    }
    let mut annee = Annee {
        name: nom,
        start_date: debut,
        end_date: fin,
        ..avant.clone()
    };
    if dates_changees || annee.name != avant.name {
        sqlx::query(
            "UPDATE academic_years
             SET name = $3, start_date = $4, end_date = $5, updated_at = now(),
                 version = version + 1
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(&annee.name)
        .bind(debut)
        .bind(fin)
        .execute(&mut *op)
        .await
        .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?;
        op.auditer(
            "academic_year.updated",
            "academic_year",
            Some(id),
            Some(&avant.resume()),
            Some(&annee.resume()),
        )
        .await?;
    }
    enregistrer_periodes(&mut op, &annee, corps.periods, true).await?;
    annee = charger_annee(&mut op, tenant_id, id, true).await?;
    op.valider().await?;
    Ok(Json(annee).into_response())
}

/// Les périodes non citées et les appels déjà faits restent dans l'année.
async fn exiger_contenu_couvert(
    op: &mut Operation<'_>,
    annee: &Annee,
    citees: &[SaisiePeriode],
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<(), ErreurApi> {
    let mut saisie = Saisie::default();
    let restantes = || {
        annee.periods.iter().filter(|periode| {
            periode.parent_period_id.is_none()
                && !citees.iter().any(|citee| citee.id == Some(periode.id))
        })
    };
    if let Some(periode) = restantes().find(|periode| periode.start_date < debut) {
        saisie.refuser(
            "start_date",
            format!(
                "« {} » commence le {}.",
                periode.name,
                date_longue(periode.start_date)
            ),
        );
    }
    if let Some(periode) = restantes().find(|periode| periode.end_date > fin) {
        saisie.refuser(
            "end_date",
            format!(
                "« {} » se termine le {}.",
                periode.name,
                date_longue(periode.end_date)
            ),
        );
    }
    saisie.conclure()?;

    let tenant_id = op.acteur.tenant_id();
    let appels: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM attendance_sessions
         WHERE tenant_id = $1 AND academic_year_id = $2
           AND (session_date < $3 OR session_date > $4)",
    )
    .bind(tenant_id)
    .bind(annee.id)
    .bind(debut)
    .bind(fin)
    .fetch_one(&mut **op)
    .await?;
    if appels > 0 {
        return Err(ErreurApi::conflit(
            "ATTENDANCE_OUTSIDE_YEAR",
            if appels == 1 {
                "Un appel a déjà été fait en dehors de ces dates.".to_string()
            } else {
                format!("{appels} appels ont déjà été faits en dehors de ces dates.")
            },
        ));
    }
    Ok(())
}

/// Année active de l'établissement, si ce n'est pas celle-ci.
async fn exiger_aucune_autre_active(op: &mut Operation<'_>, annee: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let active: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, name FROM academic_years
         WHERE tenant_id = $1 AND status = 'active' AND id <> $2",
    )
    .bind(tenant_id)
    .bind(annee)
    .fetch_optional(&mut **op)
    .await?;
    match active {
        None => Ok(()),
        Some((id, nom)) => Err(ErreurApi::conflit(
            "ACTIVE_YEAR_EXISTS",
            format!("L'année {nom} est encore active. Clôturez-la d'abord."),
        )
        .avec_donnees(json!({ "year": { "id": id, "name": nom } }))),
    }
}

/// Change le statut d'une année verrouillée, l'audite et renvoie la ressource.
async fn basculer(
    mut op: Operation<'_>,
    avant: Annee,
    statut: &str,
    action: &str,
    raison: Option<&str>,
) -> Resultat {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query(
        "UPDATE academic_years
         SET status = $3,
             closed_at = CASE WHEN $3 = 'closed' THEN now() END,
             closed_by = CASE WHEN $3 = 'closed' THEN $4::uuid END,
             updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(avant.id)
    .bind(statut)
    .bind(user_id)
    .execute(&mut *op)
    .await
    .map_err(|err| ErreurApi::contrainte(err, CONTRAINTES))?;
    let apres = charger_annee(&mut op, tenant_id, avant.id, true).await?;
    let mut trace = apres.resume();
    if let Some(raison) = raison {
        trace["reason"] = json!(raison);
    }
    op.auditer(
        action,
        "academic_year",
        Some(avant.id),
        Some(&avant.resume()),
        Some(&trace),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}

/// Répond l'état actuel quand la transition a déjà eu lieu (double envoi).
async fn inchangee(op: Operation<'_>, annee: Annee) -> Resultat {
    op.valider().await?;
    Ok(Json(annee).into_response())
}

pub async fn activer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let id = identifiant(&id, ANNEE_ABSENTE)?;
    let annee = verrouiller_annee(&mut op, acteur.tenant_id(), id).await?;
    if annee.status == "active" {
        return inchangee(op, annee).await;
    }
    annee.exiger_modifiable()?;
    exiger_aucune_autre_active(&mut op, id).await?;
    basculer(op, annee, "active", "academic_year.activated", None).await
}

pub async fn cloturer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let id = identifiant(&id, ANNEE_ABSENTE)?;
    let annee = verrouiller_annee(&mut op, acteur.tenant_id(), id).await?;
    match annee.status.as_str() {
        "active" => {}
        "planned" => {
            return Err(ErreurApi::conflit(
                "INVALID_TRANSITION",
                "Seule l'année active peut être clôturée.",
            ));
        }
        _ => return inchangee(op, annee).await,
    }
    let ouvertes: Vec<_> = annee
        .periods
        .iter()
        .filter(|periode| periode.status == "open")
        .collect();
    if !ouvertes.is_empty() {
        let noms: Vec<String> = ouvertes
            .iter()
            .map(|periode| format!("« {} »", periode.name))
            .collect();
        return Err(ErreurApi::conflit(
            "PERIODS_STILL_OPEN",
            format!(
                "Clôturez d'abord les périodes encore ouvertes : {}.",
                noms.join(", ")
            ),
        )
        .avec_donnees(json!({
            "periods": ouvertes
                .iter()
                .map(|periode| json!({ "id": periode.id, "name": periode.name }))
                .collect::<Vec<_>>(),
        })));
    }
    basculer(op, annee, "closed", "academic_year.closed", None).await
}

#[derive(Debug, Deserialize)]
pub struct Reouverture {
    reason: Option<String>,
}

pub async fn rouvrir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
    Corps(corps): Corps<Reouverture>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let id = identifiant(&id, ANNEE_ABSENTE)?;
    let annee = verrouiller_annee(&mut op, acteur.tenant_id(), id).await?;
    if annee.status != "closed" {
        return Err(ErreurApi::conflit(
            "INVALID_TRANSITION",
            "Seule une année clôturée peut être rouverte.",
        ));
    }
    let raison = motif(corps.reason.as_deref())?;
    exiger_aucune_autre_active(&mut op, id).await?;
    basculer(op, annee, "active", "academic_year.reopened", Some(&raison)).await
}
